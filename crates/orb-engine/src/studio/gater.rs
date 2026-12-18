//! Per-synth rhythmic gate. TR events drive the gain before the synth joins the TB bus.
//! The envelope never retriggers the notes, the filter, or the modulation oscillators.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gater {
    pub enabled: bool,
    /// Same drum routes as the sampler: 3 = TR-808, 4 = TR-909.
    pub source: u8,
    /// Native pattern column 1..=11. Accent is not a sound.
    pub instrument: u8,
    /// Sixteenth notes, independent of the synth's phrase step rate.
    pub hold: f64,
    pub depth: f64,
    pub attack_ms: f64,
    pub release_ms: f64,
}

impl Default for Gater {
    fn default() -> Self {
        Self {
            enabled: false,
            source: 4,
            instrument: 1,
            hold: 0.5,
            depth: 1.0,
            attack_ms: 2.0,
            release_ms: 35.0,
        }
    }
}

impl Gater {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn sanitize(&mut self) {
        fn bounded(v: f64, fallback: f64, min: f64, max: f64) -> f64 {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                fallback
            }
        }
        let defaults = Self::default();
        self.source = self.source.clamp(3, 4);
        self.instrument = self.instrument.clamp(1, 11);
        self.hold = bounded(self.hold, defaults.hold, 0.125, 16.0);
        self.depth = bounded(self.depth, defaults.depth, 0.0, 1.0);
        self.attack_ms = bounded(self.attack_ms, defaults.attack_ms, 0.1, 100.0);
        self.release_ms = bounded(self.release_ms, defaults.release_ms, 1.0, 500.0);
    }
}

pub(super) struct Envelope {
    route: Option<(u8, u8)>,
    ticks_left: f64,
    gain: f64,
    floor: f64,
    attack: f64,
    release: f64,
    advance: f64,
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            route: None,
            ticks_left: 0.0,
            gain: 1.0,
            floor: 1.0,
            attack: 1.0,
            release: 1.0,
            advance: 0.0,
        }
    }
}

impl Envelope {
    pub(super) fn active(&self) -> bool {
        self.route.is_some()
    }

    pub(super) fn close(&mut self) {
        self.ticks_left = 0.0;
    }

    pub(super) fn begin(
        &mut self,
        config: Gater,
        hits: &[[u64; 12]; 2],
        ticks_per_frame: f64,
        playing: bool,
        fresh: bool,
    ) {
        // Audition and live keys must stay audible with the transport stopped.
        if !playing || !config.enabled {
            self.route = None;
            self.ticks_left = 0.0;
            self.floor = 1.0;
            self.attack = 1.0 / 132.3; // about 3 ms to return to dry
            return;
        }
        let route = (config.source, config.instrument);
        if self.route != Some(route) {
            self.route = Some(route);
            self.ticks_left = 0.0;
        }
        self.floor = 1.0 - config.depth;
        if fresh {
            // Do not leak the beginning of a held chord before the first TR hit.
            self.gain = self.floor;
        }
        let machine = usize::from(config.source.clamp(3, 4) - 3);
        if hits[machine][usize::from(config.instrument.clamp(1, 11))] != 0 {
            self.ticks_left = config.hold * 48.0;
        }
        self.advance = ticks_per_frame;
        self.attack = 1.0 - (-1.0 / (config.attack_ms * 44.1)).exp();
        self.release = 1.0 - (-1.0 / (config.release_ms * 44.1)).exp();
    }

    #[inline]
    pub(super) fn apply(&mut self, sample: f32) -> f32 {
        if self.route.is_none() && self.gain == 1.0 {
            return sample;
        }
        let target = if self.ticks_left > 1e-10 {
            self.ticks_left -= self.advance;
            1.0
        } else {
            self.floor
        };
        let factor = if target > self.gain {
            self.attack
        } else {
            self.release
        };
        super::smooth(&mut self.gain, target, factor);
        sample * self.gain as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Devices, Engine};
    use crate::studio::{
        AcidSound, Studio, acid_live::Event, acid_synth::Slot, convolution::Convolver,
    };
    use crate::tables::Tables;
    use std::sync::Arc;

    const NONE: [[u64; 12]; 2] = [[0; 12]; 2];

    fn key(machine: usize, column: usize) -> [[u64; 12]; 2] {
        let mut hits = NONE;
        hits[machine][column] = 1;
        hits
    }

    fn gate(source: u8, instrument: u8) -> Gater {
        Gater {
            enabled: true,
            source,
            instrument,
            attack_ms: 0.1,
            release_ms: 1.0,
            ..Gater::default()
        }
    }

    #[test]
    fn old_slots_are_dry_and_patch_changes_preserve_the_gater() {
        let original = Slot::default();
        let data = serde_json::to_value(&original).unwrap();
        assert!(data.get("gater").is_none());
        let mut slot: Slot = serde_json::from_value(data).unwrap();
        assert_eq!(slot.gater, Gater::default());
        let config = gate(3, 11);
        slot.gater = config;
        slot.select_factory_preset(2);
        let mut other = Slot::default();
        AcidSound::prepare(&mut slot).apply(&mut other);
        assert_eq!(other.gater, config);
        let copy: Slot = serde_json::from_slice(&serde_json::to_vec(&other).unwrap()).unwrap();
        assert_eq!(copy.gater, config);
        slot.gater = Gater {
            enabled: true,
            source: 99,
            instrument: 0,
            hold: f64::INFINITY,
            depth: -2.0,
            attack_ms: f64::NAN,
            release_ms: 999.0,
        };
        slot.sanitize_sound();
        assert_eq!(
            slot.gater,
            Gater {
                enabled: true,
                depth: 0.0,
                release_ms: 500.0,
                ..Gater::default()
            }
        );
    }

    #[test]
    fn all_twenty_two_sources_ignore_other_drums_and_retarget_without_a_stale_hit() {
        for machine in 0..2 {
            for col in 1..=11 {
                let mut envelope = Envelope::default();
                let mut settings = gate(3 + machine as u8, col as u8);
                settings.depth = 0.75;
                let mut others = [[1; 12]; 2];
                others[machine][col] = 0;
                envelope.begin(settings, &others, 0.01, true, true);
                assert_eq!(envelope.apply(1.0), 0.25);
                envelope.begin(settings, &key(machine, col), 0.01, true, false);
                for _ in 0..64 {
                    envelope.apply(1.0);
                }
                assert!(envelope.gain > 0.99);
                settings.instrument = col as u8 % 11 + 1;
                envelope.begin(settings, &NONE, 0.01, true, false);
                assert_eq!(envelope.ticks_left, 0.0);
                assert!(envelope.apply(1.0) > 0.9);
                for _ in 0..512 {
                    envelope.apply(1.0);
                }
                assert!((envelope.gain - 0.25).abs() < 0.00001);
                settings.enabled = false;
                envelope.begin(settings, &NONE, 0.01, true, false);
                assert!(envelope.apply(1.0) < 0.27);
                for _ in 0..4096 {
                    envelope.apply(1.0);
                }
                assert_eq!(envelope.apply(-0.75), -0.75);
            }
        }
    }

    #[test]
    fn hold_counts_project_ticks_and_retriggers_without_a_gap() {
        let mut env = Envelope::default();
        let config = gate(4, 8);
        env.begin(config, &key(1, 8), 0.125, true, true);
        for _ in 0..64 {
            env.apply(1.0);
        }
        assert_eq!(env.ticks_left, 16.0);
        env.begin(config, &key(1, 8), 0.125, true, false);
        assert!(env.apply(1.0) > 0.99);
        for _ in 1..64 {
            env.apply(1.0);
        }
        env.begin(config, &NONE, 0.25, true, false);
        for _ in 0..64 {
            assert!(env.apply(1.0) > 0.99);
        }
        assert_eq!(env.ticks_left, 0.0);
        assert!(env.apply(1.0) < 0.99);
    }

    #[test]
    fn only_the_armed_synth_opens_and_the_layered_tb_never_reaches_its_space_tap() {
        let mut s = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
        for (row, slot) in s.settings.synth_slots.iter_mut().enumerate() {
            slot.enabled = true;
            slot.tb_enabled = Some(true);
            slot.macros[3] = 1.0;
            slot.gater = if row == 0 { gate(3, 11) } else { gate(4, 8) };
            slot.patch.attack = 0.0;
        }
        let mut tick = 0.0;
        let mut step = |studio: &mut Studio, hits, playing| {
            studio.begin();
            studio.synth_gaters(&hits, 0.01, playing);
            let mut out = [[0.125; 64]; 2];
            for (row, bus) in out.iter_mut().enumerate() {
                studio.synth_channel(row, bus, tick, 0.01, playing);
                for (i, &v) in bus.iter().enumerate() {
                    studio.strip_sample(row, i, v, 1.0, 1.0);
                }
            }
            if playing {
                tick += 0.64;
            }
            out
        };
        for _ in 0..16 {
            step(&mut s, NONE, false);
        } // a parked transport with active synths
        for _ in 0..32 {
            assert_eq!(step(&mut s, NONE, true), [[0.125; 64]; 2]);
            assert_eq!(s.send, [[0.0; 64]; 2]);
        }
        for notes in s.synth_notes() {
            assert_eq!(notes.into_iter().filter(|n| *n != 0).count(), 4);
        }
        let out = step(&mut s, key(1, 8), true);
        assert_eq!(out[0], [0.125; 64]);
        assert!(out[1].iter().any(|v| (v - 0.125).abs() > 0.001));
        assert!(s.send.iter().flatten().any(|v| v.abs() > 0.001));
        let out = step(&mut s, key(0, 11), true);
        assert!(out[0].iter().any(|v| (v - 0.125).abs() > 0.001));
        for _ in 0..70 {
            step(&mut s, NONE, true);
        }
        assert_eq!(step(&mut s, NONE, false), [[0.125; 64]; 2]);
        s.live_note(
            1,
            Event::Audition {
                notes: [57, 60, 65, 69],
                frames: 4410,
            },
            0.0,
            0.01,
        );
        for _ in 0..12 {
            step(&mut s, NONE, false);
        }
        let preview = step(&mut s, NONE, false);
        assert!(preview[1].iter().any(|v| (v - 0.125).abs() > 0.001));
        assert_eq!(preview[0], [0.125; 64]);
    }

    #[test]
    fn native_delay_repeats_the_gated_chord_and_depth_zero_is_exact_bypass() {
        use crate::samples::{COUNT, Sample, SampleSet};
        use crate::song::Device;

        let tables = Arc::new(Tables::new());
        let samples = Arc::new(SampleSet::from_samples(vec![
            Sample::from_audio(&[0; 128]);
            COUNT
        ]));
        let step = crate::delay::length(137_000, 1, 1) as usize;
        let render = |enabled, depth, send| {
            let mut e = Engine::new(tables.clone(), Devices::implemented(Some(samples.clone())));
            let mut studio = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
            studio.settings.enabled = false;
            let slot = &mut studio.settings.synth_slots[0];
            slot.enabled = true;
            slot.gater = Gater {
                enabled,
                depth,
                hold: 0.125,
                ..gate(3, 1)
            };
            slot.patch.attack = 0.0;
            e.frame.studio = Some(Box::new(studio));
            e.set_tempo(137_000);
            for row in 0..4 {
                e.mixer_channel(row, 0, u8::from(row == 0));
            }
            e.mixer_channel(0, 3, send);
            e.device_param(Device::Delay, 1, 2);
            e.device_param(Device::Delay, 3, 0);
            let pattern = e.frame.devices.channels[2].patterns_mut().unwrap();
            pattern[2 + 12 + 1] = 1;
            e.play();
            let mut pcm = vec![0; 2 * 5 * step];
            for block in pcm.chunks_mut(1024) {
                e.render(block, block.len() / 2);
            }
            pcm
        };
        let dry = render(true, 1.0, 0);
        let wet = render(true, 1.0, 127);
        let silent = |segment: &[i16]| segment.iter().all(|v| v.unsigned_abs() < 5);
        assert!(silent(&wet[..step]));
        assert!(!silent(&dry[2 * step..3 * step]));
        assert!(silent(&dry[4 * step..]));
        assert!(!silent(&wet[6 * step..7 * step]));
        assert!(silent(&wet[8 * step..]));
        assert!(render(false, 1.0, 127) == render(true, 0.0, 127));
    }

    #[test]
    fn the_first_shifted_hit_opens_in_its_actual_audio_block_even_with_the_tr_muted() {
        use crate::samples::{COUNT, Sample, SampleSet};
        let samples = SampleSet::from_samples(vec![Sample::from_audio(&[0; 128]); COUNT]);
        let mut e = Engine::new(
            Arc::new(Tables::new()),
            Devices::implemented(Some(Arc::new(samples))),
        );
        let mut studio = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
        let slot = &mut studio.settings.synth_slots[1];
        slot.enabled = true;
        slot.tb_enabled = Some(true);
        slot.gater = gate(4, 8);
        slot.patch.attack = 0.0;
        Arc::make_mut(&mut studio.settings.kits[1]).lanes[8].delay_ms = 25;
        e.frame.studio = Some(Box::new(studio));
        e.set_tempo(137_000);
        e.mixer_channel(3, 0, 0);
        let pattern = e.frame.devices.channels[3].patterns_mut().unwrap();
        pattern[2 + 8] = 1;
        e.play();
        let mut hit = false;
        for block in 0..64 {
            e.frame.block(&mut [0.0; 64], &mut [0.0; 64]).unwrap();
            let tapped = e.frame.studio.as_ref().unwrap().synths[1].dry;
            let triggered = e.frame.devices.channels[3].drum_trigger_count(8) != 0;
            if triggered {
                assert!(block >= 17);
                assert!(tapped.iter().any(|v| v.abs() > 0.0001));
                hit = true;
                break;
            }
            assert_eq!(tapped, [0.0; 64]);
        }
        assert!(hit);
    }
}
