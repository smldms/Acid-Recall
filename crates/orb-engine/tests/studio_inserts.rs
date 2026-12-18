//! Exercise the actual drum buses, including gate, mixer, strip trim and master.
use orb_engine::frame::{Devices, Engine};
use orb_engine::song::Device;
use orb_engine::studio::{Studio, convolution::Convolver};
use orb_engine::tables::Tables;
use std::sync::Arc;

#[test]
fn studio_tr_inserts_change_timbre_not_just_level_and_bypass_exactly() {
    let tables = Arc::new(Tables::new());
    let samples = rbm::standard::builtin_samples();
    for row in [2, 3] {
        let render = |model: u8, power: bool, dist: bool, pcf: bool| {
            let mut e = Engine::new(tables.clone(), Devices::implemented(Some(samples.clone())));
            let mut studio = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
            studio.settings.iron = [true; 2];
            studio.settings.drive_model = model;
            studio.settings.enabled = false;
            e.frame.studio = Some(Box::new(studio));
            e.set_tempo(137000);
            for c in 0..4 {
                e.mixer_channel(c, 0, u8::from(usize::from(c) == row));
            }
            e.mixer_channel(row as u8, 4, u8::from(dist));
            e.mixer_global(2, if pcf { row as u8 + 1 } else { 0 });
            e.device_param(Device::Pcf, 0, u8::from(power));
            e.device_param(Device::Distortion, 0, u8::from(power));
            e.device_param(Device::Distortion, 1, 127);
            e.device_param(Device::Distortion, 2, 64);
            let steps = e.frame.devices.channels[row].patterns_mut().unwrap();
            steps[1] = 16;
            for (step, col) in [(0, 1), (2, 3), (3, 5), (4, 1), (5, 4), (6, 8)] {
                steps[2 + step * 12 + col] = if row == 2 { 1 } else { 2 };
            }
            let mut pcm = vec![0; 80_000];
            e.play();
            for block in pcm.chunks_mut(1024) {
                e.render(block, block.len() / 2);
            }
            pcm
        };
        let dry = render(0, false, false, false);
        assert!(dry.iter().any(|v| v.unsigned_abs() > 200));
        assert!(render(1, false, true, true) == dry);
        assert!(render(2, true, false, false) == dry);
        let power = |data: &[i16]| data.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
        let reference = power(&dry);
        for (name, wet) in [
            ("PLUS", render(1, true, true, false)),
            ("RAT", render(2, true, true, false)),
            ("PCF", render(0, true, false, true)),
        ] {
            // Remove the least-squares gain. A louder clean loop must fail.
            let dot: f64 = dry
                .iter()
                .zip(&wet)
                .map(|(&x, &y)| f64::from(x) * f64::from(y))
                .sum();
            let energy = power(&wet);
            let residual = 1.0 - dot * dot / (reference * energy);
            assert!(residual > 0.06, "row {row} {name} residual {residual}");
            let gain = (energy / reference).sqrt();
            assert!(gain > 0.35 && gain < 1.60, "row {row} {name} gain {gain}");
            assert!(wet.iter().all(|v| v.unsigned_abs() < 32767));
        }
    }
}
