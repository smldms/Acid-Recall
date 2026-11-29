use crate::params::Parameters;
use orb_engine::frame::{Devices, Engine};
use orb_engine::song::Device;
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
}

impl Runtime {
    pub fn new(rate: f32) -> Self {
        let engine = Engine::new(
            Arc::new(Tables::new()),
            Devices::implemented(Some(rbm::standard::builtin_samples())),
        );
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
        self.block.fill(0);
        self.cursor = 64;
        self.history.fill([0.0; 2]);
        self.write = 0;
        self.position = 0.0;
        self.consumed = -1;
    }

    pub fn seek(&mut self, beat: f64) {
        self.engine.halt();
        self.engine.reset();
        self.engine.frame.devices.silence_all();
        self.engine
            .locate((beat.max(0.0) * 192.0).round().min(i32::MAX as f64) as u32);
        self.clear_audio();
    }

    pub fn apply(&mut self, p: &Parameters, midi_patterns: &[Option<u8>; 4]) {
        self.engine.set_shuffle(p.shuffle.value() as u8);
        self.engine
            .device_param(Device::Delay, 0, p.delay.value() as u8);
        self.engine
            .device_param(Device::Delay, 1, p.delay_steps.value() as u8);
        self.engine.device_param(Device::Delay, 2, 1);
        self.engine
            .device_param(Device::Delay, 3, p.feedback.value() as u8);
        self.engine.device_param(Device::Distortion, 0, 1);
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
                    let bytes: [u8; 12] = std::array::from_fn(|k| ((value >> k) & 1) as u8);
                    self.engine.step(d, pat, step as u8, &bytes);
                }
            }
        }
    }

    fn native(&mut self) -> [f32; 2] {
        if self.cursor == 64 {
            // Always render whole engine blocks. The legacy render API does not support
            // repeatedly requesting fewer samples than its pending leftover block.
            self.block.fill(0);
            self.engine.render(&mut self.block, 64);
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
