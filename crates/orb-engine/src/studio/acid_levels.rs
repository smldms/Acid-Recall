//! Factory program metering. Run all six 137 BPM performances in release mode:
//! cargo test --release -p orb-engine --lib factory_levels -- --nocapture
use super::{ALLOY_START, PRESETS, VOICE_START};
use crate::studio::acid_synth::{Bank, Instrument, Patch, Slot, Step};

/// The shelf and high pass of the K-weighting filter at the engine rate of 44.1 kHz.
#[derive(Default)]
struct Weight {
    z: [f64; 4],
}

impl Weight {
    fn power(&mut self, input: f64) -> f64 {
        let s = &mut self.z;
        let y = 1.53084123005 * input + s[0];
        s[0] = -2.65097999515 * input + 1.66365511326 * y + s[1];
        s[1] = 1.16907907992 * input - 0.71259542807 * y;
        let z = y + s[2];
        s[2] = -2.0 * y + 1.98916967363 * z + s[3];
        s[3] = y - 0.98919903579 * z;
        z * z
    }
}

fn performance(slot: &mut Slot, phrase: usize) {
    slot.steps.fill(Step::default());
    slot.set_step_rate(48);
    let note = |notes, gate_steps| Step { notes, gate_steps };
    match phrase {
        0 => slot.steps[0] = note([50, 57, 60, 65], 15),
        1 => {
            slot.steps[0] = note([42, 49, 52, 57], 8);
            slot.steps[8] = note([55, 58, 62, 69], 8);
        }
        2 => slot.steps[0] = note([50, 0, 0, 0], 15),
        3 => {
            for (i, n) in [38, 38, 53, 50, 45, 38, 38, 62].into_iter().enumerate() {
                slot.steps[i * 2] = note([n, 0, 0, 0], 1);
            }
        }
        4 => {
            let chords = [
                [50, 53, 57, 60],
                [55, 58, 62, 67],
                [46, 53, 57, 62],
                [50, 57, 60, 65],
            ];
            for (i, chord) in chords.into_iter().enumerate() {
                slot.steps[i * 4] = note(chord, 3);
            }
        }
        5 => {
            slot.steps[0] = note([53, 60, 64, 69], 15);
            slot.macros = [0.89, 0.81, 0.78, 0.65];
        }
        _ => unreachable!(),
    }
}

/// Integrated and loudest 400 ms stereo levels in LUFS, plus sample peak in dBFS.
fn measure(bank: &Bank, slot: &Slot) -> (f64, f64, f32) {
    const ADVANCE: f64 = 137.0 * 192.0 / (60.0 * 44100.0);
    let mut synth = Instrument::default();
    let (mut left, mut right) = (Weight::default(), Weight::default());
    let mut power = [0.0; 35];
    let mut peak = 0.0_f32;
    let width = slot.macro_value(2);
    for block in 0..2414 {
        let mut bus = [0.0; 64];
        let frame = block * 64;
        synth.render(bank, slot, &mut bus, frame as f64 * ADVANCE, ADVANCE, true);
        for (i, mid) in bus.into_iter().enumerate() {
            let side = synth.spread(mid, width) as f32;
            assert!(mid.is_finite() && side.is_finite());
            peak = peak.max(mid.abs() + side.abs());
            if let Some(window) = power.get_mut((frame + i) / 4410) {
                *window += left.power(f64::from(mid + side)) + right.power(f64::from(mid - side));
            }
        }
    }

    let lufs = |x: f64| -0.691 + 10.0 * x.log10();
    let windows = power.windows(4).map(|w| w.iter().sum::<f64>() / 17640.0);
    let audible = windows.filter(|&p| lufs(p) > -70.0);
    let mean = |p: &[f64]| p.iter().sum::<f64>() / p.len() as f64;
    let mut blocks: Vec<_> = audible.collect();
    let threshold = mean(&blocks) * 0.1;
    blocks.retain(|&p| p > threshold);
    let loudest = blocks.iter().copied().fold(0.0, f64::max);
    (lufs(mean(&blocks)), lufs(loudest), 20.0 * peak.log10())
}

#[test]
fn factory_levels_at_137_bpm() {
    let bank = Bank::new();
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for (index, (name, patch)) in PRESETS.iter().enumerate() {
        // The debug smoke test includes the loudest former programs and all pad comparisons.
        if cfg!(debug_assertions) && index < ALLOY_START && !matches!(index, 0 | 16 | 54) {
            continue;
        }
        let mut slot = Slot::default();
        slot.enabled = true;
        slot.select_factory_preset(index);
        let count = if cfg!(debug_assertions) { 1 } else { 6 };
        for phrase in 0..count {
            performance(&mut slot, phrase);
            let (level, momentary, peak) = measure(&bank, &slot);
            println!(
                "{name},{phrase},{:.1},{level:.2},{momentary:.2},{peak:.2}",
                patch.trim_db
            );
            assert!(
                level.is_finite() && momentary < -18.0,
                "{name} {phrase}: {momentary}"
            );
            assert!(peak < -6.0, "{name} {phrase}: {peak}");
            if phrase == 0 && index >= ALLOY_START {
                assert!((-24.5..-21.0).contains(&level), "{name}: {level}");
                if index < VOICE_START {
                    min = min.min(level);
                    max = max.max(level);
                }
            }
        }
    }
    assert!(max - min < 1.8, "Alloy Dm7 span {}", max - min);
}

#[test]
fn trim_is_slewed_independently_of_the_layered_tb_and_does_not_change_drive() {
    let bank = Bank::new();
    let mut slot = Slot::default();
    slot.enabled = true;
    slot.tb_enabled = Some(true);
    slot.patch = Patch {
        attack: 0.0,
        drive: 0.87,
        chorus: 0.74,
        ..Patch::INIT
    };
    let (mut plain, mut adjusted) = (Instrument::default(), Instrument::default());
    for block in 0..100 {
        let (mut a, mut b) = ([0.125; 64], [0.125; 64]);
        let tick = f64::from(block) * 0.64;
        slot.patch.trim_db = 0.0;
        plain.render(&bank, &slot, &mut a, tick, 0.01, true);
        if block >= 80 {
            slot.patch.trim_db = -6.0;
        }
        adjusted.render(&bank, &slot, &mut b, tick, 0.01, true);
        for (i, (x, y)) in a.into_iter().zip(b).enumerate() {
            let progress = match block {
                0..80 => 0.0,
                80 => (i + 1) as f32 / 64.0,
                _ => 1.0,
            };
            let gain = 1.0 + progress * (10.0_f32.powf(-0.3) - 1.0);
            assert!((y - 0.125 - (x - 0.125) * gain).abs() < 2e-6);
        }
    }
}

#[test]
fn unity_for_legacy_patches_and_bounded_trims() {
    let mut slot = Slot::default();
    slot.patch = serde_json::from_str(r#"{"drive":0.74}"#).unwrap();
    assert_eq!(slot.patch.trim_db, 0.0);
    for (value, safe) in [(f32::NAN, 0.0), (12.0, 6.0), (-90.0, -24.0), (-4.5, -4.5)] {
        slot.patch.trim_db = value;
        slot.sanitize_sound();
        assert_eq!(slot.patch.trim_db, safe);
    }
}

#[test]
fn projects_without_synth_slots_or_a_patch_do_not_inherit_the_factory_trim() {
    use crate::studio::Settings;
    let defaults = Settings::default();
    assert_eq!(defaults.synth_slots[0].patch, PRESETS[0].1);
    let mut json = serde_json::to_value(defaults).unwrap();
    json.as_object_mut().unwrap().remove("synth_slots");
    let old: Settings = serde_json::from_value(json).unwrap();
    let empty: Slot = serde_json::from_str("{}").unwrap();
    for slot in &old.synth_slots {
        assert!(!slot.enabled);
        assert_eq!(slot.patch.trim_db, 0.0);
        assert_eq!(slot.patch, empty.patch);
        assert_eq!(
            slot.patch,
            Patch {
                trim_db: 0.0,
                ..PRESETS[0].1
            }
        );
    }
}
