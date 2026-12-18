use super::*;
use crate::frame::BLOCK;
use crate::samples::{COUNT, FIRST_ID, Retired};
use crate::song::Device;

#[test]
fn studio_extended_808_steps_wrap_restart_and_keep_native_first_page() {
    for length in [32, 64] {
        let mut d = device(DEFAULT_PARAMS, &[row(&[BD])]);
        let mut bank = crate::studio::drums::Bank::default();
        bank.patterns[0].length = length;
        bank.patterns[0].steps[0][BD] = 1;
        bank.patterns[0].steps[usize::from(length) - 17][BD] = 1;
        d.set_drum_bank(Some(Arc::new(bank)));
        for (step, hits) in [(0, 1), (16, 2), (i32::from(length) - 1, 3)] {
            d.step(step * 48, step * 48, 140_000);
            assert_eq!(d.drum_trigger_count(BD), hits);
            d.step(step * 48, step * 48, 140_000);
            assert_eq!(d.drum_trigger_count(BD), hits, "same step retriggered");
            assert_eq!(d.live[LAST_STEP], step as u8);
        }
        d.step(i32::from(length) * 48, i32::from(length) * 48, 140_000);
        assert_eq!(d.drum_trigger_count(BD), 4);
        assert_eq!(d.live[LAST_STEP], 0);
        d.stop();
        d.relocate(0, 0);
        d.start(0);
        d.step(0, 0, 140_000);
        assert_eq!(d.drum_trigger_count(BD), 5);
    }
}

#[test]
fn studio_808_pattern_change_starts_new_extended_pattern_at_bar_boundary() {
    let mut d = device(DEFAULT_PARAMS, &[]);
    d.patterns[PATTERN_LEN + 2 + BD] = 1;
    let mut bank = crate::studio::drums::Bank::default();
    bank.patterns[0].length = 64;
    bank.patterns[1].length = 32;
    d.set_drum_bank(Some(Arc::new(bank)));
    d.step(0, 0, 140_000);
    d.live[PATTERN] = 1;
    d.step(720, 720, 140_000);
    assert_eq!(d.cur_pattern, 0);
    d.step(768, 768, 140_000);
    assert_eq!(d.cur_pattern, 1);
    assert_eq!(d.live[LAST_STEP], 0);
    assert_eq!(d.drum_trigger_count(BD), 1);
}

#[test]
fn studio_808_pattern_change_handles_skipped_exact_bar_tick() {
    for (old_length, new_length) in [(64, 32), (0, 64)] {
        for song_mode in [false, true] {
            let mut d = device(DEFAULT_PARAMS, &[]);
            d.song_mode = song_mode;
            d.patterns[PATTERN_LEN + 2 + BD] = 1;
            let mut bank = crate::studio::drums::Bank::default();
            bank.patterns[0].length = old_length;
            bank.patterns[1].length = new_length;
            d.set_drum_bank(Some(Arc::new(bank)));
            d.step(0, 0, 140_000);
            d.step(765, 765, 140_000);
            assert_eq!(d.cur_pattern, 0);
            d.live[PATTERN] = 1;
            d.step(772, 772, 140_000);
            assert_eq!(d.cur_pattern, 1);
            assert_eq!(d.live[LAST_STEP], 0);
            assert_eq!(d.extended_origin, 768);
            assert_eq!(d.drum_trigger_count(BD), 1);
            d.step(775, 775, 140_000);
            assert_eq!(d.drum_trigger_count(BD), 1, "first step retriggered");
        }
    }
}

#[test]
fn studio_808_seek_keeps_absolute_page_and_legacy_bank_is_inert() {
    let mut d = device(DEFAULT_PARAMS, &[row(&[BD])]);
    let mut legacy = device(DEFAULT_PARAMS, &[row(&[BD])]);
    d.set_drum_bank(Some(Arc::default()));
    for tick in (0..4000).step_by(8) {
        d.step(tick, tick, 140_000);
        legacy.step(tick, tick, 140_000);
        assert_eq!(d.live, legacy.live);
        assert_eq!(d.triggers, legacy.triggers);
    }
    let mut bank = crate::studio::drums::Bank::default();
    bank.patterns[0].length = 64;
    bank.patterns[0].steps[16][BD] = 1;
    d.set_drum_bank(Some(Arc::new(bank)));
    d.relocate(1536, 1536);
    d.start(1536);
    let before = d.drum_trigger_count(BD);
    d.step(1536, 1536, 140_000);
    assert_eq!(d.live[LAST_STEP], 32);
    assert_eq!(d.drum_trigger_count(BD), before + 1);
}

/// A sample set whose resource `id` holds `id - 900` frames of the value `id - 999` (the
/// built-in kit's slot number), so every voice's sample can be told apart.
fn set() -> Arc<SampleSet> {
    Arc::new(SampleSet::from_samples(
        (0..COUNT)
            .map(|i| {
                let id = FIRST_ID as usize + i;
                Sample::from_audio(&vec![(id - 999) as i16; id - 900])
            })
            .collect(),
    ))
}

/// The slot a voice's sample came from.
fn slot_of(s: &Option<Arc<Sample>>) -> i16 {
    s.as_ref().unwrap().audio()[0]
}

/// A msg 56 payload with pattern 0 = `steps` (length 16, no shuffle), the rest empty.
fn payload(params: Params, steps: &[[u8; 12]]) -> Vec<u8> {
    let mut b = params.to_vec();
    for p in 0..PATTERNS {
        b.extend([0, 16]);
        for s in 0..16 {
            let st = if p == 0 { steps.get(s).copied() } else { None };
            b.extend(st.unwrap_or([0; 12]));
        }
    }
    b
}

fn device(params: Params, steps: &[[u8; 12]]) -> Tr808 {
    let mut d = Tr808::new(set(), ProcessState::new());
    d.data(&payload(params, steps), false);
    d.relocate(0, 0);
    d.start(0);
    d
}

fn row(cols: &[usize]) -> [u8; 12] {
    let mut r = [0; 12];
    for &c in cols {
        r[c] = 1;
    }
    r
}

const K64: f64 = K as f64;

#[test]
fn ctor_state() {
    let d = Tr808::new(set(), ProcessState::new());
    assert_eq!((d.live, d.params), (DEFAULT_PARAMS, DEFAULT_PARAMS));
    assert_eq!(
        (d.cur_pattern, d.enabled, d.wrapped, d.last_pos),
        (0, 1, false, 0)
    );
    let p = d.pattern(31);
    assert_eq!((p[0], p[1], p[2], p[193]), (0, 16, 0, 0));
    assert!(!d.simple[0].v.active && !d.dual.v.active);
    // T808[64] = 256 (unit speed)
    assert_eq!(d.tom_step[64], 256);
}

#[test]
fn accent_and_the_simple_instruments() {
    let mut p = DEFAULT_PARAMS;
    p[ACCENT] = 127;
    p[RS_LEVEL] = 100;
    p[CB_LEVEL] = 50;
    let mut d = device(p, &[row(&[AC, RS, CP, CB]), row(&[RS])]);
    d.step(0, 0, 0);
    // f32(1 * 127 * 0.03125 + 1)
    assert_eq!(d.accent, 4.96875);
    let lev = |l: f64| ((((K64 * l) * l) * LEVEL_SCALE as f64) * 4.96875) as f32;
    // the trigger folds in 2^-15
    let g = |l: f64| (lev(l) as f64 / 32768.0) as f32;
    assert_eq!(
        (d.simple[0].v.g, d.simple[1].v.g, d.simple[2].v.g),
        (g(100.0), g(100.0), g(50.0))
    );
    // the selectors are 0: CL and MA
    assert_eq!(slot_of(&d.simple[0].v.sample), slot::CL as i16);
    assert_eq!(slot_of(&d.simple[1].v.sample), slot::MA as i16);
    assert_eq!(slot_of(&d.simple[2].v.sample), slot::CB as i16);
    assert_eq!((d.simple[0].v.m, d.simple[0].v.hold), (1.0, 0));
    // the same step again does not retrigger; the next one does, without the accent
    d.simple[0].v.g = 0.0;
    d.step(24, 24, 0);
    assert_eq!(d.simple[0].v.g, 0.0);
    d.live[RS_SELECT] = 1;
    d.step(48, 48, 0);
    assert_eq!(d.accent, 1.0);
    assert_eq!(slot_of(&d.simple[0].v.sample), slot::RS as i16);
}

#[test]
fn open_hihat_holds_and_the_closed_hihat_chokes_it() {
    let mut p = DEFAULT_PARAMS;
    p[OH_LEVEL] = 101;
    p[OH_DECAY] = 10;
    p[CH_LEVEL] = 100;
    let mut d = device(p, &[row(&[OH]), row(&[OH, CH])]);
    d.step(0, 0, 0);
    let oh = &d.simple[3].v;
    assert_eq!(
        (oh.hold, oh.m, slot_of(&oh.sample)),
        (40, OH_DECAY_M, slot::OH as i16)
    );
    // level 101 >> 1 = 50
    let g = (((K64 * 50.0) * 50.0) * LEVEL_SCALE as f64) as f32;
    assert_eq!(oh.g, (g as f64 / 32768.0) as f32);
    // OH then CH on one step: CH clears every SIMPLE voice's hold, OH's included
    d.step(48, 48, 0);
    assert_eq!((d.simple[3].v.hold, d.simple[3].v.active), (0, true));
    let ch = &d.simple[4].v;
    // (2 * 100) / 3 = 66
    let g = (((K64 * 66.0) * 66.0) * LEVEL_SCALE as f64) as f32;
    assert_eq!(
        (ch.g, ch.m, slot_of(&ch.sample)),
        ((g as f64 / 32768.0) as f32, 1.0, 12)
    );
}

#[test]
fn bass_drum_alternates_voices_through_the_global_flag() {
    let mut p = DEFAULT_PARAMS;
    p[BD_LEVEL] = 100;
    p[BD_TONE] = 64;
    p[BD_DECAY] = 64;
    let mut d = device(p, &[row(&[BD]), row(&[BD]), row(&[BD])]);
    let pr = d.process.clone();
    d.step(0, 0, 0);
    let c = TR808_TONE[4];
    let x = ((K64 * 100.0) * 100.0) * LEVEL_SCALE as f64;
    let g = ((1.0 - c as f64) * x) as f32;
    let a = &d.filter[0];
    assert_eq!((a.v.active, a.c, a.v.m), (true, c, TR808_DECAY[8]));
    assert_eq!(a.v.g, (g as f64 / 32768.0) as f32);
    assert_eq!((d.filter[1].v.m, pr.bd_808()), (BD_FADE, 1));
    d.step(48, 48, 0);
    assert_eq!(
        (d.filter[1].v.active, d.filter[0].v.m, pr.bd_808()),
        (true, BD_FADE, 0)
    );
    // a preset flag picks voice B first
    let mut d = device(p, &[row(&[BD])]);
    d.process.set_bd_808(1);
    d.step(0, 0, 0);
    assert!(d.filter[1].v.active && !d.filter[0].v.active);
}

#[test]
fn snare_noise_follows_seq808_at_the_global_counter() {
    let mut p = DEFAULT_PARAMS;
    p[SD_LEVEL] = 127;
    p[SD_TONE] = 127;
    p[SD_SNAPPY] = 64;
    let steps: Vec<[u8; 12]> = (0..16).map(|_| row(&[SD])).collect();
    let mut d = device(p, &steps);
    let mut noise = Vec::new();
    for s in 0..5 {
        d.step(48 * s, 48 * s, 0);
        noise.push(slot_of(&d.dual.b));
    }
    // counter 1..5: SEQ808 = 1, 2, 3, 1, 0 -> noise slots 8, 9, 10, 8, 7
    assert_eq!(noise, [8, 9, 10, 8, 7]);
    assert_eq!(d.process.drum_counters().snare_808, 5);
    // tone 127: (127*5) >> 7 = 4 -> SD5 (slot 6)
    assert_eq!(slot_of(&d.dual.v.sample), 6);
    let g1 = (((K64 * 127.0) * 127.0) * SD_SCALE as f64) as f32;
    let sk = 64.0 * K64;
    assert_eq!(
        (d.dual.v.g, d.dual.g2),
        ((g1 as f64 / 32768.0) as f32, (sk * sk) as f32)
    );
}

#[test]
fn toms_pick_the_tom_or_the_conga_and_the_tune_step() {
    let mut p = DEFAULT_PARAMS;
    p[LT_LEVEL + 1] = 0;
    p[MT_LEVEL + 2] = 1;
    p[HT_LEVEL] = 80;
    p[HT_LEVEL + 1] = 127;
    let mut d = device(p, &[row(&[LT, MT, HT])]);
    d.step(0, 0, 0);
    let t = crate::tables::tr808_tom_step();
    let slots: Vec<i16> = d.pitched.iter().map(|v| slot_of(&v.v.sample)).collect();
    assert_eq!(slots, [slot::LC as i16, slot::MT as i16, slot::HC as i16]);
    assert_eq!(
        (d.pitched[0].step, d.pitched[2].step),
        (t[0] as u32, t[127] as u32)
    );
    let g = (((K64 * 80.0) * 80.0) * K64) as f32;
    assert_eq!(d.pitched[2].v.g, (g as f64 / 32768.0) as f32);
}

#[test]
fn disabled_or_pattern_change_at_the_bar_line() {
    let mut d = device(DEFAULT_PARAMS, &[row(&[CB])]);
    d.live[ENABLED] = 0;
    // the enable is latched only at the bar line
    d.step(0, 0, 0);
    assert!(!d.simple[2].v.active);
    d.live[ENABLED] = 1;
    d.live[PATTERN] = 1;
    // step 15, then the wrap to step 0 at the next bar line
    d.step(720, 720, 0);
    assert_eq!(d.cur_pattern, 0);
    d.step(768, 768, 0);
    assert!(!d.wrapped);
    assert_eq!((d.cur_pattern, d.pat_start, d.enabled), (1, 768, 1));
    // pattern 1 is empty
    assert!(!d.simple[2].v.active);
}

#[test]
fn audio_zeroes_the_bus_and_sums_in_order() {
    let mut p = DEFAULT_PARAMS;
    p[CB_LEVEL] = 127;
    let mut d = device(p, &[row(&[CB])]);
    let t = crate::tables::Tables::new();
    let ctx = BlockContext {
        tables: &t,
        meter_index: 0,
        tempo: 120_000,
        tick: 0,
        stack_word: None,
    };
    let mut bus = [5.0; BLOCK];
    d.process(&mut bus, &ctx);
    assert_eq!(bus, [0.0; BLOCK]);
    d.step(0, 0, 0);
    d.process(&mut bus, &ctx);
    let g = d.simple[2].v.g;
    assert_eq!(bus[0], (g as f64 * slot::CB as f64) as f32);
    d.silence();
    d.process(&mut bus, &ctx);
    assert_eq!(bus, [0.0; BLOCK]);
}

#[test]
fn init_track_inserts_the_29_controllers() {
    let d = Tr808::new(set(), ProcessState::new());
    let mut d = d;
    let mut tr = crate::seq::Solo::new(Device::Tr808);
    d.init_track(&mut tr.track_mut());
    assert_eq!(tr.events().len(), 29);
    assert!(tr.events().iter().all(|e| e.tick == 0));
    let mut vals = [0u8; 29];
    for e in tr.events() {
        vals[e.ctrl as usize] = e.value;
    }
    assert_eq!(vals[..], DEFAULT_PARAMS[..29]);
    // controllers 0 and 1 are quantised to a bar
    assert!(tr.insert(24, 1, 5));
    assert!(tr.events().iter().any(|e| e.tick == 768 && e.ctrl == 1));
}

#[test]
fn song_mode_and_data_copy_all_32_bytes() {
    let mut d = Tr808::new(set(), ProcessState::new());
    let mut p = DEFAULT_PARAMS;
    p[29] = 7;
    d.data(&payload(p, &[]), true);
    // song mode: the block stays in the pattern-mode copy
    assert_eq!((d.params[29], d.live[29]), (7, 0));
    d.set_song_mode(false);
    assert_eq!(d.live, p);
    d.live[CH_LEVEL] = 1;
    d.set_song_mode(true);
    assert_eq!(d.params[CH_LEVEL], 1);
    d.set_param(28, 9);
    d.set_param(29, 9);
    assert_eq!((d.live[28], d.live[29]), (9, 7));
}

/// The ctor's tick-0 events are the defaults of `sub_10018FB0` as read in the disassembly
/// (`docs/song_load.md` section 4.9, task-034), controllers 0..28.
#[test]
fn init_track_holds_the_ctor_defaults() {
    let mut d = Tr808::new(set(), ProcessState::new());
    let mut tr = crate::seq::Solo::new(Device::Tr808);
    d.init_track(&mut tr.track_mut());
    let mut vals = [0xFFu8; 29];
    for e in tr.events() {
        vals[e.ctrl as usize] = e.value;
    }
    assert_eq!(
        vals,
        [
            1, 0, 40, 100, 64, 64, 100, 64, 64, 100, 64, 0, 100, 64, 0, 100, 64, 0, 100, 0, 100, 0,
            100, 100, 0, 100, 100, 100, 100,
        ]
    );
}

/// A set whose resource `id` holds 300 frames of `999 - id` (minus the 808 slot number).
fn negative_set() -> Arc<SampleSet> {
    Arc::new(SampleSet::from_samples(
        (0..COUNT)
            .map(|i| Sample::from_audio(&vec![-(i as i16) - 1; 300]))
            .collect(),
    ))
}

/// Song msg 19 on the 808 (`sub_10028290`): slot 6, then the table; the voices' samples and
/// the old table go to `Retired`; the next trigger takes its sample from the new table.
#[test]
fn set_samples_silences_then_replaces_the_table() {
    let mut p = DEFAULT_PARAMS;
    p[RS_LEVEL] = 100;
    let mut d = device(p, &[row(&[BD, SD, LT, RS]), row(&[RS])]);
    d.step(0, 0, 0);
    assert!(d.simple[0].v.active && d.dual.v.active && d.pitched[0].v.active);
    let old = d.samples.clone();
    let new = negative_set();
    let mut r = Retired::default();
    d.set_samples(&new, &mut r);
    assert!(!d.simple[0].v.active && !d.dual.v.active && !d.pitched[0].v.active);
    assert!(!d.filter.iter().any(|f| f.v.active));
    assert!(d.simple[0].v.sample.is_none() && d.dual.b.is_none());
    assert!(Arc::ptr_eq(&d.samples, &new));
    // the old table, and the samples of BD (one FILTER voice), SD (A and B), LT and RS/CL
    assert_eq!(r.sets().count(), 1);
    assert!(Arc::ptr_eq(r.sets().next().unwrap(), &old));
    assert_eq!(r.samples().count(), 5);
    // the next step: CL (selector 0) from the new table
    d.step(48, 48, 0);
    assert!(d.simple[0].v.active);
    assert_eq!(slot_of(&d.simple[0].v.sample), -(slot::CL as i16));
}

#[test]
fn independent_closed_hat_does_not_shorten_open_hat() {
    let mut d = device(DEFAULT_PARAMS, &[]);
    d.set_independent_hats(true);
    d.trigger(OH);
    let open = (d.simple[SIMPLE_OH].v.m, d.simple[SIMPLE_OH].v.hold);
    assert!(open.1 > 0);
    d.trigger(CH);
    assert_eq!((d.simple[SIMPLE_OH].v.m, d.simple[SIMPLE_OH].v.hold), open);
    assert!(d.simple[SIMPLE_CH].v.active && d.simple[SIMPLE_OH].v.active);
}

#[test]
fn kick_send_isolated_from_snare_and_tracks_voice_level() {
    let tables = crate::tables::Tables::new();
    let context = BlockContext {
        tables: &tables, meter_index: 0, tempo: 150_000, tick: 0, stack_word: None,
    };
    for level in [0, 100] {
        let mut params = DEFAULT_PARAMS;
        params[BD_LEVEL] = level;
        let mut drum = device(params, &[row(&[BD,SD])]);
        let mut bus = [0.0; 64];
        drum.step(0, 0, 150_000);
        drum.process(&mut bus, &context);
        let stem = drum.kick_stem().unwrap();
        assert_eq!(stem.iter().any(|&v| v != 0.0), level > 0);
        assert_ne!(*stem, bus);
    }
}

#[test]
fn iron_808_selects_only_six_native_sources_and_preserves_the_clap() {
    let mut d = device(DEFAULT_PARAMS, &[row(&[BD, LT, MT, HT, RS, CP, CB, CY, OH, CH])]);
    d.set_studio_kit(true, 127);
    d.step(0, 0, 137_000);
    let bank = d.iron_bank.clone();
    let voice = |col| bank.voice(col).unwrap();
    for col in [LT, MT, HT] {
        let v = &d.pitched[col - LT];
        assert!(Arc::ptr_eq(v.v.sample.as_ref().unwrap(), &voice(col)));
        assert_eq!(v.v.m, 1.0);
        let full = v.step;
        let base = LT_LEVEL + 3 * (col - LT);
        d.live[base + 2] = 1;
        d.live[base + 1] = 96;
        d.trigger(col);
        let v = &d.pitched[col - LT];
        assert!(Arc::ptr_eq(v.v.sample.as_ref().unwrap(), &voice(col)));
        assert!(v.v.m < 1.0 && v.step > full);
    }
    for (col, sound) in [
        (CP, &d.simple[SIMPLE_CP].v.sample),
        (CB, &d.simple[SIMPLE_CB].v.sample),
        (CY, &d.filter[FILTER_CY].v.sample),
    ] {
        assert!(Arc::ptr_eq(sound.as_ref().unwrap(), &voice(col)));
    }
    assert_eq!(slot_of(&d.filter[FILTER_BD_A].v.sample), slot::BD as i16);
    assert_eq!(slot_of(&d.simple[SIMPLE_RS].v.sample), slot::CL as i16);
    assert_eq!(slot_of(&d.simple[SIMPLE_CH].v.sample), slot::CH as i16);
    assert_eq!(slot_of(&d.simple[SIMPLE_OH].v.sample), slot::OH as i16);
    d.live[CP_SELECT] = 1;
    d.trigger(CP);
    assert_eq!(slot_of(&d.simple[SIMPLE_CP].v.sample), slot::CP as i16);
    d.set_studio_kit(false, 127);
    d.trigger(LT);
    assert_eq!(slot_of(&d.pitched[0].v.sample), slot::LT as i16);
    d.live[CP_SELECT] = 0;
    d.trigger(CP);
    assert_eq!(slot_of(&d.simple[SIMPLE_CP].v.sample), slot::MA as i16);
}

#[test]
fn studio_808_closed_hat_decay_is_latched_and_independent() {
    let mut d = device(DEFAULT_PARAMS, &[]);
    d.set_independent_hats(true);
    d.accent = 1.0;
    d.trigger(OH);
    let open = d.simple[SIMPLE_OH].v.clone();
    let mut last = 0.0;
    for decay in [0, 64, 127] {
        d.set_studio_kit(false, decay);
        d.trigger(CH);
        let mut bus = [0.0; BLOCK];
        d.simple[SIMPLE_CH].process(&mut bus);
        assert!(bus[0] > 0.0 && bus[63] > last);
        last = bus[63];
        assert_eq!(d.simple[SIMPLE_OH].v.hold, open.hold);
        assert_eq!(d.simple[SIMPLE_OH].v.m, open.m);
    }
    d.set_studio_kit(true, 0);
    assert_eq!(d.simple[SIMPLE_CH].v.m, 1.0, "playing hit keeps its tail");
    d.trigger(CH);
    assert!(d.simple[SIMPLE_CH].v.m < 1.0);
}

#[test]
fn studio_mixed_808_kit_chooses_each_voice_independently_of_the_global_kit() {
    let mut drum = device(DEFAULT_PARAMS, &[row(&[LT, MT, HT, CP])]);
    drum.live[CP_SELECT] = 1;
    let mut palette = kit::Kit::default();
    palette.lanes[LT].source = kit::CLASSIC;
    palette.lanes[MT].source = kit::IRON;
    palette.lanes[CP].source = kit::IRON;
    drum.set_voice_kit(Some(&Arc::new(palette)));
    for global in [true, false] {
        drum.set_studio_kit(global, 127);
        drum.start(0);
        drum.step(0, 0, 137_000);
        let iron = |v: &Option<Arc<Sample>>, col| {
            Arc::ptr_eq(v.as_ref().unwrap(), &drum.iron_bank.voice(col).unwrap())
        };
        assert!(!iron(&drum.pitched[0].v.sample, LT));
        assert!(iron(&drum.pitched[1].v.sample, MT));
        assert_eq!(iron(&drum.pitched[2].v.sample, HT), global);
        assert!(iron(&drum.simple[SIMPLE_CP].v.sample, CP));
    }
}
