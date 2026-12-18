use super::*;
use crate::{link::Link, model::Panel};
use eframe::egui;
use orb_engine::tables::Tables;
use orb_player::{Audio, CALL_FRAMES};

#[test]
fn graphite_navigation_has_no_mods_menu() {
    fn has_mods(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Text(t) => t.galley.text() == "Mods",
            egui::Shape::Vec(items) => items.iter().any(has_mods),
            _ => false,
        }
    }
    let ctx = Context::default();
    let mut app = App::new(Panel::new(), None);
    app.menu = true;
    app.studio.modern = true;
    app.studio.ready = true;
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600.0, 1000.0),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    out.textures_delta.clear();
    assert!(!out.shapes.iter().any(|s| has_mods(&s.shape)));
}

#[test]
fn waveform_cache_remains_bounded_during_repeated_updates() {
    let frames = vec![[0.1, -0.2]; 44100 * 10];
    let mut cache = WaveformCache::default();
    for epoch in 0..64 {
        assert!(cache.get(epoch, &frames).len() <= 2048);
        let pointer = cache.peaks.as_ptr();
        assert_eq!(cache.get(epoch, &frames).as_ptr(), pointer);
    }
    assert!(cache.peaks.capacity() <= 4096);
}

fn setup() -> (App, Audio, Context) {
    let samples = Some(rbm::standard::builtin_samples());
    let (link, mut audio) = Link::new(Arc::new(Tables::new()), samples.clone());
    let mut app = App::with_link(Panel::new(), link, None);
    app.samples = samples;
    app.new_now();
    audio.render_i16(&mut vec![0; CALL_FRAMES * 4]);
    app.link.as_mut().unwrap().sync(&mut app.panel);
    let ir = Arc::new(Wave {
        frames: vec![[0.1; 2]; 64],
    });
    app.studio_command(Command::Studio(Box::new(Studio::new(Box::new(
        Convolver::new(&ir.frames).unwrap(),
    )))));
    app.studio.ir = Some(ir);
    app.studio.ready = true;
    app.studio.content = true;
    audio.render_i16(&mut vec![0; CALL_FRAMES * 4]);
    app.link.as_mut().unwrap().sync(&mut app.panel);
    let ctx = Context::default();
    (app, audio, ctx)
}

#[test]
fn sound_sweeps_keep_the_runtime_settings_allocation_and_obey_full_update_order() {
    let (mut app, mut audio, _) = setup();
    let mut buffer = [0; CALL_FRAMES * 4];
    let settings_ptr = |audio: &mut Audio| {
        let studio = audio.current_mut().frame.studio.as_ref().unwrap();
        std::ptr::from_ref(&*studio.settings)
    };
    let original = settings_ptr(&mut audio);
    // Saturate the control queue. The link retains each update in order and retries at sync.
    let link = app.link.as_mut().unwrap();
    while link.player().send(Command::Tempo(128_000)).is_ok() {}
    app.studio.settings.synth_slots[1].patch.cutoff = 0.17;
    assert!(app.flush_studio_settings());
    app.studio.settings.synth_slots[1].macros[0] = 0.72;
    assert!(app.flush_studio_settings());
    audio.render_i16(&mut buffer);
    app.link.as_mut().unwrap().sync(&mut app.panel);
    audio.render_i16(&mut buffer);
    assert_eq!(settings_ptr(&mut audio), original);
    {
        let frame = &audio.current_mut().frame;
        assert_eq!(frame.seq.globals.play, 0);
        let slot = &frame.studio.as_ref().unwrap().settings.synth_slots[1];
        assert_eq!((slot.patch.cutoff, slot.macros[0]), (0.17, 0.72));
    }
    app.studio.settings.synth_slots[1].patch.cutoff = 0.29;
    app.studio.settings.lanes[7].steps[1023] = 100;
    assert!(app.flush_studio_settings());
    app.studio.settings.synth_slots[0].patch.cutoff = 0.83;
    assert!(app.flush_studio_settings());
    assert!(!app.flush_studio_settings());
    audio.render_i16(&mut buffer);
    assert_ne!(settings_ptr(&mut audio), original);
    let s = &audio.current_mut().frame.studio.as_ref().unwrap().settings;
    assert_eq!(s.lanes[7].steps[1023], 100);
    assert_eq!(s.synth_slots[1].patch.cutoff, 0.29);
    assert_eq!(s.synth_slots[0].patch.cutoff, 0.83);
}

#[test]
fn silent_sampler_audition_publishes_positions_and_keeps_ui_repainting() {
    let (mut app, mut audio, _) = setup();
    app.studio_command(Command::StudioWave {
        lane: 0,
        wave: Some(Box::new(Wave {
            frames: vec![[0.0; 2]; 100000],
        })),
    });
    app.studio_command(Command::StudioAudition(0));
    audio.render_i16(&mut vec![0; CALL_FRAMES * 4]);
    app.link.as_mut().unwrap().sync(&mut app.panel);
    let first = app.panel.sampler_playheads[0].unwrap();
    assert!(!app.panel.transport.playing);
    assert!(app.link.as_mut().unwrap().moving(&app.panel));
    audio.render_i16(&mut vec![0; CALL_FRAMES * 4]);
    app.link.as_mut().unwrap().sync(&mut app.panel);
    assert!(app.panel.sampler_playheads[0].unwrap().source > first.source);
    app.studio_command(Command::StudioWave {
        lane: 0,
        wave: None,
    });
    audio.render_i16(&mut vec![0; CALL_FRAMES * 4]);
    app.link.as_mut().unwrap().sync(&mut app.panel);
    assert!(app.panel.sampler_playheads[0].is_none());
    assert!(
        app.link.as_mut().unwrap().moving(&app.panel),
        "clear the final drawn head"
    );
}

fn finish(app: &mut App, audio: &mut Audio, ctx: &Context) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.studio.busy() {
        audio.render_i16(&mut vec![0; CALL_FRAMES * 2]);
        app.studio_poll(ctx);
        assert!(
            std::time::Instant::now() < deadline,
            "Studio operation timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn check_comp(app: &mut App, audio: &mut Audio, route: u8, enabled: bool) {
    let link = app.link.as_mut().unwrap();
    link.sync(&mut app.panel);
    audio.render_i16(&mut [0; CALL_FRAMES * 8]);
    link.sync(&mut app.panel);
    let frame = &audio.current_mut().frame;
    assert_eq!(frame.devices.mixer.live.comp_id, route);
    assert_eq!(frame.state.master_comp, route == 1);
    assert_eq!(app.panel.comp_id, route);
    assert_eq!(app.panel.toggle_on("comp.on"), enabled);
}

#[test]
fn fresh_studio_kicks_have_headroom_without_an_accent_or_rumble() {
    for row in [2, 3] {
        let (mut app, mut audio, ctx) = setup();
        let standard = crate::session::open_bytes(&app.song_bytes().unwrap(), "plain.rbs").unwrap();
        app.studio.modern = true;
        app.start(None);
        app.studio_poll(&ctx);
        finish(&mut app, &mut audio, &ctx);
        // The kit startup preview is mixed after the master. Its position depends on
        // how many callbacks ran while the Studio worker built the convolution IR.
        // Measure the kick alone, even if initialization finished almost immediately.
        app.studio_command(Command::PreviewStop);
        check_comp(&mut app, &mut audio, 1, true);
        assert_eq!(audio.preview_position(), None);
        assert!(!app.doc.modified && !app.studio.limiter_bypassed);
        assert_eq!(app.panel.value("tr808.bd_level"), Some(117));
        assert_eq!(app.panel.value("tr909.bd_level"), Some(109));
        let frame = &mut audio.current_mut().frame;
        let settings = &frame.studio.as_ref().unwrap().settings;
        assert_eq!(settings.kits[row - 2].impact, 88);
        assert!(!settings.rumble.enabled);
        assert_eq!(settings.rumble.values[0], 0.23);
        assert_eq!(frame.devices.mixer.live.master, 100);
        assert_eq!(frame.devices.mixer.live.channels[row].level, 100);
        let seq = frame.devices.channels[row].patterns_mut().unwrap();
        for n in [0, 4, 8, 12] {
            assert_eq!(seq[2 + n * 12], 0);
            seq[3 + n * 12] = if row == 2 { 1 } else { 2 };
        }
        app.studio_command(Command::Tempo(137_000));
        app.studio_command(Command::Play);
        let mut frames = vec![0.0; 88_200];
        audio.render_f32(&mut frames);
        let peak = frames.iter().map(|x| x.abs()).fold(0.0, f32::max);
        assert!((0.26..0.45).contains(&peak), "TR row {row} peak={peak}");

        // Opening a legacy file after a fresh Studio must not inherit IMPACT.
        app.adopt(Path::new("plain.rbs"), standard);
        assert_eq!(app.studio.settings.kits[row - 2].impact, 0);
    }
}

#[test]
fn master_comp_starts_engaged_in_studio_only_and_new_restores_it() {
    let (mut app, mut audio, _) = setup();
    check_comp(&mut app, &mut audio, 0, true);
    let standard = crate::session::open_bytes(&app.song_bytes().unwrap(), "plain.rbs").unwrap();
    app.studio.modern = true;
    app.start(None);
    assert!(app.panel.toggle_on("master.comp") && app.panel.toggle_on("comp.on"));
    check_comp(&mut app, &mut audio, 1, true);
    app.panel.press("master.comp", 0.);
    check_comp(&mut app, &mut audio, 0, true);
    app.new_now();
    check_comp(&mut app, &mut audio, 1, true);
    assert!(!app.doc.modified);
    app.adopt(Path::new("plain.rbs"), standard);
    check_comp(&mut app, &mut audio, 0, true);
}

#[test]
fn master_comp_upgrades_foundry_but_respects_bypass_and_channel_inserts() {
    let (mut app, mut audio, ctx) = setup();
    app.studio.modern = true;
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demos/Foundry-140.recall");
    app.open_now(&demo);
    finish(&mut app, &mut audio, &ctx);
    assert_eq!(app.doc.path.as_ref(), Some(&demo));
    check_comp(&mut app, &mut audio, 1, true);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("master.recall");
    for (control, route, enabled) in [
        ("comp.on", 1, false),
        ("master.comp", 1, true),
        ("master.comp", 0, true),
        ("mixer4.comp", 5, true),
    ] {
        app.panel.press(control, 0.);
        check_comp(&mut app, &mut audio, route, enabled);
        app.save_to(&path);
        finish(&mut app, &mut audio, &ctx);
        assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
        app.new_now();
        app.open_now(&path);
        finish(&mut app, &mut audio, &ctx);
        assert_eq!(app.doc.path.as_ref(), Some(&path));
        check_comp(&mut app, &mut audio, route, enabled);
    }
}

#[test]
fn master_comp_ignores_legacy_scene_values_even_after_arming() {
    let advance = |app: &mut App, audio: &mut Audio, due, route| {
        for _ in 0..32 {
            check_comp(app, audio, route, true);
            if app.scene_ticks() >= due {
                return;
            }
        }
        panic!("scene boundary not reached");
    };
    let (mut app, mut audio, _) = setup();
    app.studio.modern = true;
    app.enable_master_comp();
    app.studio_command(Command::Play);
    check_comp(&mut app, &mut audio, 1, true);
    let mut scene = app.capture_scene();
    let legacy = [
        ("mixer.comp_id", 5),
        ("comp.on", 0),
        ("comp.ratio", 127),
        ("comp.threshold", 0),
    ];
    for (id, value) in legacy {
        assert!(!scene.controls.contains_key(id));
        scene.controls.insert(id.into(), value);
    }
    scene.controls.insert("mixer.pcf_id".into(), 3);
    let due = app.scene_ticks() + 180;
    app.arm_scene(&scene, due).unwrap();
    app.panel.set_knob("comp.ratio", 600);
    app.panel.set_knob("comp.threshold", 300);
    let settings = |p: &Panel| [p.value("comp.ratio"), p.value("comp.threshold")];
    let adjusted = settings(&app.panel);
    advance(&mut app, &mut audio, due, 1);
    assert_eq!(app.panel.pcf_id, 3, "the musical controls were recalled");
    assert_eq!(settings(&app.panel), adjusted);

    // A second queued scene must not re-enable a manual bypass either.
    scene.controls.insert("mixer.comp_id".into(), 1);
    let due = app.scene_ticks() + 180;
    app.arm_scene(&scene, due).unwrap();
    app.panel.press("master.comp", 0.);
    advance(&mut app, &mut audio, due, 0);
    app.apply_scene(&scene).unwrap();
    check_comp(&mut app, &mut audio, 0, true);
    assert_eq!(settings(&app.panel), adjusted);
    scene.sanitize();
    for (id, _) in legacy {
        assert!(!scene.controls.contains_key(id));
    }
}

#[test]
fn unloading_can_be_undone_and_redone_with_the_original_pcm_and_warp_settings() {
    let (mut app, mut audio, ctx) = setup();
    let wave = Arc::new(Wave {
        frames: vec![[0.2, -0.1]; 10000],
    });
    app.studio.waves[0] = Some(wave.clone());
    app.studio.names[0] = "Original.wav".into();
    app.studio.settings.lanes[0].pitch = 7;
    app.studio.settings.lanes[0]
        .warp_markers
        .insert(0.5, 0.6, 0.0, 1.0)
        .unwrap();
    app.sampler_history_reset();
    app.sampler_unload(0);
    app.studio_poll(&ctx);
    assert!(app.studio.waves[0].is_none());
    app.sampler_history_step(&ctx, false);
    assert!(app.studio.history_restoring);
    finish(&mut app, &mut audio, &ctx);
    assert!(Arc::ptr_eq(app.studio.waves[0].as_ref().unwrap(), &wave));
    assert_eq!(app.studio.names[0], "Original.wav");
    assert_eq!(app.studio.settings.lanes[0].pitch, 7);
    assert_eq!(app.studio.settings.lanes[0].warp_markers.points().len(), 1);
    app.studio_command(Command::StudioAudition(0));
    let mut out = vec![0; CALL_FRAMES * 4];
    audio.render_i16(&mut out);
    assert!(
        out.iter().any(|&v| v != 0),
        "undo must restore the actual player sample"
    );
    app.sampler_history_step(&ctx, true);
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.waves[0].is_none());
}

#[test]
fn polymeter_save_reopens_each_tr_length_and_keeps_hidden_hits() {
    let (mut app, mut audio, ctx) = setup();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("polymeter.recall");
    app.drum_set_length(2, 64);
    app.drum_set_step(2, 4, 63, 1);
    app.drum_set_length(2, 11);
    app.drum_set_length(3, 7);
    // End the edit frame, forwarding each new length to the song mirror.
    app.flush_studio_settings();
    app.link.as_mut().unwrap().sync(&mut app.panel);
    audio.render_i16(&mut [0; CALL_FRAMES * 4]);
    app.link.as_mut().unwrap().sync(&mut app.panel);
    assert_eq!(app.link.as_ref().unwrap().patterns()[2][1], 11);
    assert_eq!(app.link.as_ref().unwrap().patterns()[3][1], 7);
    app.save_to(&path);
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
    app.new_now();
    app.open_now(&path);
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
    assert_eq!((app.drum_length(2), app.drum_length(3)), (11, 7));
    app.drum_set_length(2, 64);
    assert_eq!(app.drum_step(2, 4, 63), 1);
}

#[test]
fn save_and_open_restore_embedded_sample_last_step_and_mix_settings() {
    for extension in ["recall", "orb338"] {
        let (mut app, mut audio, ctx) = setup();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(format!("session.{extension}"));
        app.studio.settings.lanes[7].bars = 64;
        app.studio.settings.lanes[7].steps[1023] = 117;
        // The legacy fixture predates factory level trims.
        for slot in &mut app.studio.settings.synth_slots { slot.patch.trim_db = 0.0; }
        // A dormant patch belongs to its slot even while that slot plays its TB.
        app.studio.settings.synth_slots[0].macros[1] = 0.75;
        let synth = &mut app.studio.settings.synth_slots[1];
        synth.enabled = true;
        synth.steps[0].notes = [48, 55, 62, 67];
        synth.steps[0].gate_steps = 4;
        synth.length = orb_engine::studio::acid_synth::PhraseLength::Bars(128);
        synth.step_mut(2047).notes = [52, 59, 64, 71];
        synth.step_mut(512).gate_steps = 512;
        let expected_slots = app.studio.settings.synth_slots.clone();
        app.studio.settings.return_gain = 0.73;
        app.studio.settings.sampler_bus.gain = 0.42;
        app.studio.settings.sampler_bus.dist = true;
        app.studio.settings.sampler_bus.delay = 0.31;
        app.studio.settings.sampler_bus.reverb_send = 0.24;
        app.studio.settings.lanes[7].reverse = true;
        app.studio.settings.lanes[7].warp = true;
        app.studio.settings.lanes[7].warp_bpm = 137.5;
        app.studio.settings.lanes[7].warp_beats = 8;
        app.studio.settings.lanes[7].warp_grid = true;
        app.studio.settings.lanes[7]
            .warp_markers
            .insert(0.4, 0.6, 0.0, 1.0)
            .unwrap();
        app.studio.waves[7] = Some(Arc::new(Wave {
            frames: vec![[0.2, -0.1]; 1000],
        }));
        app.settings.sidechain.depth = [21, 48];
        app.settings.closed_hat_level = Some(42);
        app.doc.modified = true;
        app.save_to(&path);
        finish(&mut app, &mut audio, &ctx);
        assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
        assert!(path.is_file());
        assert!(std::fs::read(&path).unwrap().starts_with(b"ORB338S6"));
        assert!(!app.doc.modified);
        app.studio.settings.lanes[7].steps[1023] = 0;
        app.studio.settings.synth_slots = Default::default();
        app.open_now(&path);
        assert!(app.studio.opening);
        finish(&mut app, &mut audio, &ctx);
        assert_eq!(app.studio.settings.lanes[7].steps[1023], 117);
        assert_eq!(app.studio.settings.synth_slots, expected_slots);
        assert!(app.studio.settings.lanes[7].reverse);
        assert!(app.studio.settings.lanes[7].warp);
        assert_eq!(app.studio.settings.lanes[7].warp_bpm, 137.5);
        assert_eq!(app.studio.settings.lanes[7].warp_beats, 8);
        assert!(app.studio.settings.lanes[7].warp_grid);
        let marker = app.studio.settings.lanes[7].warp_markers.points()[0];
        assert_eq!((marker.source, marker.target), (0.4, 0.6));
        assert_eq!(app.studio.settings.sampler_bus.gain, 0.42);
        assert!(app.studio.settings.sampler_bus.dist);
        assert_eq!(app.studio.settings.sampler_bus.delay, 0.31);
        assert_eq!(app.studio.settings.sampler_bus.reverb_send, 0.24);
        assert_eq!(app.panel.value("studio.return"), Some(93));
        assert_eq!(app.studio.waves[7].as_ref().unwrap().frames.len(), 1000);
        assert_eq!(app.settings.sidechain.depth, [21, 48]);
        assert_eq!(app.settings.closed_hat_level, Some(42));
        assert_eq!(app.doc.path.as_ref(), Some(&path));
        assert!(!app.doc.modified);
        // Normal Save keeps the opened legacy path rather than silently renaming the file.
        app.studio.settings.return_gain = 0.61;
        app.doc.modified = true;
        app.save();
        assert!(!app.browsing());
        finish(&mut app, &mut audio, &ctx);
        assert_eq!(app.doc.path.as_ref(), Some(&path));
        assert!(path.is_file());
    }
}

#[test]
fn new_studio_save_defaults_to_recall() {
    let (mut app, mut audio, ctx) = setup();
    let folder = tempfile::tempdir().unwrap();
    app.studio_save(&folder.path().join("new-session"), &ctx);
    finish(&mut app, &mut audio, &ctx);
    assert_eq!(app.doc.path, Some(folder.path().join("new-session.recall")));
    assert!(!folder.path().join("new-session.orb338").exists());
}

#[test]
fn async_save_does_not_clear_edits_made_after_its_snapshot() {
    let (mut app, mut audio, ctx) = setup();
    let folder = tempfile::tempdir().unwrap();
    app.doc.modified = true;
    app.studio_save(&folder.path().join("session.orb338"), &ctx);
    app.settings.sidechain.depth[0] = 13;
    finish(&mut app, &mut audio, &ctx);
    assert!(app.doc.modified);
    assert!(app.after_save.is_none());
}

#[test]
fn successful_save_runs_deferred_new_and_rejected_save_clears_the_deferred_action() {
    let (mut app, mut audio, ctx) = setup();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("session.orb338");
    app.doc.modified = true;
    app.after_save = Some(crate::menu::Then::New);
    app.studio_save(&path, &ctx);
    finish(&mut app, &mut audio, &ctx);
    assert!(path.is_file());
    assert!(!app.studio.content && !app.doc.modified);
    let (_tx, rx) = mpsc::sync_channel(1);
    app.studio.worker = Some(rx);
    app.after_save = Some(crate::menu::Then::Quit);
    app.studio_save(&path, &ctx);
    assert!(app.after_save.is_none());
}

#[test]
fn invalid_open_preserves_dirty_document_and_existing_studio() {
    let (mut app, mut audio, ctx) = setup();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("broken.orb338");
    std::fs::write(&path, b"not a project").unwrap();
    app.studio.settings.return_gain = 0.73;
    app.doc.modified = true;
    let settlement = app.settlement;
    app.studio_open(&path, &ctx);
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.notice.is_some());
    assert_eq!(app.studio.settings.return_gain, 0.73);
    assert!(app.doc.modified);
    assert_eq!(app.settlement, settlement);
}

#[test]
fn midi_routes_independently_to_machine_sends_and_sampler_zero() {
    let (mut app, mut audio, ctx) = setup();
    app.panel.set_knob("studio.send4", 1000);
    app.panel.set_knob("sampler8.level", 0);
    app.studio_midi();
    app.studio_poll(&ctx);
    audio.render_i16(&mut vec![0; CALL_FRAMES * 4]);
    let studio = audio.current_mut().frame.studio.as_ref().unwrap();
    assert_eq!(studio.settings.sends, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(studio.settings.lanes[7].gain, 0.0);
    assert_eq!(studio.settings.lanes[6].gain, 0.7);
}

#[test]
fn new_editors_render_in_modern_rack_without_an_audio_device() {
    let ctx = Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut app = App::new(Panel::new(), None);
    app.studio.modern = true;
    app.studio.ready = true;
    app.studio.sampler_open = true;
    app.studio.reverb_open = true;
    let wave = Arc::new(Wave {
        frames: vec![[0.2, -0.1]; 128],
    });
    app.studio.waves[0] = Some(wave.clone());
    app.studio.ir = Some(wave);
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 900.0),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    assert!(app.studio.sampler_open && app.studio.reverb_open);
}

#[test]
fn pitch_pickup_crosses_every_semitone_and_rearms_for_external_edits() {
    use crate::midi::{Binding, Cc, Config, Router};
    let mut app = App::new(Panel::new(), None);
    let config = Config {
        enabled: true,
        pickup: true,
        bindings: vec![Binding {
            input: 0,
            channel: 1,
            controller: 74,
            target: "sampler1.pitch".into(),
        }],
        ..Config::default()
    };
    let mut router = Router::default();
    let cc = |value| Cc {
        channel: 1,
        controller: 74,
        value,
    };
    for value in (0..=64).rev().chain(1..=127) {
        router.apply(cc(value), &config, &mut app.panel, 0.0);
        app.studio_midi();
        app.panel.events.clear();
        assert_eq!(
            app.studio.settings.lanes[0].pitch,
            (f64::from(value) / 127.0 * 48.0 - 24.0).round() as i8,
            "CC {value}"
        );
    }
    assert_eq!(app.studio.settings.lanes[0].pitch, 24);
    app.studio.settings.lanes[0].pitch = 12;
    app.studio_mirror();
    router.apply(cc(126), &config, &mut app.panel, 0.0);
    app.studio_midi();
    app.panel.events.clear();
    assert_eq!(app.studio.settings.lanes[0].pitch, 12);
    for value in (0..=95).rev() {
        router.apply(cc(value), &config, &mut app.panel, 0.0);
        app.studio_midi();
        app.panel.events.clear();
    }
    assert_eq!(app.studio.settings.lanes[0].pitch, -24);
}

#[test]
fn compact_compressor_and_reverb_buttons_have_independent_click_regions() {
    let ctx = Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut app = App::new(Panel::new(), None);
    app.studio.modern = true;
    app.studio.ready = true;
    let mut draw = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(crate::graphite_rack::WIDTH, crate::graphite_rack::HEIGHT),
                )),
                events,
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
    };
    draw(Vec::new());
    // Open the detailed rack through the real toolbar before testing its insert buttons.
    let layout = egui::Id::unique(("graphite-button", ("studio-layout", 1_usize)));
    let pos = ctx.read_response(layout).expect("RACK switch must be visible").interact_rect.center();
    for pressed in [true, false] {
        draw(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]);
    }
    draw(Vec::new());
    // Resolve the live hit areas after the fixed Recall Unit and folding rail.
    let route = |i: usize| ctx.read_response(egui::Id::unique(("graphite-button", (0usize, "route", i))))
        .expect("first strip route must be visible").interact_rect;
    let buttons = [route(2), route(3)];
    assert!(!buttons[0].intersects(buttons[1]));
    for target in buttons {
        assert!(target.is_positive());
        let pos = target.center();
        for pressed in [true, false] {
            draw(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]);
        }
    }
    assert_eq!(app.panel.comp_id, 2);
    assert_eq!(app.studio.settings.sends, [0.3, 0.0, 0.0, 0.0]);
}

#[test]
fn foundry_live_137_has_eight_playable_scenes_with_accented_909_and_sustained_pads() {
    let (mut app, mut audio, ctx) = setup();
    app.studio.modern = true;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demos/Foundry-Live-137.recall");
    app.open_now(&path);
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
    check_comp(&mut app, &mut audio, 1, true);
    assert_eq!(app.panel.transport.tempo, 137_000);
    assert!(app.studio.waves[..4].iter().all(Option::is_some));
    assert!(app.scenes.bank.has_names());
    assert_eq!(app.scenes.bank.snapshots().count(), 8);
    let patterns = &app.link.as_ref().unwrap().patterns()[3];
    for (i, scene) in app.scenes.bank.snapshots().enumerate() {
        assert_eq!(scene.selected, [i as u8; 4]);
        assert_eq!(scene.live_patterns, [i as u8; 3]);
        assert_eq!(scene.controls["mixer4.mute"], i32::from(i != 4));
        assert!(scene.controls["tr909.ac_level"] > 0);
        assert_eq!(scene.patterns[3][1], 16);
        assert_eq!(&patterns[i * 194..][..194], &scene.patterns[3][..194]);
        for (n, step) in scene.patterns[3][2..194].chunks_exact(12).enumerate() {
            assert_eq!(step[1] != 0, n % 4 == 0);
            if step[1] != 0 {
                assert_eq!(&step[..2], &[2, 2]);
            }
        }
        let pad = &scene.settings.synth_slots[1];
        assert!(pad.enabled && pad.sequence_enabled && (68..=73).contains(&pad.preset));
        assert_eq!(pad.step_count(), 64);
        for n in [0, 32] {
            assert_eq!(pad.step(n).notes[0], 50);
            assert!(pad.step(n).gate_steps >= 30);
        }
    }
}

#[test]
fn foundry_iron_reopens_with_independent_drum_patterns_and_recalls_the_pedals() {
    let (mut app, mut audio, ctx) = setup();
    app.studio.modern = true;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demos/Foundry-IRON-137.recall");
    app.open_now(&path);
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
    check_comp(&mut app, &mut audio, 1, true);
    assert_eq!(app.panel.transport.tempo, 137_000);
    assert_eq!(app.studio.settings.iron, [true; 2]);
    assert!(app.studio.waves[..4].iter().all(Option::is_some));
    let scenes: Vec<_> = app.scenes.bank.snapshots().cloned().collect();
    assert_eq!(scenes.len(), 8);

    // Check the standalone drum buttons before Recall can write any pattern back.
    let patterns = app.link.as_ref().unwrap().patterns();
    let mut heard = [[false; 12]; 2];
    let mut pedals = [false; 3];
    for (i, scene) in scenes.iter().enumerate() {
        assert_eq!(scene.selected, [i as u8; 4]);
        assert_eq!(scene.live_patterns, [i as u8; 3]);
        assert_eq!(scene.settings.iron, [true; 2]);
        assert_eq!(scene.settings.rumble.values[0], 0.23);
        assert_eq!(scene.controls["tr808.slot7_switch"], 0);
        assert!(scene.controls["tr909.ac_level"] > 0);
        assert_eq!(scene.patterns[3][1], 16);
        for row in [2, 3] {
            let drum = &scene.patterns[row];
            assert_eq!(&patterns[row][i * 194..][..194], &drum[..194]);
            let audible = scene.controls[&format!("mixer{}.mute", row + 1)] != 0;
            for (step, hits) in drum[2..].chunks_exact(12).take(usize::from(drum[1])).enumerate() {
                if row == 3 && step % 4 == 0 {
                    assert_eq!(&hits[..2], &[2, 2]);
                }
                for (used, &hit) in heard[row - 2].iter_mut().zip(hits) {
                    *used |= audible && hit != 0;
                }
            }
        }
        if scene.controls["mixer1.dist"] != 0 {
            pedals[usize::from(scene.settings.drive_model)] = true;
        }
    }
    for (machine, column, name) in orb_engine::studio::iron::VOICES {
        assert!(heard[machine][column], "Missing IRON voice {name}");
    }
    assert_eq!(pedals, [false, true, true]);

    for i in [3, 5, 6, 0] {
        app.scene_midi(&format!("scene.{}", i + 1), 1.0);
        app.scene_midi("scene.recall", 1.0);
        app.flush_studio_settings();
        check_comp(&mut app, &mut audio, 1, true);
        let settings = &audio.current_mut().frame.studio.as_ref().unwrap().settings;
        assert_eq!(settings.drive_model, scenes[i].settings.drive_model);
        assert_eq!(settings.hat_tail, scenes[i].settings.hat_tail);
    }
}

#[test]
fn one_strip_click_wakes_bypassed_processors_and_keeps_saved_routes() {
    let (mut app, mut audio, ctx) = setup();
    app.studio.modern = true;
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demos/Foundry-IRON-137.recall");
    app.open_now(&demo);
    finish(&mut app, &mut audio, &ctx);
    check_comp(&mut app, &mut audio, 1, true);
    assert!(!app.panel.toggle_on("pcf.on"));
    // The kit stores an off PCF. Exercise every route with the real audio
    // callback, including the case where a scene left a route armed.
    for row in [2, 3, 0, 1] {
        for fx in ["pcf", "dist"] {
            let gate = format!("{fx}.on");
            let id = format!("mixer{}.{fx}", row + 1);
            if app.panel.toggle_on(&gate) {
                app.panel.press(&gate, 0.);
                check_comp(&mut app, &mut audio, 1, true);
            }
            for armed in [false, true] {
                assert!(!app.panel.insert_active(&id));
                assert_eq!(app.panel.toggle_on(&id), armed);
                if fx == "dist" {
                    assert_eq!(app.capture_scene().controls[&id], i32::from(armed));
                }
                app.panel.press(&id, 0.);
                check_comp(&mut app, &mut audio, 1, true);
                let routing = &audio.current_mut().frame.state.channels[row].routing;
                assert!(if fx == "pcf" { routing.pcf } else { routing.dist });
                assert!(app.panel.toggle_on(&gate) && app.panel.insert_active(&id));
                app.panel.press(if armed { &id } else { &gate }, 0.);
                check_comp(&mut app, &mut audio, 1, true);
                assert!(!app.panel.insert_active(&id));
            }
        }
    }
    app.panel.press("mixer3.pcf", 0.);
    app.panel.press("mixer4.pcf", 0.);
    check_comp(&mut app, &mut audio, 1, true);
    assert!(!app.panel.insert_active("mixer3.pcf"));
    assert!(app.panel.insert_active("mixer4.pcf"));
    app.panel.press("comp.on", 0.);
    app.panel.press("mixer4.comp", 0.);
    check_comp(&mut app, &mut audio, 5, true);
    assert!(app.panel.insert_active("mixer4.comp"));
}

#[test]
fn forge_137_recalls_portable_user_drums_and_input_delays() {
    let (mut app, mut audio, ctx) = setup();
    app.studio.modern = true;
    app.open_now(&Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/demos/Foundry-FORGE-137.recall"));
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
    assert_eq!(app.panel.transport.tempo, 137_000);
    let scenes: Vec<_> = app.scenes.bank.snapshots().cloned().collect();
    assert_eq!(scenes.len(), 8);
    for i in [3,0,6,2,1,7,5,4,0] {
        let scene = &scenes[i];
        assert_eq!(scene.patterns[2][1], [11,9,7,11,6,13,7,9][i]);
        assert_eq!(scene.patterns[3][1],16);
        let kits = &scene.settings.kits;
        for (m,j) in [(0,4),(0,8),(1,7),(1,8)] {
            let lane = &kits[m].lanes[j];
            assert!(lane.sample.as_ref().is_some_and(|s| s.frames() > 0));
        }
        if i == 0 {
            for step in (0..16).step_by(4) {
                let pos = 2 + step * 12;
                assert_eq!(&scene.patterns[3][pos..pos+2], &[0,2]);
            }
        }
        assert!(kits[1].lanes[8].delay_ms > 0);
        app.scene_midi(&format!("scene.{}", i+1),1.0);
        app.scene_midi("scene.recall",1.0);
        app.flush_studio_settings();
        check_comp(&mut app,&mut audio,1,true);
        let st=&audio.current_mut().frame.studio.as_ref().unwrap().settings;
        assert!(st.kits == *kits, "scene {} did not reach the engine", i+1);
    }
}

#[test]
fn alloy_137_keeps_chords_track_echo_and_kick_independent_across_recalls() {
    use orb_engine::studio::acid_presets::ALLOY_START;
    let (mut app, mut audio, ctx) = setup();
    app.studio.modern = true;
    app.open_now(&Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/demos/Foundry-ALLOY-137.recall"));
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
    assert_eq!(app.panel.transport.tempo, 137_000);
    let scenes: Vec<_> = app.scenes.bank.snapshots().cloned().collect();
    assert_eq!(scenes.len(), 8);
    for i in [3, 0, 6, 2, 1, 7, 5, 4] {
        let scene = &scenes[i];
        assert_eq!(scene.patterns[2][1], [7, 9, 13, 11, 6, 7, 11, 13][i]);
        assert_eq!(scene.patterns[3][1], 16);
        let slot = &scene.settings.synth_slots[1];
        assert!(slot.enabled && !slot.patch.mono);
        assert_eq!(usize::from(slot.preset), ALLOY_START + [0, 1, 2, 3, 7, 5, 6, 4][i]);
        assert!(slot.step(0).notes.iter().all(|n| *n != 0));
        let kits = &scene.settings.kits;
        assert_eq!(kits[1].impact, 88);
        assert!(kits.iter().all(|k| k.lanes[1].delay_send == 0));
        assert!(kits[0].lanes.iter().any(|lane| lane.delay_send > 0));
        if i == 0 {
            assert_eq!(kits[1].lanes[8].delay_send, 99);
            assert_eq!(slot.step(0).notes, [50, 57, 60, 65]);
        }
        app.scene_midi(&format!("scene.{}", i + 1), 1.0);
        app.scene_midi("scene.recall", 1.0);
        app.flush_studio_settings();
        check_comp(&mut app, &mut audio, 1, true);
        let state = &audio.current_mut().frame.studio.as_ref().unwrap().settings;
        assert_eq!(state.synth_slots[1].preset, slot.preset);
        assert!(state.kits == *kits);
    }
}

#[test]
fn voice_137_recall_applies_the_calibrated_patch_and_gate_to_the_audio_engine() {
    use orb_engine::studio::acid_presets::PRESETS;
    let (mut app, mut audio, ctx) = setup();
    app.studio.modern = true;
    app.open_now(&Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/demos/Foundry-VOICE-137.recall"));
    finish(&mut app, &mut audio, &ctx);
    assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
    assert_eq!(app.panel.transport.tempo, 137_000);
    let scenes: Vec<_> = app.scenes.bank.snapshots().cloned().collect();
    assert_eq!(scenes.len(), 8);
    for i in [3, 0, 6, 2, 1, 7, 5, 4] {
        let slot = &scenes[i].settings.synth_slots[1];
        let index = [82, 83, 84, 85, 81, 76, 77, 74][i];
        assert_eq!(slot.preset as usize, index);
        assert_eq!(slot.patch, PRESETS[index].1);
        assert_eq!(slot.gater.enabled, matches!(i, 0 | 2 | 3 | 5 | 6));
        app.scene_midi(&format!("scene.{}", i+1), 1.);
        app.scene_midi("scene.recall", 1.);
        app.flush_studio_settings();
        check_comp(&mut app, &mut audio, 1, true);
        let b = &audio.current_mut().frame.studio.as_ref().unwrap().settings.synth_slots[1];
        assert_eq!(b.gater, slot.gater);
        assert_eq!(b.patch, slot.patch);
    }
}
