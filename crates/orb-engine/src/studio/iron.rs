//! IRON percussion. Each TR synthesizes its own mono one-shots during device construction.
//! Each hit subsequently follows the TR's own level, accent, tune and envelope stages.

use super::audio_file::RATE;
use crate::samples::Sample;
use std::f64::consts::TAU;
use std::sync::Arc;

/// (Machine, native pattern column, voice). Column 7 on the 808 means MAR only.
pub const VOICES: [(usize, usize, &str); 10] = [
    (0, 3, "SUMP"),
    (0, 4, "STRUT"),
    (0, 5, "RIVET"),
    (0, 7, "LINK"),
    (0, 8, "COIL"),
    (0, 9, "STEAM"),
    (1, 3, "DIE"),
    (1, 4, "RAIL"),
    (1, 5, "LATCH"),
    (1, 10, "SHEAR"),
];

pub fn name(machine: usize, column: usize) -> Option<&'static str> {
    VOICES
        .iter()
        .find(|&&(m, c, _)| (m, c) == (machine, column))
        .map(|&(_, _, s)| s)
}

/// Immutable, indexed by native pattern column. The device keeps a strong reference to
/// every sample even after switching kits, so retriggers cannot free one on the callback.
#[derive(Clone, Debug)]
pub struct Bank {
    slots: [Option<Arc<Sample>>; 12],
}

impl Bank {
    /// Construct before sending the TR to the audio thread.
    pub fn new(machine: usize) -> Self {
        let mut slots: [Option<Arc<Sample>>; 12] = Default::default();
        for (i, (m, column, _)) in VOICES.into_iter().enumerate() {
            if m == machine {
                slots[column] = Some(Arc::new(synthesize(i)));
            }
        }
        Self { slots }
    }

    pub fn voice(&self, column: usize) -> Option<Arc<Sample>> {
        self.slots.get(column)?.clone()
    }
}

const D2: f64 = 73.416_191_979_351_88;
const A2: f64 = 110.0;
const HZ: f64 = RATE as f64;

fn frames(ms: f64) -> usize {
    (ms * HZ / 1_000.0).round() as usize
}

fn decay(ms: f64) -> f64 {
    libm::exp(-1_000.0 / (ms * HZ))
}

struct Hit {
    signal: Vec<f64>,
    seed: u32,
}

impl Hit {
    fn new(index: usize, ms: f64) -> Self {
        Self {
            signal: vec![0.0; frames(ms)],
            seed: 0x31a7_69de ^ (index as u32 + 1).wrapping_mul(0x9e37_79b9),
        }
    }

    /// A bank of struck modes. Each tuple gives frequency in Hz, decay in ms and gain.
    fn ring(&mut self, onset: f64, modes: &[(f64, f64, f64)]) {
        for &(hz, ms, gain) in modes {
            let angle = TAU * hz / HZ;
            let radius = decay(ms);
            let (s, c) = (libm::sin(angle) * radius, libm::cos(angle) * radius);
            let (mut x, mut y) = (gain, 0.0);
            for v in &mut self.signal[frames(onset)..] {
                *v += y;
                (x, y) = (x * c - y * s, x * s + y * c);
            }
        }
    }

    /// Tension relaxes quickly after the strike, leaving the tuned membrane.
    fn membrane(&mut self, hz: f64, loss_ms: f64, drop_hz: f64, bend_ms: f64) {
        let (loss, bend) = (decay(loss_ms), decay(bend_ms));
        let (mut amp, mut extra, mut phase) = (1.0, drop_hz, 0.0);
        for v in &mut self.signal {
            *v += amp * libm::sin(phase);
            phase += TAU * (hz + extra) / HZ;
            extra *= bend;
            amp *= loss;
        }
    }

    /// Filtered contact noise with independent attack and decay. Use a fixed stream per
    /// voice so audition, project reload and offline export produce the same strikes.
    fn air(&mut self, onset: f64, attack: f64, ms: f64, highpass: f64, gain: f64) {
        let (rise, fall) = (decay(attack), decay(ms));
        let pole = libm::exp(-TAU * highpass / HZ);
        let (mut env, mut start, mut low, mut high) = (gain, 1.0, 0.0, 0.0);
        for v in &mut self.signal[frames(onset)..] {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            let noise = f64::from(self.seed as i32) / 2_147_483_648.0;
            low += (1.0 - pole) * (noise - low);
            high += 0.68 * (noise - low - high);
            *v += (1.0 - start) * env * high;
            start *= rise;
            env *= fall;
        }
    }

    fn finish(mut self, peak: f64, grit: f64, cymbal: bool) -> Sample {
        let (mut last, mut z1, mut z2, mut high) = (0.0, 0.0, 0.0, 0.0);
        // A 23 Hz DC blocker. The CY stage already supplies a low-pass accumulator.
        let pole = if cymbal {
            0.0
        } else {
            libm::exp(-TAU * 23.0 / HZ)
        };
        let mut max = 0.0_f64;
        let len = self.signal.len();
        for (i, v) in self.signal.iter_mut().enumerate() {
            // Taper both edges and round off the impact. The 808 CY stage is a resonant
            // accumulator. Feed it a differentiated signal to keep dark TONE settings safe.
            let fade = (i as f64 / 12.0).min(1.0) * ((len - 1 - i) as f64 / 380.0).min(1.0);
            let x = *v / (1.0 + grit * v.abs());
            let diff = x - last;
            // Tame contact noise near Nyquist before the native pitch control speeds it up.
            high = pole * high + 0.25 * (diff + 2.0 * z1 + z2);
            *v = high * fade;
            (z1, z2) = (diff, z1);
            last = x;
            max = max.max(v.abs());
        }
        let scale = peak * f64::from(i16::MAX) / max;
        let pcm: Vec<_> = self
            .signal
            .iter()
            .map(|x| (x * scale).round() as i16)
            .collect();
        Sample::from_audio(&pcm)
    }
}

fn synthesize(i: usize) -> Sample {
    // At nominal tuning pitched bodies sit on D and A. Inharmonic overtones fall away
    // earlier so the groove stays in tune as the attack cuts through the kick.
    let (machine, column, _) = VOICES[i];
    match (machine, column) {
        (0, 3) => {
            let mut h = Hit::new(i, 318.0);
            h.membrane(D2, 54.0, 91.0, 3.8);
            h.ring(
                0.0,
                &[
                    (D2 * 2.0, 42.0, 0.37),
                    (438.0, 13.0, 0.21),
                    (1790.0, 4.0, 0.16),
                ],
            );
            h.air(0.0, 0.2, 5.0, 2000.0, 0.48);
            h.finish(0.59, 0.32, false)
        }
        (0, 4) => {
            let mut h = Hit::new(i, 262.0);
            h.membrane(A2, 42.0, 57.0, 2.6);
            h.ring(
                0.0,
                &[
                    (332.0, 31.0, 0.42),
                    (574.0, 24.0, 0.23),
                    (1610.0, 12.0, 0.20),
                ],
            );
            h.ring(7.5, &[(881.0, 14.0, 0.21), (2384.0, 5.0, 0.26)]);
            h.air(0.0, 0.1, 6.0, 1200.0, 0.50);
            h.finish(0.57, 0.23, false)
        }
        (0, 5) => {
            let mut h = Hit::new(i, 174.0);
            h.membrane(2.0 * D2, 26.0, 83.0, 1.8);
            h.ring(
                0.0,
                &[
                    (588.0, 21.0, 0.54),
                    (1483.0, 13.0, 0.51),
                    (4393.0, 5.0, 0.21),
                ],
            );
            h.ring(3.1, &[(2197.0, 18.0, 0.33), (3051.0, 21.0, 0.27)]);
            h.air(0.0, 0.15, 5.0, 3200.0, 0.8);
            h.finish(0.58, 0.34, false)
        }
        (0, 7) => {
            let mut h = Hit::new(i, 97.0);
            h.air(0.0, 0.25, 6.5, 5100.0, 1.3);
            h.ring(
                0.0,
                &[
                    (3875.0, 4.8, 0.18),
                    (6023.0, 7.0, 0.23),
                    (9370.0, 3.0, 0.17),
                ],
            );
            h.air(17.2, 0.22, 9.5, 3800.0, 1.1);
            h.ring(17.2, &[(2831.0, 6.0, 0.29), (5897.0, 11.0, 0.19)]);
            h.finish(0.58, 0.12, false)
        }
        (0, 8) => {
            let mut h = Hit::new(i, 392.0);
            h.ring(
                0.0,
                &[
                    (440.0, 63.0, 0.65),
                    (881.0, 47.0, 0.53),
                    (2230.0, 17.0, 0.34),
                ],
            );
            h.ring(
                0.6,
                &[
                    (447.0, 39.0, -0.24),
                    (1325.0, 37.0, 0.31),
                    (3982.0, 8.0, 0.26),
                ],
            );
            h.air(0.0, 0.2, 12.0, 2500.0, 0.84);
            h.finish(0.57, 0.18, false)
        }
        (0, 9) => {
            let mut h = Hit::new(i, 366.0);
            h.air(0.0, 0.9, 21.0, 3100.0, 1.1);
            h.air(8.0, 22.0, 63.0, 1300.0, 0.86);
            h.ring(
                1.0,
                &[
                    (1468.0, 32.0, 0.17),
                    (2710.0, 41.0, 0.14),
                    (5796.0, 12.0, 0.12),
                ],
            );
            h.finish(0.50, 0.19, true)
        }
        (1, 3) => {
            let mut h = Hit::new(i, 250.0);
            h.membrane(2.0 * D2, 45.0, 194.0, 2.4);
            h.ring(
                0.0,
                &[
                    (294.0, 25.0, 0.66),
                    (696.0, 17.0, 0.48),
                    (3130.0, 9.0, 0.41),
                ],
            );
            h.air(0.0, 0.12, 4.9, 900.0, 1.1);
            h.finish(0.68, 0.62, false)
        }
        (1, 4) => {
            let mut h = Hit::new(i, 324.0);
            h.ring(
                0.0,
                &[
                    (220.0, 55.0, 0.93),
                    (443.0, 41.0, 0.47),
                    (1101.0, 31.0, 0.44),
                ],
            );
            h.ring(
                1.8,
                &[
                    (1537.0, 29.0, -0.48),
                    (3157.0, 16.0, 0.64),
                    (6217.0, 6.0, 0.26),
                ],
            );
            h.air(0.0, 0.2, 11.0, 1700.0, 0.96);
            h.finish(0.63, 0.39, false)
        }
        (1, 5) => {
            let mut h = Hit::new(i, 95.0);
            h.air(0.0, 0.1, 11.0, 3900.0, 1.1);
            h.ring(
                0.0,
                &[
                    (2971.0, 7.0, 0.19),
                    (5741.0, 13.0, 0.27),
                    (8063.0, 11.0, 0.15),
                ],
            );
            h.air(9.2, 0.42, 4.0, 6200.0, 1.2);
            h.finish(0.51, 0.29, false)
        }
        (1, 10) => {
            let mut h = Hit::new(i, 478.0);
            h.air(0.0, 0.5, 34.0, 2400.0, 1.1);
            h.air(12.0, 4.5, 73.0, 4500.0, 1.45);
            h.ring(
                0.0,
                &[
                    (3427.0, 21.0, 0.22),
                    (5182.0, 29.0, 0.24),
                    (10027.0, 18.0, 0.16),
                ],
            );
            h.ring(
                8.7,
                &[
                    (4205.0, 51.0, 0.16),
                    (7277.0, 43.0, -0.19),
                    (9394.0, 59.0, 0.12),
                ],
            );
            h.finish(0.51, 0.26, false)
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_requested_slots_are_mapped_and_repeat_without_allocation() {
        for (machine, slots) in [(0, &[3, 4, 5, 7, 8, 9][..]), (1, &[3, 4, 5, 10][..])] {
            let bank = Bank::new(machine);
            let other = Bank::new(machine);
            for col in 0..=12 {
                let expected = slots.contains(&col);
                assert_eq!(name(machine, col).is_some(), expected);
                assert_eq!(bank.voice(col).is_some(), expected);
                if let Some(sample) = bank.voice(col) {
                    assert!(Arc::ptr_eq(&sample, &bank.voice(col).unwrap()));
                    assert_eq!(sample, other.voice(col).unwrap());
                }
            }
        }
    }

    #[test]
    fn industrial_hits_are_bounded_and_fade_to_zero() {
        let banks = [Bank::new(0), Bank::new(1)];
        for (machine, col, label) in VOICES {
            let sample = banks[machine].voice(col).unwrap();
            let pcm = sample.audio();
            assert_eq!(pcm.first(), Some(&0));
            assert_eq!(pcm.last(), Some(&0));
            let dc = pcm.iter().map(|&x| f64::from(x)).sum::<f64>() / pcm.len() as f64;
            let peak = pcm.iter().map(|x| x.unsigned_abs()).max().unwrap();
            let energy: f64 = pcm
                .iter()
                .take(RATE / 10)
                .map(|&x| (f64::from(x) / 32768.0).powi(2))
                .sum();
            let rms = (energy / (HZ * 0.1)).sqrt();
            assert!(dc.abs() < 10.0, "{label} DC {dc}");
            assert!((14000..=23500).contains(&peak), "{label} peak {peak}");
            assert!((0.05..0.23).contains(&rms), "{label} rms {rms}");
        }
    }

    #[test]
    fn steam_leaves_headroom_through_every_native_tone_filter_at_unity() {
        let steam = Bank::new(0).voice(9).unwrap();
        for pole in crate::tables::data::TR808_TONE {
            let mut y = 0.0;
            for &sample in steam.audio() {
                y = f64::from(pole) * y + f64::from(sample) / 32768.0;
                assert!(y.abs() < 0.91, "tone pole {pole}, amplitude {y}");
            }
        }
    }
}
