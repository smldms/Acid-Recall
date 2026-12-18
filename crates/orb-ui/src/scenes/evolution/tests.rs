use super::*;
use crate::{
    link::Link,
    model::{Panel, Step303},
};
use orb_engine::{
    studio::acid_synth::{PhraseLength, Step},
    tables::Tables,
};
use orb_player::CALL_FRAMES;
use std::sync::Arc;

fn groove() -> App {
    let mut app = App::new(Panel::new(), None);
    app.panel.transport.playing = true;
    app.panel.transport.position = 560;
    app.panel.rows[0].len[0] = 13;
    for i in 0..16 {
        app.panel.synth[0].patterns[0][i] = Step303 {
            note: [2, 5, 7, 9][i % 4],
            rest: i == 6,
            slide: i % 5 == 0,
            up: i == 9,
            accent: i % 3 == 0,
            ..Default::default()
        };
        app.panel.steps808[1][i] = i % 4 == 0 || i == 7;
        app.panel.steps808[11][i] = true;
        app.panel.steps909[1][i] = if i % 4 == 0 || i == 13 { 2 } else { 0 };
        app.panel.steps909[8][i] = 1;
    }
    let tr = &mut Arc::make_mut(&mut app.studio.settings.drum_patterns[1]).patterns[0];
    tr.length = 32;
    tr.steps.fill([0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0]);
    let syn = &mut app.studio.settings.synth_slots[1];
    syn.set_synth_active(true);
    syn.set_length(PhraseLength::Steps(11));
    syn.set_step_rate(48);
    for i in 0..16 {
        *syn.step_mut(i) = Step {
            notes: [[50, 53, 55, 57][i % 4], 0, 0, 0],
            gate_steps: 2,
        };
    }
    app.studio.settings.lanes[0].steps[..16].fill(94);
    app
}

fn tick(app: &mut App, tick: i32) {
    app.panel.transport.position = tick;
    app.update_evolution();
}

#[test]
fn seed_repeats_a_growing_figure_and_resolves_to_the_original() {
    let app = groove();
    let base = app.capture_scene();
    let mut palette = std::collections::BTreeSet::new();
    let mut tails = false;
    let mut pitched = false;
    for cycle in 1..=64 {
        let plan = Plan::new(&app, &app.scenes.bank, 1000, cycle);
        let out = plan.render(&base, &base);
        assert_eq!(out, plan.render(&base, &base));
        assert_eq!(out == base, cycle % 4 == 0);
        assert_eq!(out.settings.filters, base.settings.filters);
        assert_eq!(out.controls, base.controls);
        assert_eq!(out.settings.rumble, base.settings.rumble);
        palette.insert(out.patterns[0].clone());
        for row in [0, 2, 3] {
            let (a, b) = (&base.patterns[row], &out.patterns[row]);
            let size = if row == 0 { 6 } else { 12 };
            let mut diffs = 0;
            assert_eq!(a[..2], b[..2]);
            for (i, (s, t)) in a[2..]
                .chunks_exact(size)
                .zip(b[2..].chunks_exact(size))
                .enumerate()
            {
                if s == t {
                    continue;
                }
                diffs += 1;
                assert!(i < usize::from(a[1]) && i % 4 != 0);
                if row == 0 {
                    assert_eq!(s[1], t[1]);
                    assert_eq!(s[3..], t[3..]);
                    assert_eq!(s[5], 0);
                    if s[0] != t[0] {
                        pitched = true;
                        assert!(s[0] != 2 && s[0].abs_diff(t[0]) <= 4);
                        assert!([2, 5, 7, 9].contains(&t[0]));
                    }
                } else {
                    assert_eq!((s[1], t[1]), (0, 0));
                    assert!(
                        s[1..]
                            .iter()
                            .zip(&t[1..])
                            .all(|(&x, &y)| (x == 0) == (y == 0))
                    );
                    tails |= i >= 16;
                }
            }
            assert!(diffs <= 3);
        }
        let (a, b) = (&base.settings.synth_slots[1], &out.settings.synth_slots[1]);
        assert_eq!(a.length, b.length);
        for i in 0..16 {
            if i >= 11 || i % 4 == 0 {
                assert_eq!(a.step(i), b.step(i));
            }
            assert!(a.step(i).gate_steps.abs_diff(b.step(i).gate_steps) <= 1);
        }
    }
    assert!(pitched && tails && palette.len() > 5);
}

#[test]
fn clock_locks_and_edited_steps_override_the_preview_even_when_already_armed() {
    let mut app = groove();
    let base = app.capture_scene();
    app.scene_midi("scene.evolve", 1.);
    tick(&mut app, 767);
    assert_eq!(app.scenes.evolution.capture(&app), base);
    assert!(
        app.scenes
            .evolution
            .preview
            .as_ref()
            .unwrap()
            .armed
            .is_some()
    );
    app.scenes.bank.locks[4] = MUTATE;
    app.scenes.bank.targets[3] = false;
    app.scenes
        .bank
        .protected
        .insert("sampler1.steps".into(), MUTATE);
    tick(&mut app, 767);
    tick(&mut app, 768);
    let audible = app.scenes.evolution.capture(&app);
    assert_ne!(audible.patterns[0], base.patterns[0]);
    assert_eq!(audible.patterns[2], base.patterns[2]);
    assert_eq!(audible.settings.synth_slots, base.settings.synth_slots);
    assert_eq!(audible.settings.lanes, base.settings.lanes);
    assert_eq!(app.capture_scene(), base);
    assert_eq!(app.scenes.evolution.preview.as_ref().unwrap().due, 3 * BAR);
    let i = (0..13)
        .find(|i| audible.patterns[0][4 + 6 * i] != base.patterns[0][4 + 6 * i])
        .unwrap();
    app.panel.synth[0].patterns[0][i].note = 11;
    app.studio.settings.filters[1] = 711;
    app.panel.transport.tempo = 143_000;
    tick(&mut app, 800);
    let edited = app.capture_scene();
    assert_eq!(
        app.scenes.evolution.capture(&app).patterns[0],
        edited.patterns[0]
    );
    app.scene_midi("scene.reset", 1.);
    assert_eq!(app.capture_scene(), edited);
    assert_eq!(app.panel.transport.tempo, 143_000);
    assert!(!app.scenes.evolution.active());
}

#[test]
fn keep_writes_only_the_heard_steps_while_store_captures_the_whole_mix() {
    let mut app = groove();
    app.scene_midi("scene.evolve", 1.);
    tick(&mut app, 768);
    app.studio.settings.filters[2] = 723;
    let base = app.capture_scene();
    let audible = app.scenes.evolution.capture(&app);
    assert_ne!(audible, base);
    app.scene_midi("scene.store", 1.);
    app.scene_midi("scene.1", 1.);
    assert_eq!(app.scenes.bank.slot(0), Some(&audible));
    assert_eq!(app.capture_scene(), base);
    app.scene_midi("scene.keep", 1.);
    assert_eq!(app.capture_scene(), audible);
    assert!(!app.scenes.evolution.active());
    assert!(app.doc.modified);
}

#[test]
fn pattern_changes_stop_seek_and_recall_discard_a_queued_evolution() {
    for case in 0..5 {
        let mut app = groove();
        app.scene_midi("scene.store", 1.);
        app.scene_midi("scene.1", 1.);
        app.scene_midi("scene.evolve", 1.);
        tick(&mut app, 760);
        match case {
            0 => app.panel.rows[0].pattern = 1,
            1 => app.studio.live_patterns.current[2] = 3,
            2 => app.panel.transport.playing = false,
            3 => app.panel.transport.position = 2,
            _ => app.scene_midi("scene.recall", 1.),
        }
        let changed = app.capture_scene();
        app.update_evolution();
        assert!(!app.scenes.evolution.active());
        assert_eq!(app.capture_scene(), changed);
        assert_eq!(app.scenes.pending.is_some(), case == 4);
    }
}

#[test]
fn audio_clock_crosses_the_bar_without_writing_the_song_or_the_next_slot() {
    let (link, mut audio) = Link::new(
        Arc::new(Tables::new()),
        Some(rbm::standard::builtin_samples()),
    );
    let mut app = App::with_link(Panel::new(), link, None);
    let render = |app: &mut App, audio: &mut orb_player::Audio| {
        audio.render_i16(&mut [0; CALL_FRAMES * 4]);
        app.link.as_mut().unwrap().sync(&mut app.panel);
        app.update_evolution();
    };
    render(&mut app, &mut audio);
    let pattern = groove().panel.pattern_bytes(0);
    app.panel.replace_pattern(0, 0, pattern.clone());
    let l = app.link.as_mut().unwrap();
    l.sync(&mut app.panel);
    l.effect_command(Command::Play);
    render(&mut app, &mut audio);
    let saved = app.link.as_ref().unwrap().patterns()[0].clone();
    app.scene_midi("scene.evolve", 1.);
    assert!(app.scenes.evolution.active());
    let engine = |audio: &mut orb_player::Audio| {
        audio.current_mut().frame.devices.channels[0]
            .patterns_mut()
            .unwrap()
            .to_vec()
    };
    for _ in 0..300 {
        render(&mut app, &mut audio);
        if app.scene_ticks() >= BAR {
            break;
        }
        assert_eq!(engine(&mut audio), saved);
    }
    assert!(app.scene_ticks() >= BAR);
    assert_ne!(&engine(&mut audio)[..98], pattern);
    assert_eq!(app.link.as_ref().unwrap().patterns()[0], saved);
    assert_eq!(app.panel.pattern_bytes(0), pattern);
    app.panel.adopt_pattern(0, 1);
    app.update_evolution();
    render(&mut app, &mut audio);
    assert!(!app.scenes.evolution.active());
    assert_eq!(engine(&mut audio), saved);
}

#[test]
fn old_scene_banks_load_without_names_and_long_labels_are_utf8_safe() {
    let mut bank: Bank = toml::from_str("seed = 3").unwrap();
    assert!(!bank.has_names());
    bank.set_name(7, "Électro\nindustrielle longue");
    assert_eq!(bank.names[7].chars().count(), 18);
    assert!(!bank.names[7].contains('\n'));
    bank.set_name(8, "outside");
    assert_eq!(
        toml::from_str::<Bank>(&toml::to_string(&bank).unwrap()).unwrap(),
        bank
    );
}

#[test]
fn replacing_a_sample_rebuilds_an_armed_preview_and_protects_the_rumble_source() {
    use orb_engine::studio::audio_file::Wave;
    let mut app = groove();
    let wave = |value| {
        Some(Arc::new(Wave {
            frames: vec![[value; 2]; 16],
        }))
    };
    app.studio.waves[0] = wave(0.2);
    app.scene_midi("scene.evolve", 1.);
    tick(&mut app, 710);
    let queued_sampler = |app: &App| {
        app.scenes
            .evolution
            .preview
            .as_ref()
            .unwrap()
            .armed
            .unwrap()
            .1
            .sampler
    };
    assert!(queued_sampler(&app));
    app.studio.waves[0] = wave(-0.2);
    tick(&mut app, 720);
    assert!(!queued_sampler(&app));
    app.studio.waves[0] = wave(0.2);
    app.studio.settings.rumble.enabled = true;
    app.studio.settings.rumble.source = 3;
    tick(&mut app, 730);
    assert!(!queued_sampler(&app));
    app.studio.settings.rumble.source = 0;
    tick(&mut app, 740);
    assert!(queued_sampler(&app));
}

#[test]
fn rate_and_store_on_the_first_frame_after_the_audio_boundary_use_the_armed_phrase() {
    let mut app = groove();
    let base = app.capture_scene();
    app.scene_midi("scene.evolve", 1.);
    tick(&mut app, 760);
    app.panel.transport.position = 770;
    // The UI can receive commands before its end-of-frame update.
    app.scene_midi("scene.rate", 1.);
    app.scene_midi("scene.store", 1.);
    app.scene_midi("scene.1", 1.);
    let audible = app.scenes.bank.slot(0).unwrap().clone();
    assert_ne!(base, audible);
    app.update_evolution();
    assert_eq!(app.scenes.evolution.preview.as_ref().unwrap().due, 5 * BAR);
    assert_eq!(app.scenes.evolution.capture(&app), audible);
    app.scene_midi("scene.reset", 1.);
    assert_eq!(app.capture_scene(), base);
}

#[test]
fn studio_overlay_rearms_after_a_filter_move_and_resets_the_original_synth() {
    use orb_engine::studio::{Studio, convolution::Convolver};
    let (link, mut audio) = Link::new(
        Arc::new(Tables::new()),
        Some(rbm::standard::builtin_samples()),
    );
    let mut app = App::with_link(Panel::new(), link, None);
    let render = |app: &mut App, audio: &mut orb_player::Audio| {
        audio.render_i16(&mut [0; CALL_FRAMES * 4]);
        app.link.as_mut().unwrap().sync(&mut app.panel);
        app.update_evolution();
    };
    render(&mut app, &mut audio);
    app.studio.settings = groove().studio.settings;
    let original = app.studio.settings.synth_slots[1].steps;
    let l = app.link.as_mut().unwrap();
    let ir = Convolver::new(&[[0.1; 2]; 64]).unwrap();
    l.effect_command(Command::Studio(Box::new(Studio::new(Box::new(ir)))));
    l.effect_command(Command::StudioSettings(Box::new(
        app.studio.settings.clone(),
    )));
    l.effect_command(Command::Play);
    render(&mut app, &mut audio);
    app.scene_midi("scene.evolve", 1.);
    for _ in 0..300 {
        render(&mut app, &mut audio);
        if app.scene_ticks() >= 640 {
            break;
        }
    }
    assert!(
        app.scenes
            .evolution
            .preview
            .as_ref()
            .unwrap()
            .armed
            .unwrap()
            .1
            .synth[1]
    );
    app.studio.settings.filters[1] = 712;
    app.link
        .as_mut()
        .unwrap()
        .effect_command(Command::StudioSettings(Box::new(
            app.studio.settings.clone(),
        )));
    app.update_evolution();
    for _ in 0..300 {
        render(&mut app, &mut audio);
        if app.scene_ticks() >= BAR {
            break;
        }
    }
    let audible = &audio.current_mut().frame.studio.as_ref().unwrap().settings;
    assert_ne!(audible.synth_slots[1].steps, original);
    assert_eq!(audible.filters[1], 712);
    assert_eq!(app.studio.settings.synth_slots[1].steps, original);
    app.scene_midi("scene.reset", 1.);
    render(&mut app, &mut audio);
    let restored = &audio.current_mut().frame.studio.as_ref().unwrap().settings;
    assert_eq!(restored.synth_slots[1].steps, original);
    assert_eq!(restored.filters[1], 712);
}
