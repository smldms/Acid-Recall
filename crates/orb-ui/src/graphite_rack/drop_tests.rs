use super::*;
use crate::model::Panel;
use egui::{Context, Event, RawInput, vec2};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug)]
struct File(PathBuf);
impl egui::DroppedFile for File {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        unreachable!("native imports use the worker and the path")
    }
}

fn deliver(path: &Path) {
    for fit in [true, false] {
        let ctx = Context::default();
        let mut app = App::new(Panel::new(), None);
        app.studio.modern = true;
        app.studio.context = ctx.clone();
        let size = if fit {
            vec2(1366., 768.)
        } else {
            vec2(WIDTH, HEIGHT)
        };
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let frame = |app: &mut App, pointer: Option<Pos2>| {
            let input = RawInput {
                screen_rect: Some(screen),
                events: pointer.into_iter().map(Event::PointerMoved).collect(),
                dropped_files: pointer
                    .into_iter()
                    .map(|_| Arc::new(File(path.to_owned())) as egui::DroppedFileHandle)
                    .collect(),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                if fit {
                    app.live_surface(ui, screen);
                } else {
                    app.graphite_rack(ui, screen);
                }
            });
            output.textures_delta.clear();
        };
        frame(&mut app, None);
        for (row, column) in [(2usize, 3usize), (3, 11)] {
            let id = egui::Id::unique(("graphite-button", (row, "instrument", column)));
            let pos = ctx.read_response(id).unwrap().interact_rect.center();
            frame(&mut app, Some(pos));
            let started = std::time::Instant::now();
            while app.studio.busy() && started.elapsed().as_secs() < 5 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.studio_receive();
            }
            assert!(app.studio.notice.is_none(), "{:?}", app.studio.notice);
            let kit = &app.studio.settings.kits[row - 2];
            assert_eq!(
                kit.lanes[column].source,
                orb_engine::studio::kit::USER,
                "fit={fit} row={row} column={column}"
            );
            assert!(kit.lanes[column].sample.as_ref().unwrap().frames() > 0);
            assert_eq!(kit.lanes.iter().filter(|l| l.sample.is_some()).count(), 1);
            assert!(app.doc.modified && app.studio.content);
        }
    }
}

#[test]
fn external_drops_load_only_the_hovered_track_on_both_drum_machines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Fût d’acier.WAV");
    let wav = orb_engine::frame::export::wav_bytes(&[0, 0, 500, 500, -70, -70, 0, 0]);
    std::fs::write(&path, wav).unwrap();
    deliver(&path);
    if let Some(mp3) = std::env::var_os("ORB_TR_DROP_MP3") {
        deliver(&PathBuf::from(mp3));
    }
}
