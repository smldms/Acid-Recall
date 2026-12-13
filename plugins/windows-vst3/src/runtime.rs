use crate::params::Parameters;
use orb_engine::frame::{Devices, Engine};
use orb_engine::song::Device;
use orb_engine::studio::{
    Studio,
    convolution::{Convolver, synthetic},
};
use orb_engine::tables::Tables;
use std::sync::Arc;

pub const DEVICES: [Device; 4] = [
    Device::Tb303_1,
    Device::Tb303_2,
    Device::Tr808,
    Device::Tr909,
];
const TAPS: usize = 32;
const PHASES: usize = 1024;

/// Each instance owns its engine (including delay memory) and fixed audio buffers.
pub struct Runtime {
    pub engine: Engine,
    block: [i16; 128],
    cursor: usize,
    history: [[f32; 2]; TAPS],
    write: usize,
    coefficients: Vec<[f64; TAPS]>,
    position: f64,
    consumed: i64,
    ratio: f64,
    direct: bool,
    midi: bool,
    target: usize,
    held: [u8; 128],
    velocities: [f32; 128],
    held_count: usize,
    effect_beat: f64,
    host_playing: bool,
    spaces: [Option<Box<Convolver>>; 4],
    space: usize,
    retiring_space: Option<usize>,
}

impl Runtime {
    pub fn new(rate: f32) -> Self {
        let mut engine = Engine::new(
            Arc::new(Tables::new()),
            Devices::implemented(Some(rbm::standard::builtin_samples())),
        );
        // Build every IR and FFT plan before the audio callback. Studio owns
        // the current space and, during a crossfade, the outgoing one too.
        let mut spaces = std::array::from_fn(|i| {
            let ir = synthetic(i, 1.8);
            Some(Box::new(
                Convolver::new(&ir).expect("valid built-in reverb"),
            ))
        });
        engine.frame.studio = Some(Box::new(Studio::new(spaces[1].take().unwrap())));
        let mut coefficients = vec![[0.0; TAPS]; PHASES];
        for (phase, taps) in coefficients.iter_mut().enumerate() {
            let fraction = phase as f64 / PHASES as f64;
            let mut sum = 0.0;
            for (k, coefficient) in taps.iter_mut().enumerate() {
                let x = k as f64 + fraction - 16.0;
                let sinc = if x.abs() < 1e-10 {
                    0.94
                } else {
                    (std::f64::consts::PI * x * 0.94).sin() / (std::f64::consts::PI * x)
                };
                let window = 0.5 + 0.5 * (std::f64::consts::PI * x / 16.0).cos();
                *coefficient = if x.abs() <= 16.0 { sinc * window } else { 0.0 };
                sum += *coefficient;
            }
            for coefficient in taps {
                *coefficient /= sum;
            }
        }
        let mut runtime = Self {
            engine,
            block: [0; 128],
            cursor: 64,
            history: [[0.0; 2]; TAPS],
            write: 0,
            coefficients,
            position: 0.0,
            consumed: -1,
            ratio: 44100.0 / rate as f64,
            direct: rate == 44100.0,
            midi: false,
            target: 0,
            held: [0; 128],
            velocities: [0.0; 128],
            held_count: 0,
            effect_beat: 0.0,
            host_playing: false,
            spaces,
            space: 1,
            retiring_space: None,
        };
        runtime.engine.set_song_mode(0);
        runtime.engine.mixer_global(0, 100);
        runtime
    }

    pub fn latency(rate: f32) -> u32 {
        if rate == 44100.0 {
            0
        } else {
            (16.0 * rate / 44100.0).ceil() as u32
        }
    }

    pub fn clear_audio(&mut self) {
        if let Some(studio) = &mut self.engine.frame.studio {
            studio.clear_reverb();
        }
        self.block.fill(0);
        self.cursor = 64;
        self.history.fill([0.0; 2]);
        self.write = 0;
        self.position = 0.0;
        self.consumed = -1;
    }

    pub fn seek(&mut self, beat: f64) {
        self.effect_beat = beat.max(0.0);
        self.held_count = 0;
        self.engine.halt();
        self.engine.reset();
        self.engine.frame.devices.silence_all();
        self.engine
            .locate((beat.max(0.0) * 192.0).round().min(i32::MAX as f64) as u32);
        self.clear_audio();
    }

    pub fn configure_input(&mut self, midi: bool, target: usize, p: &Parameters) -> bool {
        let target = target.min(3);
        let changed = midi != self.midi || target != self.target;
        if changed {
            self.seek(0.0);
            self.midi = midi;
            self.target = target;
        }
        if midi {
            if self.engine.playing() {
                self.engine.halt();
            }
            for (i, machine) in p.machines().iter().enumerate() {
                self.engine.mixer_channel(
                    i as u8,
                    0,
                    u8::from(i == target && machine.enabled.value()),
                );
            }
        }
        changed
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        if !self.midi || note > 127 || !velocity.is_finite() {
            return;
        }
        if velocity <= 0.0 {
            self.note_off(note);
            return;
        }
        if self.target >= 2 {
            if let Some(voice) = drum_voice(self.target, note) {
                self.engine.frame.devices.channels[self.target]
                    .midi_note_on(voice, velocity, false);
            }
            return;
        }
        let legato = self.held_count != 0;
        self.remove_note(note);
        self.held[self.held_count] = note;
        self.held_count += 1;
        self.velocities[note as usize] = velocity;
        self.engine.frame.devices.channels[self.target].midi_note_on(note, velocity, legato);
    }

    fn remove_note(&mut self, note: u8) {
        if let Some(index) = self.held[..self.held_count].iter().position(|n| *n == note) {
            self.held.copy_within(index + 1..self.held_count, index);
            self.held_count -= 1;
        }
    }

    pub fn note_off(&mut self, note: u8) {
        if !self.midi || self.target >= 2 || self.held_count == 0 {
            return;
        }
        let current = self.held[self.held_count - 1];
        self.remove_note(note);
        if current == note {
            let channel = &mut self.engine.frame.devices.channels[self.target];
            if self.held_count == 0 {
                channel.midi_note_off();
            } else {
                let previous = self.held[self.held_count - 1];
                channel.midi_note_on(previous, self.velocities[previous as usize], true);
            }
        }
    }

    pub fn panic(&mut self) {
        self.held_count = 0;
        self.engine.frame.devices.silence_all();
        self.clear_audio();
    }

    pub fn apply(&mut self, p: &Parameters, midi_patterns: &[Option<u8>; 4]) {
        let fx = &p.effects;
        self.engine
            .device_param(Device::Pcf, 0, fx.pcf.value() as u8);
        for (index, value) in [
            fx.frequency.value(),
            fx.resonance.value(),
            fx.amount.value(),
            fx.pattern.value(),
            fx.decay.value(),
            i32::from(fx.lowpass.value()),
        ]
        .into_iter()
        .enumerate()
        {
            self.engine
                .device_param(Device::Pcf, index as u8 + 1, value as u8);
        }
        self.engine.mixer_global(2, fx.pcf_route.value() as u8);
        if let Some(studio) = &mut self.engine.frame.studio {
            // Return the previous IR to its slot only after Studio's 100 ms
            // fade. Rapid automation follows the latest value at that point.
            if let (Some(index), Some(mut old)) = (self.retiring_space, studio.retired()) {
                old.clear();
                self.spaces[index] = Some(old);
                self.retiring_space = None;
            }
            let space = fx.space.value() as usize;
            if space != self.space && self.retiring_space.is_none() {
                let next = self.spaces[space].take().expect("inactive space");
                let displaced = studio.replace_reverb(next);
                debug_assert!(displaced.is_none());
                self.retiring_space = Some(self.space);
                self.space = space;
            }
            let settings = &mut studio.settings;
            settings.enabled = fx.reverb.value();
            settings.return_gain = fx.return_gain.value() as f64 / 100.0;
            settings.predelay_ms = fx.predelay.value() as f64;
            settings.low_cut = fx.low_cut.value() as f64;
            settings.high_cut = fx.high_cut.value() as f64;
            settings.width = fx.width.value() as f64 / 100.0;
            settings.sends = p.machines().map(|m| m.reverb_send.value() as f64 / 127.0);
        }
        self.engine.set_shuffle(p.shuffle.value() as u8);
        self.engine
            .device_param(Device::Delay, 0, p.delay.value() as u8);
        self.engine
            .device_param(Device::Delay, 1, p.delay_steps.value() as u8);
        self.engine.device_param(Device::Delay, 2, 1);
        self.engine
            .device_param(Device::Delay, 3, p.feedback.value() as u8);
        self.engine
            .device_param(Device::Distortion, 0, fx.distortion.value() as u8);
        self.engine
            .device_param(Device::Distortion, 2, fx.shape.value() as u8);
        self.engine
            .device_param(Device::Distortion, 1, p.drive.value() as u8);
        for (i, m) in p.machines().into_iter().enumerate() {
            let d = DEVICES[i];
            let pat = midi_patterns[i].unwrap_or(m.pattern.value() as u8);
            self.engine
                .mixer_channel(i as u8, 0, m.enabled.value() as u8);
            self.engine.mixer_channel(i as u8, 1, m.level.value() as u8);
            self.engine.mixer_channel(i as u8, 2, m.pan.value() as u8);
            self.engine.mixer_channel(i as u8, 3, m.send.value() as u8);
            self.engine
                .mixer_channel(i as u8, 4, m.distortion.value() as u8);
            self.engine.device_param(d, 0, 1);
            self.engine.device_param(d, 1, pat);
            for (c, control) in m.controls.iter().enumerate() {
                if i == 3 && c == 28 {
                    let channel = &mut self.engine.frame.devices.channels[3];
                    channel.set_independent_hats(true);
                    channel.set_closed_hat_level(Some(control.value.value() as u8));
                    continue;
                }
                self.engine
                    .device_param(d, (c + 2) as u8, control.value.value() as u8);
            }
            self.engine
                .pattern_header(d, pat, [1, m.lengths[pat as usize].value.value() as u8]);
            for step in 0..16 {
                let value = m.steps[pat as usize * 16 + step].value.value() as u16;
                if i < 2 {
                    let bytes = [
                        (value & 15).min(12) as u8,
                        ((value >> 4) & 1) as u8,
                        ((value >> 5) & 1) as u8,
                        ((value >> 6) & 1) as u8,
                        ((value >> 7) & 1) as u8,
                        ((value >> 8) & 1) as u8,
                    ];
                    self.engine.step(d, pat, step as u8, &bytes);
                } else {
                    let details = if i == 3 {
                        m.details[pat as usize * 16 + step].value.value() as u32
                    } else {
                        0
                    };
                    let bytes: [u8; 12] = std::array::from_fn(|k| {
                        let hit = ((value >> k) & 1) as u8;
                        if k == 0 || hit == 0 {
                            hit
                        } else {
                            hit + ((details >> k) & 1) as u8 + 2 * ((details >> (k + 12)) & 1) as u8
                        }
                    });
                    self.engine.step(d, pat, step as u8, &bytes);
                }
            }
        }
    }

    pub fn host_clock(&mut self, beat: f64, playing: bool) {
        self.host_playing = playing;
        // Account for audio already rendered ahead in the cached native block.
        let ahead = (64 - self.cursor) as f64 / 44100.0;
        let tempo = self.engine.frame.seq.globals.tempo as f64 / 1000.0;
        self.effect_beat = beat.max(0.0) + if playing { ahead * tempo / 60.0 } else { 0.0 };
    }

    fn native(&mut self) -> [f32; 2] {
        if self.cursor == 64 {
            self.engine.frame.effect_tick = self
                .midi
                .then(|| (self.effect_beat * 192.0).clamp(0.0, i32::MAX as f64) as i32);
            // Always render whole engine blocks. The legacy render API does not support
            // repeatedly requesting fewer samples than its pending leftover block.
            self.block.fill(0);
            self.engine.render(&mut self.block, 64);
            if self.host_playing {
                self.effect_beat +=
                    64.0 / 44100.0 * self.engine.frame.seq.globals.tempo as f64 / 60000.0;
            }
            self.cursor = 0;
        }
        let frame = [
            self.block[self.cursor * 2] as f32 / 32768.0,
            self.block[self.cursor * 2 + 1] as f32 / 32768.0,
        ];
        self.cursor += 1;
        frame
    }

    pub fn next(&mut self) -> [f32; 2] {
        if self.direct {
            return self.native();
        }
        let target = self.position.floor() as i64;
        while self.consumed < target {
            self.write = (self.write + 1) % TAPS;
            self.history[self.write] = self.native();
            self.consumed += 1;
        }
        let phase = ((self.position.fract() * PHASES as f64) as usize).min(PHASES - 1);
        let mut output = [0.0f64; 2];
        for (k, weight) in self.coefficients[phase].iter().enumerate() {
            let sample = self.history[(self.write + TAPS - k) % TAPS];
            output[0] += sample[0] as f64 * weight;
            output[1] += sample[1] as f64 * weight;
        }
        self.position += self.ratio;
        // Keep fractional precision independent of session duration.
        if self.position >= 65536.0 {
            self.position -= 65536.0;
            self.consumed -= 65536;
        }
        [output[0] as f32, output[1] as f32]
    }
}

/// General MIDI percussion notes; numeric keys are independent of host octave naming.
pub fn drum_voice(machine: usize, note: u8) -> Option<u8> {
    Some(match note {
        35 | 36 => 1,
        38 | 40 => 2,
        41 | 43 => 3,
        45 | 47 => 4,
        48 | 50 => 5,
        37 => 6,
        39 => 7,
        42 | 44 => {
            if machine == 2 {
                11
            } else {
                8
            }
        }
        46 => {
            if machine == 2 {
                10
            } else {
                9
            }
        }
        49 | 57 => {
            if machine == 2 {
                9
            } else {
                10
            }
        }
        51 | 59 if machine == 3 => 11,
        56 if machine == 2 => 8,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use orb_engine::frame::{ChannelDevice, SongDevice};

    #[test]
    fn default_effects_preserve_the_dry_engine_output_exactly() {
        let p = Parameters::default();
        let mut plugin = Runtime::new(44100.0);
        let mut legacy = Runtime::new(44100.0);
        legacy.engine.frame.studio = None;
        for r in [&mut plugin, &mut legacy] {
            r.apply(&p, &[None; 4]);
            r.configure_input(true, 0, &p);
            r.note_on(48, 0.6);
        }
        for _ in 0..8192 {
            assert_eq!(plugin.next(), legacy.next());
        }
    }

    #[test]
    fn both_basses_start_with_native_controls() {
        let p = Parameters::default();
        for machine in [&p.a, &p.b] {
            let values: Vec<_> = machine.controls.iter().map(|c| c.value.value()).collect();
            assert_eq!(values, [64, 20, 90, 20, 100, 64, 0]);
        }
    }

    #[test]
    fn studio_spaces_render_distinct_audio() {
        let mut p = Parameters::default();
        p.a.reverb_send = crate::params::integer("send", 127, 127);
        p.effects.return_gain = crate::params::integer("return", 100, 100);
        let mut renders = Vec::new();
        for space in 0..4 {
            p.effects.space = crate::params::integer("space", space, 3);
            let mut r = Runtime::new(44100.0);
            r.apply(&p, &[None; 4]);
            r.configure_input(true, 0, &p);
            energy(&mut r, 4608);
            r.apply(&p, &[None; 4]);
            r.note_on(48, 0.6);
            let audio: Vec<_> = (0..8192).map(|_| r.next()).collect();
            assert!(!renders.contains(&audio));
            renders.push(audio);
        }
    }

    #[test]
    fn reverb_switches_reuse_the_bank_and_follow_the_latest_request() {
        let mut p = Parameters::default();
        let mut r = Runtime::new(44100.0);
        r.apply(&p, &[None; 4]);
        assert_eq!(r.space, 1);
        for (request, expected) in [(0, 0), (2, 0), (3, 3), (2, 2), (1, 1), (0, 0)] {
            p.effects.space = crate::params::integer("space", request, 3);
            let allocations = crate::no_alloc::count(|| {
                r.apply(&p, &[None; 4]);
                if request != 0 {
                    energy(&mut r, 4608);
                }
            });
            assert_eq!(allocations, 0);
            assert_eq!(r.space, expected);
        }
    }

    #[test]
    fn reverb_has_a_stereo_tail_and_reset_clears_it_without_allocating() {
        let mut p = Parameters::default();
        p.a.reverb_send = crate::params::integer("send", 127, 127);
        p.effects.return_gain = crate::params::integer("return", 100, 100);
        for rate in [44100.0, 48000.0, 96000.0] {
            let mut wet = Runtime::new(rate);
            let mut dry = Runtime::new(rate);
            wet.apply(&p, &[None; 4]);
            dry.apply(&Parameters::default(), &[None; 4]);
            wet.configure_input(true, 0, &p);
            dry.configure_input(true, 0, &p);
            wet.note_on(48, 0.6);
            dry.note_on(48, 0.6);
            let mut tail = 0.0;
            let mut stereo = 0.0;
            let allocations = crate::no_alloc::count(|| {
                for frame in 0..rate as usize {
                    if frame == rate as usize / 10 {
                        wet.note_off(48);
                        dry.note_off(48);
                    }
                    let a = wet.next();
                    let b = dry.next();
                    assert!(a.iter().all(|v| v.is_finite()));
                    if frame > rate as usize / 3 {
                        tail += (a[0] - b[0]).abs() + (a[1] - b[1]).abs();
                        stereo += (a[0] - a[1]).abs();
                    }
                }
                wet.seek(4.0);
            });
            assert_eq!(allocations, 0);
            assert!(tail > 0.01, "missing wet tail at {rate}");
            assert!(stereo > 0.01, "mono reverb at {rate}");
            assert!(energy(&mut wet, 4096) < 0.001);
        }
    }

    #[test]
    fn effect_parameters_route_native_pcf_and_distortion_and_clock_runs_in_midi_mode() {
        let mut p = Parameters::default();
        p.effects.pcf_route = crate::params::integer("route", 1, 4);
        p.effects.shape = crate::params::integer("shape", 90, 127);
        let mut r = Runtime::new(44100.0);
        r.apply(&p, &[None; 4]);
        r.configure_input(true, 0, &p);
        assert_eq!(r.engine.frame.devices.mixer.live.pcf_id, 1);
        assert_eq!(r.engine.frame.devices.dist.live()[2], 90);
        r.host_clock(8.0, true);
        r.note_on(48, 0.6);
        for _ in 0..4410 {
            r.next();
        }
        assert!(r.engine.frame.effect_tick.unwrap() > 8 * 192);
        assert!(!r.engine.playing());
        for pattern in 0..55 {
            p.effects.pattern = crate::params::integer("pattern", pattern, 54);
            r.apply(&p, &[None; 4]);
            assert_eq!(r.engine.frame.devices.pcf.live()[4], pattern as u8);
            for _ in 0..128 {
                assert!(r.next().iter().all(|x| x.is_finite()));
            }
        }
    }

    fn live(target: usize, rate: f32) -> Runtime {
        let p = Parameters::default();
        let mut r = Runtime::new(rate);
        r.apply(&p, &[None; 4]);
        r.configure_input(true, target, &p);
        r
    }

    fn energy(r: &mut Runtime, samples: usize) -> f32 {
        (0..samples)
            .map(|_| r.next().iter().map(|x| x * x).sum::<f32>())
            .sum()
    }

    #[test]
    fn midi_plays_each_machine_without_transport_and_releases_tb() {
        for rate in [44100.0, 48000.0, 96000.0] {
            for target in 0..4 {
                let mut r = live(target, rate);
                assert!(!r.engine.playing());
                assert!(energy(&mut r, 1024) < 0.001);
                r.note_on(36, 0.9);
                assert!(
                    energy(&mut r, 8192) > 0.01,
                    "silent machine {target} at {rate}"
                );
                r.note_off(36);
                if target < 2 {
                    assert!(!r.engine.frame.devices.channels[target].gate_open());
                    energy(&mut r, rate as usize);
                    assert!(energy(&mut r, 2048) < 0.01);
                }
            }
        }
    }

    #[test]
    fn overlapping_notes_have_last_note_priority_and_never_stick() {
        let mut r = live(0, 44100.0);
        r.note_on(36, 0.5);
        r.note_on(43, 0.8);
        r.note_off(36);
        assert_eq!(&r.held[..r.held_count], &[43]);
        r.note_on(48, 0.9);
        r.note_off(48);
        assert_eq!(&r.held[..r.held_count], &[43]);
        r.note_on(43, 0.0);
        assert_eq!(r.held_count, 0);
        assert!(!r.engine.frame.devices.channels[0].gate_open());
        for note in 0..128 {
            r.note_on(note, 0.9);
        }
        for note in 0..128 {
            r.note_off(note);
        }
        assert_eq!(r.held_count, 0);
        assert!(!r.engine.frame.devices.channels[0].gate_open());
    }

    #[test]
    fn drums_map_to_distinct_voices_and_velocity_changes_the_audio() {
        for target in [2, 3] {
            let notes = if target == 2 {
                [36, 38, 41, 45, 48, 37, 39, 56, 49, 46, 42]
            } else {
                [36, 38, 41, 45, 48, 37, 39, 42, 46, 49, 51]
            };
            for (voice, note) in notes.into_iter().enumerate() {
                let mut r = live(target, 44100.0);
                r.note_on(note, 0.9);
                for i in 1..12 {
                    assert_eq!(
                        r.engine.frame.devices.channels[target].drum_trigger_count(i),
                        u64::from(i == voice + 1)
                    );
                }
                assert!(energy(&mut r, 4096) > 0.0001, "silent drum {target}/{note}");
            }
            let mut quiet = live(target, 44100.0);
            let mut loud = live(target, 44100.0);
            quiet.note_on(36, 0.2);
            loud.note_on(36, 1.0);
            assert!(energy(&mut loud, 4096) > energy(&mut quiet, 4096) * 2.0);
        }
    }

    #[test]
    fn midi_switch_panic_seek_and_render_are_allocation_free() {
        let p = Parameters::default();
        let mut r = live(0, 48000.0);
        let allocations = crate::no_alloc::count(|| {
            for target in 0..4 {
                r.configure_input(true, target, &p);
                for note in 0..128 {
                    r.note_on(note, 0.9);
                    for _ in 0..64 {
                        std::hint::black_box(r.next());
                    }
                    r.note_off(note);
                }
                r.panic();
                r.seek(4.0);
            }
            r.configure_input(false, 0, &p);
        });
        assert_eq!(allocations, 0);
    }

    #[test]
    fn switching_target_clears_held_notes_and_other_channels_are_silent() {
        let p = Parameters::default();
        let mut r = live(0, 44100.0);
        r.note_on(36, 0.9);
        energy(&mut r, 1024);
        r.configure_input(true, 2, &p);
        assert_eq!(r.held_count, 0);
        assert!(!r.engine.frame.devices.channels[0].gate_open());
        assert!(energy(&mut r, 2048) < 0.001);
        r.note_on(36, 0.9);
        assert_eq!(r.engine.frame.devices.channels[2].kick_count(), 1);
        assert_eq!(r.engine.frame.devices.channels[3].kick_count(), 0);
    }

    #[test]
    fn tb_midi_pitch_matches_keyboard_octaves_and_legato_preserves_envelope() {
        let mut tb = orb_engine::tb303::Tb303::new();
        tb.param_message(2, 64);
        tb.midi_note_on(36, 0.5, false);
        assert_eq!(tb.pitch, 3072 * 16);
        tb.env = 0.25;
        tb.midi_note_on(48, 0.9, true);
        assert_eq!(tb.pitch_target, 3840 * 16);
        assert_eq!(tb.pitch, 3072 * 16);
        assert_eq!(tb.env, 0.25);
        assert!(tb.acc_amount > 0.0);
        tb.midi_note_off();
        assert_eq!(tb.gate, 0.0);
        tb.midi_note_on(69, 0.5, false);
        let tables = Tables::new();
        let hz = tables.tb303_pitch[(tb.pitch >> 4) as usize] * 22050.0;
        assert!((hz - 440.0).abs() < 0.01);
    }

    #[test]
    fn tr909_step_accents_flams_and_closed_hat_level_reach_the_engine() {
        let mut p = Parameters::default();
        p.r9.steps[0].value = crate::params::integer("test hit", 2, 4095);
        p.r9.details[0].value = crate::params::integer("test flam", 2 | (2 << 12), 0x00ff_ffff);
        p.r9.controls[28].value = crate::params::integer("test closed hat", 37, 127);
        let mut r = Runtime::new(44100.0);
        r.apply(&p, &[None; 4]);
        let channel = &mut r.engine.frame.devices.channels[3];
        assert_eq!(channel.patterns_mut().unwrap()[3], 4);
        assert_eq!(channel.closed_hat_level(), 37);
    }
}
