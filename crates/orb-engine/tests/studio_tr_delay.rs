//! Render two distinct one-shots through the real mixer and the shared native delay.
use orb_engine::frame::{Devices, Engine};
use orb_engine::samples::Sample;
use orb_engine::song::Device;
use orb_engine::studio::{Studio, convolution::Convolver};
use orb_engine::tables::Tables;
use orb_engine::{delay, tr808, tr909};
use std::sync::Arc;

#[test]
fn tr_delay_echoes_only_the_selected_lane_and_tracks_the_native_controls() {
    let tables = Arc::new(Tables::new());
    let samples = rbm::standard::builtin_samples();
    for (row, hat) in [(2, tr808::CH), (3, tr909::CH)] {
        let render = |send, machine, triplet: bool, on, level, muted: bool| {
            let mut e = Engine::new(tables.clone(), Devices::implemented(Some(samples.clone())));
            let mut s = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
            s.settings.enabled = false;
            let lanes = &mut Arc::make_mut(&mut s.settings.kits[row - 2]).lanes;
            let pcm = Arc::new(Sample::from_audio(&[24000, 0, 0, 0]));
            lanes[1].import("kick".into(), pcm.clone());
            lanes[hat].import("hat".into(), pcm);
            lanes[hat].delay_send = send;
            e.frame.studio = Some(Box::new(s));
            e.set_tempo(137000);
            for c in 0..4 {
                e.mixer_channel(c, 0, u8::from(usize::from(c) == row && !muted));
            }
            e.mixer_channel(row as u8, 1, level);
            e.mixer_channel(row as u8, 3, machine);
            e.device_param(Device::Delay, 0, on);
            e.device_param(Device::Delay, 1, 1);
            e.device_param(Device::Delay, 2, u8::from(!triplet));
            e.device_param(Device::Delay, 3, 64);
            let steps = e.frame.devices.channels[row].patterns_mut().unwrap();
            steps[1] = 16;
            // Keep the kick and its would-be echo well ahead of the hat.
            steps[2 + 12 + 1] = 1;
            steps[2 + 12 * 3 + hat] = 1;
            let mut pcm = vec![0; 2 * 30_000];
            e.play();
            for block in pcm.chunks_mut(1024) {
                e.render(block, block.len() / 2);
            }
            pcm.chunks_exact(2).map(|p| p[0]).collect::<Vec<_>>()
        };
        let peaks = |pcm: &[i16]| {
            pcm.iter()
                .enumerate()
                .filter_map(|(i, v)| (v.unsigned_abs() > 8).then_some(i))
                .collect::<Vec<_>>()
        };
        for triplet in [false, true] {
            let dt = delay::length(137000, 1, u8::from(!triplet)) as usize;
            let dry = render(0, 0, triplet, 1, 108, false);
            let wet = render(127, 0, triplet, 1, 108, false);
            let hits = peaks(&dry);
            assert_eq!(hits.len(), 2);
            let first = hits[1] + dt;
            assert!(dry[..first] == wet[..first]);
            let taps = peaks(&wet);
            assert_eq!(taps[..4], [hits[0], hits[1], first, first + dt]);
            let ratio = f32::from(wet[first + dt]) / f32::from(wet[first]);
            assert!((ratio - 64.0 / 127.0).abs() < 0.02);
        }
        let machine = render(0, 127, false, 1, 108, false);
        assert!(render(127, 127, false, 1, 108, false) == machine);
        assert!(render(127, 0, false, 0, 108, false) == render(0, 0, false, 0, 108, false));
        assert!(peaks(&render(127, 0, false, 1, 108, true)).is_empty());
        assert!(peaks(&render(127, 0, false, 1, 0, false)).is_empty());
        let full = render(127, 0, false, 1, 108, false);
        let half = render(111, 0, false, 1, 108, false);
        let lower = render(127, 0, false, 1, 92, false);
        let repeat = peaks(&full)[2];
        for value in [half[repeat], lower[repeat]] {
            let fraction = f32::from(value) / f32::from(full[repeat]);
            assert!((0.45..0.55).contains(&fraction));
        }
    }
}
