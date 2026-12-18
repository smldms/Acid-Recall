//! AC #2 of task-043: the audio callback allocates and frees nothing.
//!
//! This test binary's global allocator counts the allocations, reallocations and frees made on
//! a thread while that thread is "armed"; the test arms itself only around the callback's work
//! ([`Audio::render_i16`] and [`Output::fill`]) and sends every kind of command from the
//! unarmed UI side in between: transport, song and pattern mode, loop, tempo, shuffle, Vintage,
//! device controllers, the mixer's master and mutes, a data block, the panel's device and
//! pattern messages (task-055, a whole pattern's box included), the mod change (task-056),
//! the preview player's startup sound, its replacement, stop and end (task-074), songs loaded over
//! a stopped song, over a playing one (pending) and switched to by Play, through the direct 44.1
//! kHz path and the resampled one, with stereo, mono and six-channel devices. The callback's songs
//! play the drum machines, the 303s and every effect (the corpus song `full_mix`).
//!
//! Locks: the callback's code uses no `Mutex`, `RwLock` or `Condvar` (the engine's process
//! globals are atomics, `orb_engine::process`; the queues are `rtrb`'s and `triple_buffer`'s
//! lock-free ones), which `the_callback_crates_hold_no_lock` checks in the sources. That check is
//! textual and its scope is narrow: it greps `crates/orb-player/src` and `crates/orb-engine/src`
//! (skipping the unit-test files `tests.rs` and `test_cell.rs`) for the words `Mutex`, `RwLock`,
//! `Condvar`, `Barrier`, `Once` (also `OnceLock`), `mpsc` and `parking_lot`; it does not see a
//! lock under another name (`output::Health` is atomics only: the data callback's `h.data()`
//! reads the clock and stores atomics; the error callback allocates for `e.to_string()`, on the
//! error path only, which is not the render path), a spin loop, or the dependencies' code (rtrb,
//! triple_buffer and rubato's `process_into_buffer` are lock-free by their documentation).

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::Ordering;

use common::{kit, manifest, samples, send, song, tables};
use orb_engine::samples::Sample;
use orb_engine::song::Device;
use orb_player::output::Output;
use orb_player::{Audio, CALL_FRAMES, Command, Player, Preview};

struct Counting;

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if ARMED.try_with(|a| a.get()).unwrap_or(false) {
        let _ = EVENTS.try_with(|events| events.set(events.get() + 1));
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        note();
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

/// Runs `f` armed and returns the allocator events it caused.
fn armed(f: impl FnOnce()) -> usize {
    let before = EVENTS.with(Cell::get);
    ARMED.with(|a| a.set(true));
    f();
    ARMED.with(|a| a.set(false));
    EVENTS.with(Cell::get) - before
}

/// The counter works: an allocation made armed is counted.
#[test]
fn the_counter_counts() {
    let n = armed(|| drop(std::hint::black_box(vec![1u8; 10])));
    assert_eq!(n, 2);
}

#[test]
fn studio_drum_bank_replacement_and_clear_do_not_allocate_or_free_in_callback() {
    let (mut player, mut audio) = Player::new(tables(), Some(samples()));
    let mut buf = [0; 2 * CALL_FRAMES];
    let convolver =
        || Box::new(orb_engine::studio::convolution::Convolver::new(&[[0.0; 2]; 64]).unwrap());
    send(
        &mut player,
        Command::Studio(Box::new(orb_engine::studio::Studio::new(convolver()))),
    );
    assert_eq!(render(&mut audio, &mut buf, 1), 0);
    player.collect_garbage();
    let mut settings = Box::<orb_engine::studio::Settings>::default();
    for (bank, kit) in settings.drum_patterns.iter_mut().zip(&mut settings.kits) {
        let bank = std::sync::Arc::make_mut(bank);
        bank.patterns[0].length = 64;
        bank.patterns[0].steps[47][1] = 1;
        let kit = std::sync::Arc::make_mut(kit);
        kit.impact = 90;
        for (i, lane) in kit.lanes.iter_mut().enumerate().skip(1) {
            bank.patterns[0].steps[i - 1][i] = 1;
            lane.delay_send = 105;
        }
    }
    let old_bank = std::sync::Arc::downgrade(&settings.drum_patterns[0]);
    let old_kit = std::sync::Arc::downgrade(&settings.kits[1]);
    send(&mut player, Command::StudioSettings(settings));
    send(&mut player, Command::Play);
    assert_eq!(render(&mut audio, &mut buf, 300), 0);
    player.collect_garbage();
    send(&mut player, Command::StudioSettings(Box::default()));
    assert_eq!(render(&mut audio, &mut buf, 1), 0);
    assert!(
        old_bank.upgrade().is_some(),
        "bank freed before UI retirement"
    );
    assert!(old_kit.upgrade().is_some());
    player.collect_garbage();
    assert!(old_bank.upgrade().is_none());
    assert!(old_kit.upgrade().is_none());
    send(&mut player, Command::StudioClear);
    assert_eq!(render(&mut audio, &mut buf, 1), 0);
    player.collect_garbage();
}

#[test]
fn a_live_keyboard_reaches_the_stopped_player_without_allocating() {
    use orb_engine::studio::{Studio, acid_live::Event, convolution::Convolver};
    let (mut player, mut audio) = Player::new(tables(), None);
    let mut studio = Box::new(Studio::new(Box::new(Convolver::new(&[[0.0; 2]; 64]).unwrap())));
    let slot = &mut studio.settings.synth_slots[0];
    slot.enabled = true;
    slot.sequence_enabled = false;
    slot.patch.attack = 0.0;
    send(&mut player, Command::Studio(studio));
    send(&mut player, Command::Master(110));
    send(&mut player, Command::MixerChannel { channel: 0, field: 1, value: 110 });
    send(&mut player, Command::ChannelEnabled { channel: 0, on: true });
    for (key, pitch) in [(1, 48), (2, 55), (3, 60)] {
        send(&mut player, Command::AcidLive { slot: 0,
            event: Event::On { key, pitch, velocity: 120, grid: 48 } });
    }
    let mut buf = [0i16; 2 * CALL_FRAMES];
    assert_eq!(render(&mut audio, &mut buf, 5), 0);
    assert!(buf.iter().any(|s| s.unsigned_abs() > 3), "stopped keyboard must reach audio output");
    send(&mut player, Command::AcidLive { slot: 0, event: Event::Panic });
    assert_eq!(render(&mut audio, &mut buf, 3), 0);
}

#[test]
fn parallel_armed_tests_do_not_count_each_others_allocations() {
    use std::sync::{Arc, atomic::AtomicBool};
    let start = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let worker_start = start.clone();
    let worker_done = done.clone();
    let worker = std::thread::spawn(move || {
        while !worker_start.load(Ordering::Acquire) {
            std::hint::spin_loop();
        }
        let count = armed(|| drop(std::hint::black_box(vec![1u8; 10])));
        worker_done.store(true, Ordering::Release);
        count
    });
    let local = armed(|| {
        start.store(true, Ordering::Release);
        while !done.load(Ordering::Acquire) {
            std::hint::spin_loop();
        }
    });
    assert_eq!(worker.join().unwrap(), 2);
    assert_eq!(local, 0);
}

#[test]
fn midi_clock_bridge_does_not_allocate_on_the_audio_thread() {
    use orb_player::clock::{InputFrame, MASTER, OFF, SLAVE};
    let (mut player, mut audio) = Player::new(tables(), None);
    let mut connection = player.take_midi_clock().unwrap();
    let mut buf = [0; 2 * CALL_FRAMES];
    connection.shared.mode.store(MASTER, Ordering::Release);
    send(&mut player, Command::Play);
    assert_eq!(render(&mut audio, &mut buf, 8), 0);
    while connection.output.pop().is_ok() {}
    connection.shared.mode.store(SLAVE, Ordering::Release);
    connection.shared.write(InputFrame {
        at: connection.shared.now(),
        tick: 96,
        period: 20_833_333,
        playing: true,
        generation: 1,
    });
    assert_eq!(render(&mut audio, &mut buf, 8), 0);
    connection.shared.write(InputFrame {
        at: connection.shared.now(),
        tick: 144,
        period: 20_833_333,
        playing: false,
        generation: 2,
    });
    assert_eq!(render(&mut audio, &mut buf, 8), 0);
    connection.shared.mode.store(OFF, Ordering::Release);
    assert_eq!(render(&mut audio, &mut buf, 8), 0);
}

/// `calls` engine calls through `render_i16`, armed; returns the events.
fn render(a: &mut Audio, buf: &mut [i16], calls: usize) -> usize {
    armed(|| {
        for _ in 0..calls {
            a.render_i16(&mut buf[..2 * CALL_FRAMES]);
        }
    })
}

#[test]
fn the_callback_does_not_allocate() {
    let m = manifest();
    let mix = song(&m["diag"]["full_mix"]);
    let other = song(&m["diag"]["delay_automated"]);
    let (mut p, mut a) = Player::new(tables(), Some(samples()));
    let mut buf = vec![0i16; 2 * CALL_FRAMES];
    let mut events = render(&mut a, &mut buf, 4);
    // a song over the stopped empty song: it becomes current at once
    assert!(p.load(&mix, Some(samples())).is_ok());
    send(&mut p, Command::Play);
    events += render(&mut a, &mut buf, 40);
    assert!(p.snapshot().playing && p.snapshot().generation == 1);
    let ir = orb_engine::studio::convolution::synthetic(0, 0.15);
    let convolver = || Box::new(orb_engine::studio::convolution::Convolver::new(&ir).unwrap());
    let mut studio = Box::new(orb_engine::studio::Studio::new(convolver()));
    for slot in &mut studio.settings.synth_slots {
        slot.enabled = true;
        slot.gater.enabled = true;
        slot.steps[0].notes = [48, 55, 58, 62];
        slot.steps[0].gate_steps = 16;
    }
    studio.settings.sends = [0.3; 4];
    studio.settings.sampler_bus.dist = true;
    studio.settings.sampler_bus.delay = 0.3;
    studio.settings.sampler_bus.reverb_send = 0.2;
    studio.settings.sampler_bus.pan = -0.25;
    for (i, lane) in studio.settings.lanes.iter_mut().enumerate() {
        lane.mode = [
            orb_engine::studio::sampler::Mode::OneShot,
            orb_engine::studio::sampler::Mode::AutoCut,
            orb_engine::studio::sampler::Mode::Gate,
            orb_engine::studio::sampler::Mode::Loop,
        ][i % 4];
        lane.steps[0] = 100;
        lane.steps[3] = 80;
        lane.send = 0.2;
        lane.warp = i % 2 == 0;
        lane.warp_bpm = 110.0;
        lane.warp_markers.insert(0.5, 0.65, 0.0, 1.0).unwrap();
        studio.sampler.waves[i] = Some(Box::new(orb_engine::studio::audio_file::Wave {
            frames: (0..8000)
                .map(|n| {
                    let value = (n as f64 * std::f64::consts::TAU * 330.0 / 44100.0).sin() as f32;
                    [value * 0.03, value * -0.03]
                })
                .collect(),
        }));
    }
    let sound = Box::new(orb_engine::studio::AcidSound::prepare(&mut studio.settings.synth_slots[1]));
    send(&mut p, Command::Studio(studio));
    send(&mut p, Command::AcidSound { slot: 1, sound });
    send(&mut p, Command::Locate(0));
    events += render(&mut a, &mut buf, 32);
    for _ in 0..3 {
        send(&mut p, Command::StudioReverb(convolver()));
        events += render(&mut a, &mut buf, 1);
    }
    send(
        &mut p,
        Command::StudioWave {
            lane: 0,
            wave: None,
        },
    );
    send(&mut p, Command::StudioSettings(Box::default()));
    events += render(&mut a, &mut buf, 8);
    let mixer = |ctrl, value| Command::Param {
        device: Device::Mixer,
        ctrl,
        value,
    };
    let cmds = vec![
        Command::Tempo(150_000),
        Command::ClosedHatLevel(Some(48)),
        Command::Sidechain(orb_engine::sidechain::Config {
            enabled: true,
            ..orb_engine::sidechain::Config::default()
        }),
        Command::Shuffle(100),
        Command::Vintage(true),
        Command::LoopOn(true),
        Command::LoopStart(768),
        Command::LoopEnd(3 * 768),
        Command::Param {
            device: Device::Tb303_1,
            ctrl: 3,
            value: 20,
        },
        Command::Param {
            device: Device::Tr808,
            ctrl: 1,
            value: 2,
        },
        Command::Param {
            device: Device::Delay,
            ctrl: 3,
            value: 100,
        },
        mixer(7, 0),
        mixer(1, 1),
        Command::Master(90),
        Command::ChannelEnabled {
            channel: 2,
            on: false,
        },
        Command::DeviceData {
            device: Device::Tb303_2,
            payload: other.device_payload(Device::Tb303_2).into_boxed_slice(),
        },
        // the panel's device messages (task-055)
        Command::DeviceParam {
            device: Device::Tb303_1,
            ctrl: 4,
            value: 30,
        },
        Command::DeviceParam {
            device: Device::Pcf,
            ctrl: 1,
            value: 50,
        },
        Command::MixerGlobal { id: 0, value: 80 },
        Command::MixerGlobal { id: 2, value: 1 },
        Command::MixerChannel {
            channel: 1,
            field: 2,
            value: 20,
        },
        Command::PatternField {
            device: Device::Tr909,
            pattern: 0,
            field: 1,
            value: 8,
        },
        Command::PatternHeader {
            device: Device::Tb303_2,
            pattern: 1,
            header: [1, 12],
        },
        Command::Pattern {
            device: Device::Tr808,
            pattern: 0,
            bytes: vec![1u8; 194].into_boxed_slice(),
        },
        Command::StepField {
            device: Device::Tb303_1,
            pattern: 0,
            step: 2,
            field: 0,
            value: 7,
        },
        Command::Step {
            device: Device::Tr909,
            pattern: 0,
            step: 3,
            bytes: [2; 12],
        },
        Command::Locate(2 * 768),
    ];
    for c in cmds {
        send(&mut p, c);
        events += render(&mut a, &mut buf, 3);
    }
    // recording (task-057) in song mode over the two-bar loop above: knobs, switches and the
    // mixer recorded while playing, through two loop wraps (each merges), then record off
    // (merges and chases)
    send(&mut p, Command::SongMode(true));
    send(&mut p, Command::Record(true));
    events += render(&mut a, &mut buf, 1);
    assert!(p.snapshot().recording);
    let before = a.current().frame.seq.events(1).len();
    for k in 0..300u32 {
        let v = (k % 128) as u8;
        send(
            &mut p,
            Command::DeviceParam {
                device: Device::Tb303_1,
                ctrl: 2 + (k % 6) as u8,
                value: v,
            },
        );
        send(
            &mut p,
            Command::DeviceParam {
                device: Device::Tr909,
                ctrl: (k % 30) as u8,
                value: v % 4,
            },
        );
        send(
            &mut p,
            Command::MixerChannel {
                channel: (k % 4) as u8,
                field: 1 + (k % 4) as u8,
                value: v,
            },
        );
        events += render(&mut a, &mut buf, 1);
    }
    send(&mut p, Command::Record(false));
    events += render(&mut a, &mut buf, 1);
    assert!(!p.snapshot().recording);
    let seq = &a.current().frame.seq;
    assert!(seq.events(1).len() > before, "nothing was recorded");
    assert!((0..9).all(|t| seq.recorded(t).is_empty()));
    // the callback copied the recorded tracks for the UI (`Player::tracks`)
    let copy = p.tracks();
    assert!(copy.merges > 0);
    for t in 0..9 {
        assert_eq!(&copy.events[t], seq.events(t));
    }
    // the Mods menu's change on the playing song (task-056), twice: the second lets go of a
    // kit only the song held (its table and the samples its voices played), which would be
    // freed if the callback dropped it
    assert!(p.set_mod(kit(|x| x / 2)).is_ok());
    events += render(&mut a, &mut buf, 20);
    assert!(p.set_mod(kit(|x| x / 3)).is_ok());
    events += render(&mut a, &mut buf, 1);
    // the first kit is freed here, on the UI side; the voices that played it must not hold it
    // when the next renders retrigger them
    assert_eq!(p.collect_garbage(), 1);
    events += render(&mut a, &mut buf, 40);
    // the preview player (task-074): the startup sound over the playing song, then another one
    // replacing it (its box goes back), msg 57's stop, and one played to its end
    let short = Sample::from_audio(&[1000; 3000]);
    assert!(p.startup_sound(&samples()).is_ok());
    events += render(&mut a, &mut buf, 2);
    assert!(a.preview_position().is_some());
    assert!(p.startup_sound(&kit(|x| x / 2)).is_ok());
    events += render(&mut a, &mut buf, 2);
    assert_eq!(p.collect_garbage(), 1);
    send(&mut p, Command::PreviewStop);
    events += render(&mut a, &mut buf, 1);
    assert!(a.preview_position().is_none());
    send(
        &mut p,
        Command::Preview(Box::new(Preview::new(std::sync::Arc::new(short)))),
    );
    events += render(&mut a, &mut buf, 4);
    assert!(a.preview_position().is_none());
    // a song over the playing one: pending, then Play switches
    assert!(p.load(&other, Some(samples())).is_ok());
    events += render(&mut a, &mut buf, 3);
    assert!(p.snapshot().pending);
    send(&mut p, Command::Play);
    events += render(&mut a, &mut buf, 20);
    assert!(!p.snapshot().pending && p.snapshot().generation == 2);
    // pattern mode and back, stop, a song over the stopped one
    send(&mut p, Command::SongMode(false));
    events += render(&mut a, &mut buf, 20);
    send(&mut p, Command::SongMode(true));
    send(&mut p, Command::StopReset);
    events += render(&mut a, &mut buf, 3);
    assert!(p.load(&mix, Some(samples())).is_ok());
    send(&mut p, Command::Play);
    events += render(&mut a, &mut buf, 20);
    assert_eq!(p.snapshot().generation, 3);
    assert_eq!(events, 0, "the callback allocated or freed {events} times");
    // what it handed back (the last replaced song) is dropped here; the boxes of the data block
    // and the pattern went back while the commands were sent
    assert_eq!(p.collect_garbage(), 1);

    // the device paths: resampled to 48 kHz and direct, odd sizes, other formats and layouts
    let mut out = Output::new(a, 2, 48_000).unwrap();
    let mut f = vec![0f32; 2 * 3000];
    let n = armed(|| {
        for k in [1, 512, 3000, 7, 2048, 1000] {
            out.fill(&mut f[..2 * k]);
        }
    });
    assert_eq!(n, 0, "the resampled callback allocated or freed {n} times");
    // the resampler's error path
    assert!(out.inject_resampler_error());
    let n = armed(|| out.fill(&mut f[..2 * 512]));
    assert_eq!(
        n, 0,
        "the failing resampled callback allocated or freed {n} times"
    );
    let (mut p2, a2) = Player::new(tables(), Some(samples()));
    assert!(p2.load(&mix, Some(samples())).is_ok());
    send(&mut p2, Command::Play);
    let mut six = Output::new(a2, 6, 44_100).unwrap();
    let mut s = vec![0i16; 6 * 5000];
    let n = armed(|| {
        for k in [5000, 1, 4096, 333] {
            six.fill(&mut s[..6 * k]);
        }
    });
    assert_eq!(
        n, 0,
        "the six-channel callback allocated or freed {n} times"
    );
    let (_p3, a3) = Player::new(tables(), Some(samples()));
    let mut mono = Output::new(a3, 1, 22_050).unwrap();
    let mut u = vec![0u16; 4000];
    let n = armed(|| mono.fill(&mut u[..]));
    assert_eq!(n, 0, "the mono callback allocated or freed {n} times");
}

/// No lock type in the code the callback runs: the player's sources and the engine's.
#[test]
fn the_callback_crates_hold_no_lock() {
    let root = common::root();
    let mut bad = Vec::new();
    for dir in ["crates/orb-player/src", "crates/orb-engine/src"] {
        let mut stack = vec![root.join(dir)];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let name = p.file_name().unwrap().to_string_lossy();
                // the unit tests' shared logs are a Mutex, outside the render path
                if name == "tests.rs" || name == "test_cell.rs" {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                for w in [
                    "Mutex",
                    "RwLock",
                    "Condvar",
                    "Barrier",
                    "Once",
                    "mpsc",
                    "parking_lot",
                ] {
                    if text.contains(w) {
                        bad.push(format!("{}: {w}", p.display()));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn live_pad_gestures_are_allocation_free() {
    let (player, mut audio) = Player::new(tables(), None);
    let mut buffer = [0; 2 * CALL_FRAMES];
    assert_eq!(armed(|| {
        for mask in [0u16,1,2,4,8,16,32,64,128,0x7f00,0xffff,0] {
            player.performance_pads(mask, 0.25);
            audio.render_i16(&mut buffer);
        }
    }),0);
}

#[test]
fn pending_pad_launch_and_release_use_only_preallocated_audio_state() {
    use orb_player::PadGrid;

    let (mut player, mut audio) = Player::new(tables(), None);
    send(&mut player, Command::Play);
    send(&mut player, Command::Tempo(150000));
    let mut buffer = [0; 2 * CALL_FRAMES];
    audio.render_i16(&mut buffer);
    let mask = 0x7f80;
    let events = armed(|| {
        player.stage_pads(mask, mask, 0., PadGrid::Sixteenth, false);
        audio.render_i16(&mut buffer);
        let state = player.pad_status();
        assert_eq!((state.active, state.pending), (0, mask));
        player.stage_pads(0, 0, 0., PadGrid::Sixteenth, false);
        for _ in 0..(5_000 / CALL_FRAMES) {
            audio.render_i16(&mut buffer);
        }
        let state = player.pad_status();
        assert_eq!((state.active, state.pending), (mask, 0));
        for _ in 0..(5_000 / CALL_FRAMES) {
            audio.render_i16(&mut buffer);
        }
        let state = player.pad_status();
        assert_eq!((state.active, state.pending), (0, 0));
    });
    assert_eq!(events, 0);
}

#[test]
fn kick_return_sweeps_and_source_changes_allocate_nothing() {
    use orb_engine::studio::{Studio, convolution::Convolver, rumble::PRESETS};

    let mut studio = Studio::new(Box::new(Convolver::new(&[[0.0; 2]; 64]).unwrap()));
    let mut peak = 0.0_f32;
    let events = armed(|| {
        for block in 0..256 {
            studio.begin();
            let rumble = &mut studio.settings.rumble;
            rumble.enabled = block < 224;
            rumble.values = PRESETS[block / 32].1;
            rumble.source = (block / 16 % 3) as u8;
            rumble.sync = block % 2 == 0;
            studio.set_rumble_tempo(135.0 + (block % 26) as f32);
            if block % 32 == 0 {
                studio.kick_stem(0, &[0.5; 64]);
                studio.kick_stem(1, &[0.7; 64]);
            }
            let mut left = [0.0; 64];
            let mut right = left;
            studio.mix(&mut left, &mut right);
            for sample in left.into_iter().chain(right) {
                peak = peak.max(sample.abs());
            }
        }
    });
    assert!(peak > 0.0);
    assert_eq!(events, 0);
}

#[test]
fn recall_crosses_the_requested_bar_without_heap_activity_or_transport_reset() {
    use orb_engine::studio::{Studio,convolution::Convolver,Settings};
    let (mut player, mut audio)=Player::new(tables(),Some(samples()));
    send(&mut player,Command::Studio(Box::new(Studio::new(Box::new(Convolver::new(&[[0.;2];64]).unwrap())))));
    send(&mut player,Command::Tempo(158000));
    send(&mut player,Command::Play);
    let mut buf=[0;2*CALL_FRAMES];
    assert_eq!(render(&mut audio,&mut buf,1),0);
    let mut s=Box::<Settings>::default();
    s.filters[0]=750;
    let cmd=vec![Command::StudioSettings(s),Command::Pattern{device:orb_engine::song::Device::Tb303_1,pattern:0,bytes:{let mut p=vec![0;98];p[1]=16;p.into()}}];
    assert!(player.schedule_scene(768,cmd));
    for _ in 0..1000{
        let at=player.scene_tick();
        assert_eq!(render(&mut audio,&mut buf,1),0);
        let filter=audio.current().frame.studio.as_ref().unwrap().settings.filters[0];
        let now=player.scene_tick();
        if now>=768{
            assert!(at<768);
            assert_eq!(filter,750);
            assert_eq!(audio.current().frame.seq.globals.tempo,158000);
            assert!(audio.current().playing());
            assert!(player.collect_garbage()>=3);
            return
        }
        assert_eq!(filter,500);
    }
    panic!("clock did not reach bar two");
}

#[test]
fn cancel_scene_reaches_queued_and_armed_transactions_with_a_full_command_ring() {
    use orb_engine::studio::{Settings, Studio, convolution::Convolver};
    for already_armed in [false, true] {
        let (mut player, mut audio) = Player::new(tables(), None);
        let room = Convolver::new(&[[0.; 2]; 64]).unwrap();
        send(&mut player, Command::Studio(Box::new(Studio::new(Box::new(room)))));
        send(&mut player, Command::Play);
        let mut buf = [0; 2 * CALL_FRAMES];
        assert_eq!(render(&mut audio, &mut buf, 1), 0);
        let mut settings = Box::<Settings>::default();
        settings.filters[0] = 750;
        let bank = std::sync::Arc::downgrade(&settings.drum_patterns[0]);
        let due = player.scene_tick() + 96;
        assert!(player.schedule_scene(due, vec![Command::StudioSettings(settings)]));
        if already_armed {
            assert_eq!(render(&mut audio, &mut buf, 1), 0);
        }
        // An edit tries to replace the preview but the queue is already full.
        for _ in 0..orb_player::COMMANDS - usize::from(!already_armed) {
            send(&mut player, Command::Tempo(150_000));
        }
        assert!(!player.schedule_scene(due, vec![]));
        assert!(player.cancel_scene());
        assert_eq!(render(&mut audio, &mut buf, 16), 0);
        assert!(player.scene_tick() > due);
        let filter = audio.current().frame.studio.as_ref().unwrap().settings.filters[0];
        assert_eq!(filter, 500);
        assert!(bank.upgrade().is_some(), "retire storage on the UI thread");
        assert_eq!(player.collect_garbage(), 1);
        assert!(bank.upgrade().is_none());

        // Cancellation must never block the next intentional recall.
        let mut fresh = Box::<Settings>::default();
        fresh.filters[0] = 850;
        let due = player.scene_tick() + 24;
        assert!(player.schedule_scene(due, vec![Command::StudioSettings(fresh)]));
        assert_eq!(render(&mut audio, &mut buf, 4), 0);
        let filter = audio.current().frame.studio.as_ref().unwrap().settings.filters[0];
        assert_eq!(filter, 850);
    }
}

#[test]
fn cancel_scene_retires_every_queued_box_under_garbage_backpressure() {
    let (mut player, mut audio) = Player::new(tables(), None);
    let mut buf = [0; 2 * CALL_FRAMES];
    let count = 2 * orb_player::GARBAGE;
    for _ in 0..count {
        assert!(player.schedule_scene(0, vec![Command::ClosedHatLevel(Some(34))]));
    }
    assert!(player.cancel_scene());
    let mut retired = 0;
    for _ in 0..4 {
        assert_eq!(render(&mut audio, &mut buf, 2), 0);
        retired += player.collect_garbage();
    }
    assert_eq!(retired, count);
}

#[test]
fn studio_master_limiter_covers_preview_and_fx_on_native_and_resampled_devices() {
    use orb_engine::studio::{Studio, audio_file::Wave, convolution::Convolver, limiter::CEILING};
    use std::sync::Arc;

    for rate in [44_100, 48_000] {
        let (mut player, audio) = Player::new(tables(), None);
        let mut studio = Box::new(Studio::new(Box::new(Convolver::new(&[[0.0; 2]; 64]).unwrap())));
        studio.settings.sampler_bus.gain = 2.0;
        studio.settings.lanes[0].gain = 2.0;
        studio.sampler.replace(
            0,
            Some(Box::new(Wave {
                frames: (0..44_100)
                    .map(|i| {
                        let kick = if i % 240 < 120 { 1.0 } else { -1.0 };
                        [kick, kick * 0.25]
                    })
                    .collect(),
            })),
        );
        send(&mut player, Command::Studio(studio));
        send(&mut player, Command::StudioAudition(0));
        send(
            &mut player,
            Command::Preview(Box::new(Preview::new(Arc::new(Sample::from_audio(
                &[i16::MAX; 8192],
            ))))),
        );
        let mut output = Output::new(audio, 2, rate).unwrap();
        let mut buffer = [0.0f32; 2 * CALL_FRAMES];
        for mask in [0, 0, 0, 0x100, 0x400, 0x2000, 0x1000, 0x7f00] {
            player.performance_pads(mask, if mask == 0 { 0.0 } else { 0.4 });
            assert_eq!(armed(|| output.fill(&mut buffer)), 0);
            let peak = buffer.iter().fold(0.0f32, |p, &x| p.max(x.abs()));
            assert!(buffer.iter().all(|x| x.is_finite() && x.abs() <= CEILING));
            if mask == 0 {
                assert!(peak > 0.5, "unexpectedly quiet mix at {rate} Hz, peak {peak}");
                assert!(player.limiter_reduction_db() > 0.1);
                let meter = player.snapshot().studio_meters[6];
                assert!(!meter.clip && meter.hold <= CEILING);
            }
        }
        player.set_master_limiter(false);
        assert_eq!(armed(|| output.fill(&mut buffer)), 0);
        assert_eq!(player.limiter_reduction_db(), 0.0);
        player.set_master_limiter(true);
        assert_eq!(armed(|| output.fill(&mut buffer)), 0);
        assert!(buffer.iter().all(|x| x.abs() <= CEILING));
    }
}
