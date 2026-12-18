//! Alloy. Additive synthesis with two pitch anchors and six moving modes per note.
//! Calculate the spectrum once per note or control block, except during mono glide.
//! The pitch anchors keep the played chord in tune as the other partials move.

use super::{Bank, wrap_cycle};
use crate::studio::acid_synth::{Patch, RATE};
use std::f32::consts::TAU;

const N: usize = 8;

#[derive(Clone, Copy, Default)]
pub(super) struct Spectrum {
    increments: [f32; N],
    levels: [f32; N],
}

#[derive(Clone, Copy, Default)]
pub(super) struct Voice {
    phases: [f32; N],
    levels: [f32; N],
}

#[derive(Clone, Copy)]
pub(super) struct Controls {
    material: u8,
    brightness: f32,
    spread: f32,
    drift: f32,
    metal: f32,
    phase: f32,
    motion: f32,
}

impl Controls {
    pub fn new(
        p: &Patch,
        color: f32,
        offsets: [f32; 2],
        metal: f32,
        phase: f32,
        motion: f32,
    ) -> Self {
        Self {
            material: p.fm_algorithm,
            brightness: (p.wave_a + color + offsets[0]).clamp(0.0, 1.0),
            spread: (p.wave_b + offsets[1]).clamp(0.0, 1.0),
            drift: p.detune,
            metal,
            phase,
            motion: p.lfo_depth * (0.25 + 0.75 * motion),
        }
    }

    pub fn spectrum(self, delta: f32) -> Spectrum {
        let hz = delta * RATE;
        let mut spectrum = Spectrum::default();
        let bright = self.brightness;
        let stretch = self.spread * self.spread;
        let metal = self.metal;
        let depth = self.motion;
        let phase = self.phase;
        // A pitch-dependent phase keeps a four-note chord from pulsing in lockstep.
        let skew = (hz * 0.01367).fract();
        let pulse = |x: f32| 0.5 + 0.5 * (x * TAU).cos();
        let mut add = |i: usize, ratio: f32, amplitude: f32| {
            let increment = delta * ratio;
            // Silence partials above 20.7 kHz and fade from 11.9 kHz.
            spectrum.increments[i] = increment.min(0.47);
            spectrum.levels[i] = amplitude * ((0.47 - increment) * 5.0).clamp(0.0, 1.0);
        };
        let motor = self.material == 2;
        let teeth = pulse(phase * 3.0).powi(4);
        let shaft = pulse(phase * 4.0 - 0.125).powi(3);
        let spin = if motor {
            1.0 - depth * (0.87 - 0.70 * teeth - 0.34 * shaft)
        } else {
            1.0
        };
        add(0, 1.0, (0.63 - 0.34 * metal) * spin);
        // Slightly displaced unison. Oscillator ratios never add a fixed third or fifth.
        add(
            1,
            1.0 + 0.0105 * self.drift,
            (0.095 + 0.14 * self.drift) * spin,
        );
        for n in 0..6 {
            let x = n as f32;
            let drift = [1., -1., 0.71, -0.5, 0.33, -0.27][n] * self.drift * 0.004;
            let (ratio, gain) = match self.material {
                1 => {
                    // Glass. High bending modes bloom independently of the gate.
                    // Brightness moves the strike point from rim to centre.
                    let ratio = [2., 3., 5., 8., 11., 16.][n]
                        + [0.23, 0.85, 1.47, 2.7, 3.27, 5.35][n] * stretch;
                    let glint = pulse((2. + x) * phase + skew + x * 0.38).powi(4);
                    let spot = 1.0 / (1.0 + (x - 4.4 * bright).powi(2));
                    let gain = (0.085 + 0.33 * spot) * (1.0 + depth * (3.4 * glint - 0.93));
                    (ratio, gain)
                }
                2 => {
                    // Motor. Two independently gated sets of teeth, 3 against 4.
                    let ratio = [2., 3., 4., 7., 9., 13.][n]
                        + [0., 0.05, 0.15, 0.25, 0.42, 0.73][n] * stretch;
                    let level = if n % 2 == 0 { teeth } else { shaft };
                    let gain = (0.43 / (1.0 + x * (1.4 - bright)) + 0.06 * bright)
                        * (1.0 + depth * (2.6 * level - 0.91));
                    (ratio, gain)
                }
                3 => {
                    // Choir. Three vowel formants stay near fixed frequencies across
                    // the keyboard. Swap the silent partner as each formant crosses
                    // a harmonic, preserving the phase of the audible partner.
                    let formant = [
                        310. + 475. * bright,
                        880. + 1350. * self.spread,
                        2270. + 880. * bright,
                    ][n / 2];
                    let center = (formant / hz.max(1.0)).max(2.0);
                    let lower = center.floor();
                    let ratio = if lower as usize % 2 == n % 2 {
                        lower
                    } else {
                        lower + 1.0
                    };
                    let weight = (1.0 - (center - ratio).abs()).max(0.0);
                    let gain = [0.49, 0.27, 0.05 + 0.095 * bright][n / 2] * weight.sqrt();
                    (ratio, gain)
                }
                _ => {
                    // Plate. A stretched harmonic series with a moving bowing point.
                    let h = x + 2.0;
                    let ratio = h * (1.0 + (h * h - 1.0) * 0.010 * stretch).sqrt();
                    let bow = pulse(phase + x * 0.185 + skew * 0.19);
                    let gain = (0.51 / (1.0 + 0.95 * x) + 0.09 * bright)
                        * (1.0 + depth * (1.4 * bow - 0.70));
                    (ratio, gain)
                }
            };
            let tilt = (1. - 0.17 * x * (1.0 - bright)).max(0.0);
            add(n + 2, ratio * (1.0 + drift), gain * metal * tilt);
        }
        spectrum
    }
}

impl Voice {
    #[inline]
    pub fn sample(&mut self, bank: &Bank, spectrum: &Spectrum) -> f32 {
        let mut output = 0.0;
        for i in 0..N {
            // Smooth even abrupt changes of material and square-wave modulation.
            self.levels[i] += (spectrum.levels[i] - self.levels[i]) * 0.017;
            if self.levels[i] < 1e-12 {
                self.levels[i] = 0.0;
            }
            output += bank.sine(self.phases[i]) * self.levels[i];
            self.phases[i] = wrap_cycle(self.phases[i] + spectrum.increments[i]);
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::BLOCK;
    use crate::studio::acid_presets::{ALLOY_START, PRESETS, VOICE_START};
    use crate::studio::acid_synth::{Instrument, Slot};
    use crate::studio::fft::{Complex, Fft};

    #[test]
    fn all_materials_keep_the_root_and_roll_off_above_the_audio_band() {
        for material in 0..4 {
            for value in [0.0, 0.5, 1.0] {
                let p = Patch {
                    fm_algorithm: material,
                    wave_a: value,
                    wave_b: 1.0 - value,
                    detune: value,
                    lfo_depth: 1.0,
                    ..Patch::INIT
                };
                let c = Controls::new(&p, value - 0.5, [0.0; 2], value, 0.275, 1.0);
                for note in 0..=127 {
                    let delta = 440.0 * 2.0_f32.powf((note as f32 - 69.0) / 12.0) / RATE;
                    let s = c.spectrum(delta);
                    assert_eq!(s.increments[0], delta);
                    assert!(s.levels[0] > 0.0);
                    for i in 0..N {
                        assert!((0.0..=0.47).contains(&s.increments[i]));
                        assert!((0.0..=2.0).contains(&s.levels[i]));
                        if s.increments[i] == 0.47 {
                            assert_eq!(s.levels[i], 0.0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn held_d_minor_seventh_has_four_roots_distinct_spectra_and_room_for_the_kick() {
        const WINDOW: usize = 16384;
        let bank = Bank::new();
        let fft = Fft::new(WINDOW);
        let mut spectra: Vec<Vec<f64>> = Vec::new();
        let advance = 137.0 * 192.0 / (60.0 * f64::from(RATE));
        for (i, (name, patch)) in PRESETS[ALLOY_START..VOICE_START].iter().enumerate() {
            assert_eq!(patch.osc_mode, 5);
            assert_eq!(usize::from(patch.fm_algorithm), i % 4);
            assert!(!patch.mono && patch.compensated && patch.sub == 0.0);
            let mut slot = Slot::default();
            slot.enabled = true;
            slot.select_factory_preset(ALLOY_START + i);
            let mut synth = Instrument::default();
            let mut audio = vec![Complex::default(); WINDOW];
            let mut power = vec![0.0; WINDOW / 2];
            let mut frame = 0;
            // Average four windowed spectra of the same held chord at the same level.
            for _ in 0..4 {
                for chunk in audio.chunks_mut(BLOCK) {
                    let mut block = [0.0; BLOCK];
                    synth.render(
                        &bank,
                        &slot,
                        &mut block,
                        frame as f64 * advance,
                        advance,
                        true,
                    );
                    frame += BLOCK;
                    for (dst, x) in chunk.iter_mut().zip(block) {
                        let side = synth.spread(x, slot.macro_value(2));
                        assert!(f64::from(x.abs()) + side.abs() < 0.85, "{name}");
                        *dst = Complex {
                            re: f64::from(x),
                            im: 0.0,
                        };
                    }
                }
                for (j, bin) in audio.iter_mut().enumerate() {
                    let phase = std::f64::consts::TAU * j as f64 / WINDOW as f64;
                    bin.re *= 0.5 - 0.5 * phase.cos();
                }
                fft.run(&mut audio, false);
                for (sum, bin) in power.iter_mut().zip(&audio) {
                    *sum += bin.re * bin.re + bin.im * bin.im;
                }
            }
            let total = power.iter().sum::<f64>();
            let bin = |hz: f64| (hz * WINDOW as f64 / f64::from(RATE)).round() as usize;
            assert!(
                power[..bin(95.0)].iter().sum::<f64>() < 0.004 * total,
                "{name}"
            );
            for note in [50, 57, 60, 65] {
                let at = bin(440.0 * 2.0_f64.powf((f64::from(note) - 69.0) / 12.0));
                assert!(
                    power[at - 1..=at + 1].iter().sum::<f64>() > 0.0004 * total,
                    "{name} {note}"
                );
            }
            // Normalization makes this independent of overall patch gain.
            for value in &mut power {
                *value = (*value / total).sqrt();
            }
            for (j, prior) in spectra.iter().enumerate() {
                let similarity = power.iter().zip(prior).map(|(a, b)| a * b).sum::<f64>();
                assert!(
                    similarity < 0.91,
                    "{name} vs {}: {similarity}",
                    PRESETS[ALLOY_START + j].0
                );
            }
            spectra.push(power);
        }
    }
}
