//! Modern Studio insert. Each strip owns its control ramps. The original
//! insert, including the reference waveshaper tables, stays in crate::dist.

use crate::frame::{Block, BlockContext, InsertEffect};

#[derive(Default)]
pub(super) struct Drive {
    amount: f64,
    shape: f64,
}

impl Drive {
    fn process<T: Copy + Into<f64>>(
        &mut self,
        audio: &mut [T],
        routed: bool,
        [on, amount, shape]: [u8; 3],
        drums: bool,
        cast: impl Fn(f64) -> T,
    ) {
        let amount = if routed && on != 0 {
            f64::from(amount.min(127)) / 127.0
        } else {
            0.0
        };
        let shape = f64::from(shape.min(127)) / 127.0;
        if amount == 0.0 && self.amount == 0.0 {
            self.shape = shape;
            return; // exact bypass, including f64 sampler audio
        }

        // A full travel takes 8.7 ms at 44.1 kHz. A bounded slew reaches
        // exact bypass even if the global switch or the route is recalled.
        const STEP: f64 = 1.0 / 384.0;
        for sample in audio {
            self.amount += (amount - self.amount).clamp(-STEP, STEP);
            self.shape += (shape - self.shape).clamp(-STEP, STEP);
            let x = (*sample).into();
            let a = self.amount;
            let s = self.shape;
            // Keep the dry attack in parallel. SHAPE continuously hardens
            // the shoulder (quadratic to quartic) without waveshaper row
            // changes. Even at full drive the gain stays in [0.62, 1.5].
            let knee = if drums { 4.0 } else { 9.0 };
            let u = x * (1.0 + knee * a * a);
            let q = u * u;
            let wet = 1.0 / (1.0 + q * (1.0 - s + s * q));
            let dry = if drums { 0.74 } else { 0.62 };
            let gain = dry + (1.5 - dry) * wet;
            *sample = cast(x * (1.0 + a * (gain - 1.0)));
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
        self.drives[channel].process(bus, routed, controls, channel >= 2, |x| x as f32);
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
                    drive.process(&mut [0.0; 400], true, controls, drums, |x| x);
                    let mut ramp: [f64; 513] = std::array::from_fn(|i| (i as f64 - 256.0) / 128.0);
                    let input = ramp;
                    drive.process(&mut ramp, true, controls, drums, |x| x);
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
            drive.process(&mut audio, routed, controls, false, |x| x);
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
