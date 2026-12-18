//! Modern Studio insert. Each strip owns its control ramps. The original
//! insert, including the reference waveshaper tables, stays in crate::dist.

mod pedal;

use crate::frame::{Block, BlockContext, InsertEffect};
use pedal::Pedal;

#[derive(Default)]
pub(super) struct Drive {
    amount: f64,
    shape: f64,
    weights: [f64; 2],
    pedals: [Pedal; 2],
}

impl Drive {
    fn process<T: Copy + Into<f64>>(
        &mut self,
        audio: &mut [T],
        routed: bool,
        [on, amount, shape]: [u8; 3],
        drums: bool,
        model: u8,
        cast: impl Fn(f64) -> T,
    ) {
        let amount = if routed && on != 0 {
            f64::from(amount.min(127)) / 127.0
        } else {
            0.0
        };
        let shape = f64::from(shape.min(127)) / 127.0;
        let target = [f64::from(model == 1), f64::from(model == 2)];
        if self.amount == 0.0 {
            self.weights = target;
            if model != 0 || amount == 0.0 {
                self.shape = shape;
            }
        }
        if amount == 0.0 && self.amount == 0.0 {
            return; // exact bypass, including f64 sampler audio
        }

        // A full travel takes 8.7 ms at 44.1 kHz. A bounded slew reaches
        // exact bypass even if the global switch or the route is recalled.
        const STEP: f64 = 1.0 / 384.0;
        for sample in audio {
            self.amount += (amount - self.amount).clamp(-STEP, STEP);
            self.shape += (shape - self.shape).clamp(-STEP, STEP);
            // One invalid input must not poison the feedback filters.
            let x = (*sample).into();
            let x = if x.is_finite() { x } else { 0.0 };
            let a = self.amount;
            let s = self.shape;
            // Slew independent weights so even another model change during
            // a transition cannot snap the signal back to a previous state.
            for (w, goal) in self.weights.iter_mut().zip(target) {
                *w += (goal - *w).clamp(-STEP, STEP);
            }
            let [plus, rat] = self.weights;
            let soft = (1.0 - plus - rat).max(0.0);
            let mut y = 0.0;
            if plus > 0.0 {
                y += plus * self.pedals[0].sample::<false>(x, a, s, drums);
            }
            if rat > 0.0 {
                y += rat * self.pedals[1].sample::<true>(x, a, s, drums);
            }
            if soft > 0.0 {
                // Keep the dry attack in parallel. SHAPE continuously hardens
                // the shoulder (quadratic to quartic) without waveshaper row
                // changes. Even at full drive the gain stays in [0.62, 1.5].
                let knee = if drums { 4.0 } else { 9.0 };
                let u = x * (1.0 + knee * a * a);
                let q = u * u;
                let wet = 1.0 / (1.0 + q * (1.0 - s + s * q));
                let dry = if drums { 0.74 } else { 0.62 };
                let gain = dry + (1.5 - dry) * wet;
                y += soft * (x * (1.0 + a * (gain - 1.0)));
            }
            *sample = cast(if a == 0.0 { x } else { y });
        }
        for (pedal, weight) in self.pedals.iter_mut().zip(self.weights) {
            if self.amount == 0.0 || weight == 0.0 {
                *pedal = Pedal::default();
            } else {
                pedal.flush();
            }
        }
    }
}

impl super::Studio {
    /// Reuse the native controls and input meter. Unknown/custom inserts
    /// retain their own signal processing.
    pub(crate) fn drive_channel(
        &mut self,
        channel: usize,
        routed: bool,
        effect: &mut dyn InsertEffect,
        bus: &mut Block,
        ctx: &BlockContext<'_>,
    ) -> bool {
        let Some(controls) = effect.studio_drive_controls(routed, bus, ctx) else {
            return false;
        };
        self.drives[channel].process(
            bus,
            routed,
            controls,
            channel >= 2,
            self.settings.drive_model,
            |x| x as f32,
        );
        true
    }

    pub(super) fn drive_sampler(&mut self, controls: &[u8]) {
        let [on, amount, shape, ..] = *controls else {
            return;
        };
        // Both sides advance even when silent, keeping stereo ramps in sync.
        for (drive, side) in self.drives[4..].iter_mut().zip(&mut self.sampler_bus.dry) {
            drive.process(
                side,
                self.settings.sampler_bus.dist,
                [on, amount, shape],
                false,
                self.settings.drive_model,
                |x| x,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dist::Distortion;
    use crate::studio::{Studio, convolution::Convolver};
    use crate::tables::Tables;

    #[test]
    fn soft_saturation_is_odd_monotone_and_bounded_including_full_drive() {
        for drums in [false, true] {
            for amount in [0, 40, 70, 100, 127] {
                for shape in 0..=127 {
                    let mut drive = Drive::default();
                    let controls = [1, amount, shape];
                    drive.process(&mut [0.0; 400], true, controls, drums, 0, |x| x);
                    let mut ramp: [f64; 513] = std::array::from_fn(|i| (i as f64 - 256.0) / 128.0);
                    let input = ramp;
                    drive.process(&mut ramp, true, controls, drums, 0, |x| x);
                    for (i, (&x, &y)) in input.iter().zip(&ramp).enumerate() {
                        assert_eq!(y, -ramp[ramp.len() - 1 - i]);
                        assert!(y.abs() <= 1.5 * x.abs());
                        assert!(y.abs() >= (if drums { 0.74 } else { 0.62 }) * x.abs());
                        if amount == 0 {
                            assert_eq!(x, y);
                        }
                        if i > 0 {
                            assert!(y > ramp[i - 1]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn amount_shape_on_off_and_routing_slew_then_return_to_exact_bypass() {
        let mut drive = Drive::default();
        let mut previous = 0.17_f64;
        for (routed, controls) in [
            (true, [1, 127, 0]),
            (true, [1, 127, 127]),
            (false, [1, 127, 127]),
            (true, [1, 127, 64]),
            (true, [0, 127, 64]),
            (true, [1, 127, 64]),
            (true, [1, 0, 64]),
        ] {
            let mut audio = [0.17_f64; 448];
            drive.process(&mut audio, routed, controls, false, 0, |x| x);
            for sample in audio {
                assert!((sample - previous).abs() < 0.002);
                previous = sample;
            }
            if routed && controls[0] != 0 && controls[1] > 0 {
                assert!((previous - 0.17).abs() > 0.01);
            } else {
                assert_eq!(previous, 0.17);
            }
        }
    }

    #[test]
    fn drive_keeps_native_meter_and_independent_stereo_sampler_ramps() {
        let tables = Tables::new();
        let ctx = BlockContext {
            tables: &tables,
            meter_index: 0,
            tempo: 137_000,
            tick: 0,
            stack_word: None,
        };
        let mut studio = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
        studio.settings.drive_model = 0;
        let mut effect = Distortion::new();
        effect.live = [1, 127, 64, 0];
        let mut mono = [0.25; 64];
        assert!(studio.drive_channel(0, true, &mut effect, &mut mono, &ctx));
        assert_eq!(effect.peak, 0.25);
        assert_ne!(mono, [0.25; 64]);
        let mut bypass = [0.75; 64];
        assert!(studio.drive_channel(1, false, &mut effect, &mut bypass, &ctx));
        assert_eq!(bypass, [0.75; 64]);
        assert_eq!(effect.peak, 0.25);
        studio.settings.sampler_bus.dist = true;
        studio.sampler_bus.dry = [[0.25; 64], [0.0; 64]];
        studio.route_sampler(Some((&effect, &ctx)), &mut [0.0; 64]);
        assert_eq!(studio.sampler_bus.dry[0].map(|x| x as f32), mono);
        assert_eq!(studio.sampler_bus.dry[1], [0.0; 64]);
        studio.sampler_bus.dry = [[0.25; 64]; 2];
        studio.route_sampler(Some((&effect, &ctx)), &mut [0.0; 64]);
        assert_eq!(studio.sampler_bus.dry[0], studio.sampler_bus.dry[1]);

        // Switching to Vintage and disabling DIST must not leave the old
        // drive in the first block when returning to Modern.
        studio.route_sampler_for_model(Some((&effect, &ctx)), &mut [0.0; 64], true);
        effect.live[0] = 0;
        let mut mono = [0.25; 64];
        studio.drive_channel(0, true, &mut effect, &mut mono, &ctx);
        assert_eq!(mono, [0.25; 64]);
        studio.sampler_bus.dry = [[0.25; 64]; 2];
        studio.route_sampler(Some((&effect, &ctx)), &mut [0.0; 64]);
        assert_eq!(studio.sampler_bus.dry, [[0.25; 64]; 2]);
    }
}

#[cfg(test)]
mod pedal_tests {
    use super::*;
    use std::f64::consts::TAU;

    // Integer cycles in the measurement window, after the 20 ms RMS
    // estimate and filters have reached equilibrium.
    fn analyse(model: u8, shape: u8, peak: f64, hz: f64) -> (f64, [f64; 3]) {
        const N: usize = 4410;
        let mut d = Drive::default();
        let phase = TAU * hz / 44_100.;
        let mut samples = vec![0.0; N * 3];
        for (i, s) in samples.iter_mut().enumerate() {
            *s = peak * (phase * i as f64).sin();
        }
        for block in samples.chunks_mut(64) {
            d.process(block, true, [1, 127, shape], false, model, |x| x);
        }
        let out = &samples[N * 2..];
        let dc = out.iter().sum::<f64>() / N as f64;
        assert!(
            dc.abs() < peak * 0.0001,
            "model {model} at {hz} Hz, DC {dc}"
        );
        let power = 2.0 * out.iter().map(|s| s * s).sum::<f64>() / (N as f64 * peak * peak);
        let partials = [1, 3, 5].map(|h| {
            let (mut s, mut c) = (0.0, 0.0);
            for (i, &sample) in out.iter().enumerate() {
                let angle = phase * (i * h) as f64;
                s += sample * angle.sin();
                c += sample * angle.cos();
            }
            2.0 * s.hypot(c) / (N as f64 * peak)
        });
        (power.sqrt(), partials)
    }

    #[test]
    fn pedal_spectra_and_tone_directions_are_distinct() {
        let (_, plus) = analyse(1, 64, 0.2, 150.);
        let (_, rat) = analyse(2, 64, 0.2, 150.);
        assert!(plus[1] > 0.05 && rat[1] > 1.5 * plus[1]);
        assert!(rat[2] > 2.0 * plus[2]);
        let brightness = |model, shape| analyse(model, shape, 0.2, 4000.).0;
        assert!(brightness(1, 127) > 1.3 * brightness(1, 0));
        assert!(brightness(2, 0) > 1.8 * brightness(2, 127));
    }

    #[test]
    fn no_large_level_jump_for_quiet_or_resonant_inputs_at_full_drive() {
        for model in [1, 2] {
            for hz in [70., 290., 1800., 5000.] {
                for peak in [0.01, 0.1, 0.5, 1.0] {
                    let (gain, _) = analyse(model, 0, peak, hz);
                    assert!(gain < 1.55, "model {model} at {hz} Hz: {gain}");
                }
            }
        }
    }

    #[test]
    fn oversampled_diodes_bound_audible_folds_of_a_ten_khz_input() {
        for model in [1, 2] {
            let (_, [_fundamental, third, fifth]) = analyse(model, 64, 0.2, 10000.);
            // 30 and 50 kHz would fold back to 14.1 and 5.9 kHz. Each
            // alias here stays at least 34 dB below the *input* sine.
            assert!(third < 0.020 && fifth < 0.020);
        }
    }

    #[test]
    fn live_model_changes_then_bypass_slew_even_if_interrupted() {
        let mut d = Drive::default();
        let mut last = 0.25;
        for (model, amount, frames) in [
            (0, 127, 640),
            (1, 127, 64),
            (2, 127, 160),
            (1, 127, 512),
            (2, 127, 512),
            (0, 127, 512),
            (2, 127, 512),
            (2, 0, 512),
        ] {
            let mut out = vec![0.25; frames];
            d.process(&mut out, true, [1, amount, 64], false, model, |x| x);
            for x in out {
                assert!((x - last).abs() < 0.005, "{model} {last} {x}");
                last = x;
            }
            assert!(d.weights.iter().sum::<f64>() <= 1.00001);
        }
        assert_eq!(last, 0.25);
        let mut out = [0.0; 64];
        d.process(&mut out, true, [1, 127, 64], false, 2, |x| x);
        assert_eq!(out, [0.0; 64]);
        out[..3].copy_from_slice(&[f64::NAN, f64::INFINITY, 0.3]);
        d.process(&mut out, true, [1, 127, 64], false, 2, |x| x);
        assert!(out.iter().all(|s| s.is_finite()) && out[2] > 0.0);
    }

    #[test]
    fn sampler_pedals_are_isolated_and_the_drum_mix_keeps_the_attack() {
        let mut studio = crate::studio::Studio::new(Box::new(
            crate::studio::convolution::Convolver::new(&[[0.0; 2]]).unwrap(),
        ));
        studio.settings.sampler_bus.dist = true;
        for model in [1, 2] {
            studio.settings.drive_model = model;
            for _ in 0..10 {
                studio.sampler_bus.dry = [[0.4; 64], [0.; 64]];
                studio.drive_sampler(&[1, 127, 64]);
                assert_eq!(studio.sampler_bus.dry[1], [0.0; 64]);
            }
            assert_ne!(studio.sampler_bus.dry[0], [0.4; 64]);
            let mut d = Drive::default();
            d.process(&mut [0.; 512], true, [1, 127, 64], true, model, |x| x);
            let mut hit = [1.0];
            d.process(&mut hit, true, [1, 127, 64], true, model, |x| x);
            assert!(hit[0] >= 0.65 && hit[0] <= 1.0);
        }
    }
}
