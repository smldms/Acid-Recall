//! Exercise the TR lanes through the real mixer and the shared native delay.
use orb_engine::frame::{Devices, Engine};
use orb_engine::samples::Sample;
use orb_engine::song::Device;
use orb_engine::studio::{Studio, convolution::Convolver, kit};
use orb_engine::tables::Tables;
use orb_engine::{delay, tr808, tr909};
use std::sync::Arc;

/// Play the eleven instruments one at a time, silence the next bar, and check
/// each instrument's repeat in isolation. Swapping the send mask must swap
/// the echoes without changing a single sample of the original bar.
#[test]
fn all_tr_columns_have_independent_audible_echoes_across_sound_sources() {
    let tables = Arc::new(Tables::new());
    let samples = rbm::standard::builtin_samples();
    let shot = Arc::new(Sample::from_audio(&[18_000, -3000, 8000, 0]));
    let tempo = 137_000;
    let bar = delay::length(tempo, 16, 1) as usize;
    for row in [2, 3] {
        for (source, iron) in [
            (kit::INHERIT, false),
            (kit::INHERIT, true),
            (kit::CLASSIC, true),
            (kit::IRON, false),
            (kit::FIRST_IRON, false),
            (kit::USER, false),
        ] {
            let render = |parity| {
                let mut e =
                    Engine::new(tables.clone(), Devices::implemented(Some(samples.clone())));
                let mut s = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
                s.settings.enabled = false;
                s.settings.iron[row - 2] = iron;
                let kit = Arc::make_mut(&mut s.settings.kits[row - 2]);
                kit.impact = 88;
                for (col, lane) in kit.lanes.iter_mut().enumerate().skip(1) {
                    if source == kit::USER {
                        lane.import("shot".into(), shot.clone());
                    } else if source == kit::FIRST_IRON {
                        // Deliberately route sounds from each TR onto the other.
                        let count = kit::LAST_IRON - kit::FIRST_IRON + 1;
                        lane.source = kit::FIRST_IRON + (col as u8 - 1) % count;
                    } else {
                        lane.source = source;
                    }
                    lane.decay = 0; // keep adjacent hits from overlapping
                    lane.delay_ms = col as u8;
                    lane.delay_send = if col % 2 == parity { 127 } else { 0 };
                }
                e.frame.studio = Some(Box::new(s));
                e.set_tempo(tempo);
                for c in 0..4 {
                    e.mixer_channel(c, 0, u8::from(usize::from(c) == row));
                }
                if row == 2 && source == kit::CLASSIC {
                    // Also cover the second 808 tom, rim and clap variants.
                    for ctrl in [11, 14, 17, tr808::RS_SELECT, tr808::CP_SELECT] {
                        e.device_param(Device::Tr808, ctrl as u8, 1);
                    }
                }
                e.mixer_channel(row as u8, 3, 0);
                e.device_param(Device::Delay, delay::STEPS as u8, 16);
                e.device_param(Device::Delay, delay::FEEDBACK as u8, 0);
                let pat = e.frame.devices.channels[row].patterns_mut().unwrap();
                for col in 1..12 {
                    pat[2 + 12 * col + col] = 1;
                }
                e.play();
                let mut pcm = vec![0; 4 * bar];
                for measure in pcm.chunks_exact_mut(2 * bar) {
                    for block in measure.chunks_mut(1024) {
                        e.render(block, block.len() / 2);
                    }
                    let pat = e.frame.devices.channels[row].patterns_mut().unwrap();
                    pat[2..tr808::PATTERN_LEN].fill(0);
                }
                pcm
            };
            let even = render(0);
            let odd = render(1);
            assert!(even[..2 * bar] == odd[..2 * bar]);
            for col in 1..12 {
                let start = 2 * (bar + bar * col / 16);
                let end = start + bar / 16;
                for (parity, pcm) in [&even, &odd].into_iter().enumerate() {
                    let peak = pcm[start..end]
                        .iter()
                        .map(|x| x.unsigned_abs())
                        .max()
                        .unwrap();
                    assert_eq!(
                        peak > 8,
                        col % 2 == parity,
                        "row {row}, column {col}, source {source}, IRON {iron}, parity {parity}, \
                         peak {peak}"
                    );
                }
            }
        }
    }
}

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
