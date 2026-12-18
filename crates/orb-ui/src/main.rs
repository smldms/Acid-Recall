//! `OpenRB-338`: the panel window, wired to the real-time player (task-045). The binary has this
//! name (crate `orb-ui`) because the macOS Dock and Activity Monitor show the executable's name.
//!
//! ```text
//! ACID-RECALL [--graphics dx12|vulkan|auto] [SONG]
//! ```
//! `--help` shows these public options. The options below are for developers and screenshots
//! (task-137): hidden from `--help` and the usage text, but they all work (docs/building.md,
//! "OpenRB-338 developer options"):
//!
//! ```text
//! --demo  --size WxH  --ppp S  --browse open|save|export|mod  --about  --info
//! --screenshot OUT.png  --play
//! ```
//!
//! `-h` is `--help`; an argument `-psn_...` (Finder on old macOS) is ignored; a bad option prints
//! the usage and exits 2.
//!
//! With a song it opens that song, with the mod it names (looked up in the Mods folder of the
//! settings, `ORB_MOD_DIR`, or the default places of `orb render`); without one the panel starts on
//! a new empty song. The menu bar (task-047, docs/ui_spec.md section 18) opens, saves and exports
//! songs, chooses the mod and sets the Vintage flag and the keyboard mode. The drum machines play
//! the built-in kit "Standard ReBirth", the standard mod orb embeds (`assets/Standard.rbm`), or
//! the song's mod laid over it. `--demo`
//! starts the panel in a lively state with no player (a picture). The window starts maximized;
//! `--size` opens it, not maximized, with that inner size of the panel in points (624x510 is
//! the native size; the window is as high as the menu bar more, for screenshots), `--ppp`
//! overrides the pixel density. `--screenshot` saves the window to a PNG after a few frames and
//! quits. Ctrl/Cmd+O opens the in-app file browser (task-046) to open a song, Ctrl/Cmd+S saves;
//! `--about` starts with the About window open (for screenshots, task-115), `--info` with File >
//! Info's Song Information window (task-117). `--play` presses Play once the song is open (CPU
//! measurements, task-153).
//! `--browse MODE` starts with the browser open for a mode. The browser's folders are kept in the
//! settings file (`ACID-RECALL-V2/ui.toml` in the configuration folder, or `$ORB_UI_CONFIG`).

// The Windows release build is a GUI-subsystem program: no console window opens behind the
// panel (task-111). `orb` is not affected (this attribute is in the UI binary only). A debug
// build keeps the console, for `dbg!` and panics.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use orb_engine::tables::Tables;
use orb_ui::app::{App, Shot};
use orb_ui::browser::Mode;
use orb_ui::layout::{PANEL_H, PANEL_W};
use orb_ui::link::Link;
use orb_ui::menu::MENU_H;
use orb_ui::model::Panel;
use orb_ui::session;
use orb_ui::settings::Settings;

mod graphics;

/// Public launch options; screenshot and developer options remain hidden.
const USAGE: &str = "usage: ACID-RECALL [--graphics dx12|vulkan|auto] [SONG]\n\
                     SONG is a ReBirth song (.rbs) or an Acid Recall project (.recall; legacy .orb338)\n\
                     Windows defaults to DX12. --graphics overrides WGPU_BACKEND.";

/// The command line, parsed.
#[derive(Debug, PartialEq)]
struct Args {
    graphics: Option<graphics::Backend>,
    studio_view: Option<String>,
    demo: bool,
    about: bool,
    info: bool,
    /// `--play`: press Play once the song is open (CPU measurements, task-153).
    play: bool,
    size: [f32; 2],
    sized: bool,
    ppp: Option<f32>,
    shot: Option<PathBuf>,
    song: Option<PathBuf>,
    browse: Option<Mode>,
    debug_panic: Option<DebugPanic>,
}

/// Where `--debug-panic` panics on purpose (task-157): tests of the crash hook.
#[derive(Debug, PartialEq, Clone, Copy)]
enum DebugPanic {
    /// On the main thread at the start, before any window (runs with no display).
    Start,
    /// On the main thread, once the window is up.
    Window,
    /// On another thread, half a second after the window is up.
    Thread,
}

/// What the command line asks instead of running the app.
#[derive(Debug, PartialEq)]
enum Exit {
    /// `--help`: print the usage, exit 0.
    Help,
    /// A bad option or value: print the usage, exit 2.
    Bad,
}

/// Parses the arguments after the program name. `-psn_...` (Finder on old macOS) is ignored.
fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, Exit> {
    let mut r = Args {
        graphics: None,
        studio_view: None,
        demo: false,
        about: false,
        info: false,
        play: false,
        size: [PANEL_W, PANEL_H],
        sized: false,
        ppp: None,
        shot: None,
        song: None,
        browse: None,
        debug_panic: None,
    };
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => return Err(Exit::Help),
            "--demo" => r.demo = true,
            "--about" => r.about = true,
            "--info" => r.info = true,
            "--play" => r.play = true,
            "--graphics" => {
                r.graphics = Some(
                    args.next()
                        .as_deref()
                        .and_then(graphics::Backend::parse)
                        .ok_or(Exit::Bad)?,
                );
            }
            "--studio-view" => {
                r.studio_view = Some(match args.next().as_deref() {
                    Some("sampler") => "sampler".into(),
                    Some("space") => "space".into(),
                    Some("warp") => "warp".into(),
                    Some("audio") => "audio".into(),
                    Some("performance") => "performance".into(),
                    Some("trial") => "trial".into(),
                    Some("synth") => "synth".into(),
                    Some("chord") => "chord".into(),
                    _ => return Err(Exit::Bad),
                });
            }
            "--debug-panic" => r.debug_panic = Some(DebugPanic::Start),
            "--debug-panic-window" => r.debug_panic = Some(DebugPanic::Window),
            "--debug-panic-thread" => r.debug_panic = Some(DebugPanic::Thread),
            "--size" => {
                let v = args.next().ok_or(Exit::Bad)?;
                let (w, h) = v.split_once('x').ok_or(Exit::Bad)?;
                r.size = [
                    w.parse().map_err(|_| Exit::Bad)?,
                    h.parse().map_err(|_| Exit::Bad)?,
                ];
                r.sized = true;
            }
            "--ppp" => r.ppp = Some(args.next().and_then(|v| v.parse().ok()).ok_or(Exit::Bad)?),
            "--screenshot" => r.shot = Some(args.next().ok_or(Exit::Bad)?.into()),
            "--browse" => {
                r.browse = Some(match args.next().as_deref() {
                    Some("open") => Mode::OpenSong,
                    Some("save") => Mode::SaveSong,
                    Some("export") => Mode::Export,
                    Some("mod") => Mode::ChooseMod,
                    _ => return Err(Exit::Bad),
                })
            }
            s if s.starts_with("-psn_") => {}
            s if !s.starts_with('-') && r.song.is_none() => r.song = Some(s.into()),
            _ => return Err(Exit::Bad),
        }
    }
    Ok(r)
}

fn usage(e: Exit) -> ! {
    match e {
        Exit::Help => {
            println!("{USAGE}");
            std::process::exit(0);
        }
        Exit::Bad => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}
/// Gives a GUI-subsystem process the console of the program that started it (task-111).
///
/// Such a process has no console, so `eprintln!` (the usage text, a song that does not open, the
/// audio error) goes nowhere. When it is started from `cmd` or PowerShell, this attaches to that
/// console and points the standard output and error at it, unless they were redirected (a file
/// or a pipe stays as it is). Started from the Start menu or Explorer there is no parent
/// console and nothing happens. What stays lost: `cmd` does not wait for a GUI program, so the
/// prompt comes back at once and the text appears over it; `start /wait OpenRB-338.exe` waits.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    use std::fs::OpenOptions;
    use std::os::windows::io::IntoRawHandle;

    type Handle = *mut core::ffi::c_void;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn GetStdHandle(std_handle: u32) -> Handle;
        fn SetStdHandle(std_handle: u32, handle: Handle) -> i32;
    }
    // SAFETY: plain Win32 calls; the handle given to SetStdHandle is leaked on purpose, it must
    // live as long as the process.
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for id in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let h = GetStdHandle(id);
            // none (null) or invalid (-1): not redirected, so use the console
            if (h.is_null() || h as isize == -1)
                && let Ok(f) = OpenOptions::new().write(true).open("CONOUT$")
            {
                SetStdHandle(id, f.into_raw_handle());
            }
        }
    }
}

fn main() -> eframe::Result {
    #[cfg(all(windows, not(debug_assertions)))]
    attach_parent_console();
    // before anything that can panic: a panic writes a crash log and shows a box (task-157)
    orb_ui::crash::install(concat!(
        env!("CARGO_PKG_VERSION"),
        " / ",
        env!("ORB_UI_VERSION")
    ));
    let Args {
        graphics,
        studio_view,
        demo,
        about,
        info,
        play,
        size,
        sized,
        ppp,
        shot,
        song,
        browse,
        debug_panic,
    } = parse_args(std::env::args().skip(1)).unwrap_or_else(|e| usage(e));
    if debug_panic == Some(DebugPanic::Start) {
        panic!("--debug-panic: a deliberate panic");
    }

    let panel = if demo { Panel::demo() } else { Panel::new() };
    let settings = Settings::load();
    let mut link = None;
    let mut app_samples = None;
    let mut startup = None;
    // errors of the start, shown in the message box once the app is up (task-130)
    let mut start_errors: Vec<String> = Vec::new();
    // keeps the audio stream alive for the whole run
    let mut audio_session = None;
    let mut audio_health = None;
    if !demo {
        let samples = Some(rbm::standard::builtin_samples());
        app_samples = samples.clone();
        let (l, audio) = Link::new(Arc::new(Tables::new()), samples.clone());
        // The song named on the command line is opened by the app (with its mod).
        if let Some(path) = &song
            && !orb_ui::studio::project::is_project_path(path)
        {
            match session::open_song(path) {
                Ok(o) => startup = Some((path.clone(), o)),
                // the app starts on the new song, with the error in its message box
                Err(e) => {
                    eprintln!("OpenRB-338: {e}");
                    start_errors.push(e);
                }
            }
        }
        let mut session = orb_player::output::Session::new(audio);
        // Still project captures load the real editor and song without opening
        // a device on headless workers. Interactive use and --play keep audio.
        let still_project = shot.is_some() && !play
            && song.as_deref().is_some_and(orb_ui::studio::project::is_project_path);
        if !still_project && let Err(e) = session.apply(&settings.audio) {
            start_errors.push(format!("Saved audio output: {e}"));
            if settings.audio != orb_player::output::Config::default()
                && let Err(fallback) = session.apply(&orb_player::output::Config::default())
            {
                start_errors.push(format!(
                    "Default audio output: {fallback}. Open Options > Preferences / Audio to retry."
                ));
            }
        }
        audio_health = session.stream().map(|s| s.health());
        audio_session = Some(session);
        link = Some(l);
    }

    // The window starts maximized; an explicit --size opens at that size instead.
    let viewport = egui::ViewportBuilder::default()
        .with_title(orb_ui::about::NAME)
        .with_app_id("OpenRB-338")
        .with_icon(Arc::new(orb_ui::art::app_icon(256)))
        // the menu bar is above the panel
        .with_inner_size([size[0], size[1] + MENU_H])
        // Keep native rack controls readable when the window is restored from maximized.
        .with_min_inner_size([860.0, 470.0 + MENU_H])
        .with_maximized(!sized);
    let options = eframe::NativeOptions {
        viewport,
        wgpu_options: graphics::configuration(graphics),
        ..Default::default()
    };
    eframe::run_native(
        orb_ui::about::NAME,
        options,
        Box::new(move |cc| {
            // always dark, whatever the system theme (task-127; `App::show` keeps it)
            cc.egui_ctx.set_theme(egui::ThemePreference::Dark);
            // ORB_GPU_INFO=1 prints the adapter wgpu chose (scripts/appimage-smoke.sh)
            if std::env::var_os("ORB_GPU_INFO").is_some_and(|v| v == "1")
                && let Some(rs) = &cc.wgpu_render_state
            {
                let i = rs.adapter.get_info();
                eprintln!("gpu: {:?} {:?} {}", i.backend, i.device_type, i.name);
            }
            if let Some(ppp) = ppp {
                cc.egui_ctx.set_pixels_per_point(ppp);
            }
            match debug_panic {
                Some(DebugPanic::Window) => panic!("--debug-panic-window: a deliberate panic"),
                Some(DebugPanic::Thread) => {
                    std::thread::Builder::new()
                        .name("debug-panic".into())
                        .spawn(|| {
                            std::thread::sleep(std::time::Duration::from_millis(500));
                            panic!("--debug-panic-thread: a deliberate panic");
                        })
                        .expect("spawn the debug thread");
                }
                Some(DebugPanic::Start) | None => {}
            }
            let shot = shot.map(Shot::new);
            let mut app = match link {
                Some(l) => App::with_link(panel, l, shot),
                None => App::new(panel, shot),
            };
            app.samples = app_samples;
            app.audio_health = audio_health;
            app.audio_session = audio_session;
            app.menu = true;
            app.studio.modern = true;
            app.set_master_limiter(true);
            if demo {
                let frames = (0..88200)
                    .map(|i| {
                        let t = i as f32 / 44100.0;
                        let envelope = (t * 5.0).sin().abs();
                        let value = (t * 900.0).sin() * envelope * 0.5;
                        [value, value]
                    })
                    .collect();
                app.studio.waves[0] =
                    Some(Arc::new(orb_engine::studio::audio_file::Wave { frames }));
                app.studio.names[0] = "Demo waveform".into();
                app.panel.sampler_playheads[0] = Some(orb_engine::studio::sampler::Playhead {
                    source: 0.4,
                    musical: 0.4,
                });
                for step in [0, 4, 8, 12] {
                    app.studio.settings.lanes[0].steps[step] = 100;
                }
            }
            app.enable_logo_anim();
            app.settings = settings;
            // the song (or the new empty song) and its mod's startup sound; nothing in the demo,
            // which has no player
            // (the errors of the start are one box)
            app.action(|app| {
                if !demo {
                    app.start(startup);
                }
                if let Some(path) = &song
                    && orb_ui::studio::project::is_project_path(path)
                {
                    app.open_now(path);
                }
                for e in start_errors {
                    app.fail(e);
                }
            });
            if let Some(view) = studio_view {
                if view=="performance" { app.set_performance(true); }
                if matches!(view.as_str(), "synth" | "chord") {
                    app.studio.settings.synth_slots[1].enabled = true;
                    if demo && view == "synth" {
                        app.studio.settings.synth_slots[1].select_factory_preset(
                            orb_engine::studio::acid_presets::EXPERIMENTAL_START,
                        );
                    }
                    let editor = if view == "synth" { "graphite-edit" } else { "acid-chord-editor" };
                    cc.egui_ctx.data_mut(|d| d.insert_temp(egui::Id::unique(editor), Some(1_usize)));
                }
                if view == "trial" && demo {
                    for (machine, length) in [(0, 32), (1, 64)] {
                        let pattern = app.panel.rows[machine + 2].pattern as usize;
                        let bank = Arc::make_mut(&mut app.studio.settings.drum_patterns[machine]);
                        bank.patterns[pattern].length = length;
                        for step in (0..48).step_by(4) {
                            bank.patterns[pattern].steps[step][1] = 1;
                        }
                    }
                    app.panel.synth[0].patterns[0][2].accent = true;
                    app.panel.synth[0].patterns[0][2].slide = true;
                }
                app.audio_preferences.open = view == "audio";
                app.audio_preferences.draft = app.settings.audio.clone();
                app.studio.sampler_open = view == "sampler";
                app.studio.reverb_open = view == "space";
                if view == "warp" {
                    app.studio.warp_editor = Some(0);
                    if demo {
                        let lane = &mut app.studio.settings.lanes[0];
                        lane.warp = true;
                        lane.warp_grid = true;
                        app.panel.sampler_playheads[0].as_mut().unwrap().musical = 0.5;
                        let _ = lane.warp_markers.insert(0.5, 0.625, 0.0, 1.0);
                    }
                }
            }
            if let Some(mode) = browse {
                app.open_browser(mode);
            }
            if about {
                app.show_about();
            }
            if info {
                app.show_info();
            }
            if play {
                app.panel.press("transport.play", 0.0);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(a: &[&str]) -> Result<Args, Exit> {
        parse_args(a.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_arguments_is_the_new_song() {
        let a = parse(&[]).unwrap();
        assert_eq!(a.song, None);
        assert!(!a.demo && !a.about && !a.info && !a.sized && !a.play);
        assert_eq!(a.size, [PANEL_W, PANEL_H]);
    }

    #[test]
    fn help_is_exit_0_and_a_bad_option_is_exit_2() {
        assert_eq!(parse(&["--help"]), Err(Exit::Help));
        assert_eq!(parse(&["-h"]), Err(Exit::Help));
        assert_eq!(parse(&["song.rbs", "--help"]), Err(Exit::Help));
        for bad in [
            &["--nope"][..],
            &["-x"],
            &["--size"],
            &["--size", "10"],
            &["--size", "axb"],
            &["--ppp", "x"],
            &["--screenshot"],
            &["--browse", "other"],
            &["a.rbs", "b.rbs"],
        ] {
            assert_eq!(parse(bad), Err(Exit::Bad), "{bad:?}");
        }
    }

    #[test]
    fn the_hidden_options_still_parse() {
        let a = parse(&[
            "--demo",
            "--size",
            "300x200",
            "--ppp",
            "2",
            "--browse",
            "export",
            "--about",
            "--info",
            "--screenshot",
            "out.png",
            "--play",
        ])
        .unwrap();
        assert!(a.demo && a.about && a.info && a.sized && a.play);
        assert_eq!(a.size, [300.0, 200.0]);
        assert_eq!(a.ppp, Some(2.0));
        assert_eq!(a.browse, Some(Mode::Export));
        assert_eq!(a.shot, Some("out.png".into()));
    }

    #[test]
    fn the_song_is_a_path_with_spaces_and_psn_is_ignored() {
        let a = parse(&["-psn_0_12345", "/my songs/a b.rbs"]).unwrap();
        assert_eq!(a.song, Some("/my songs/a b.rbs".into()));
        let a = parse(&["-psn_0_12345"]).unwrap();
        assert_eq!(a.song, None);
    }

    #[test]
    fn the_usage_shows_the_song_and_graphics_choice() {
        assert!(USAGE.contains("[SONG]"));
        assert!(USAGE.contains("--graphics dx12|vulkan|auto"));
        for hidden in [
            "--demo",
            "--size",
            "--ppp",
            "--browse",
            "--screenshot",
            "--about",
            "--info",
            "--play",
        ] {
            assert!(!USAGE.contains(hidden), "{hidden}");
        }
    }

    #[test]
    fn graphics_selection_parses_and_rejects_missing_or_unknown_values() {
        assert_eq!(parse(&[]).unwrap().graphics, None);
        for (value, expected) in [
            ("dx12", graphics::Backend::Dx12),
            ("DX12", graphics::Backend::Dx12),
            ("vulkan", graphics::Backend::Vulkan),
            ("auto", graphics::Backend::Auto),
        ] {
            let args = parse(&["--graphics", value, "my song.recall"]).unwrap();
            assert_eq!(args.graphics, Some(expected));
            assert_eq!(args.song, Some("my song.recall".into()));
        }
        for bad in [&["--graphics"][..], &["--graphics", "unknown"]] {
            assert_eq!(parse(bad), Err(Exit::Bad));
        }
    }
}
