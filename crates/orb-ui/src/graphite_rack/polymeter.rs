//! Only the selected pattern changes length. Shortening never clears its hidden notes.
use super::{ACID, App, DIM, INK, Rack, Rect, Ui, Vec2, accent_button, button, egui};

/// The UI font has no dropdown glyph. Draw an indicator without shrinking the hit target.
pub(super) fn length_button(
    ui: &mut Ui,
    rack: Rack,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    count: usize,
) -> egui::Response {
    let response = button(ui, rack, rect, id, &format!("LEN {count}   "), count < 16);
    let r = (rect.width() * 0.057).clamp(2.0, 3.5);
    let c = rect.right_center() - Vec2::new(2.6 * r, 0.0);
    let color = if count < 16 {
        egui::Color32::BLACK
    } else {
        INK
    };
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            c + Vec2::new(-r, -0.5 * r),
            c + Vec2::new(r, -0.5 * r),
            c + Vec2::new(0.0, 0.8 * r),
        ],
        color,
        egui::Stroke::NONE,
    ));
    response
}

/// All sixteen native lengths are one click away in the space used for extended pages.
impl App {
    pub(super) fn rack_short_lengths(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        y: f32,
        count: usize,
    ) {
        let color = self.machine_colors(row).0;
        rack.text(ui, 30.0, y + 161.0, 10.0, "POLYMETER   /   STEPS", color);
        for n in 1..=16usize {
            let x = 28.0 + ((n - 1) % 8) as f32 * 22.5;
            let top = y + 174.0 + ((n - 1) / 8) as f32 * 26.0;
            if accent_button(
                ui,
                rack,
                rack.rect(x, top, 20.0, 22.0),
                (row, "short-length", n),
                &n.to_string(),
                count == n,
                color,
            )
            .on_hover_text(format!("Loop length: {n} steps. Hidden hits stay stored."))
            .clicked()
            {
                self.drum_set_length(row, n);
            }
        }
        let length = self.drum_length(row);
        // 16 sixteenths per bar. Divide by the common power of two.
        let bars = length >> length.trailing_zeros().min(4);
        let suffix = if bars == 1 { "BAR" } else { "BARS" };
        rack.text(
            ui,
            30.0,
            y + 235.0,
            9.0,
            &format!("REALIGNS WITH 16 IN {bars} {suffix}"),
            DIM,
        );
    }

    /// The popup is also available on page 2–4, without first stepping down to 16.
    pub(super) fn step_length_menu(
        &mut self,
        ui: &mut Ui,
        row: usize,
        count: usize,
        synth: bool,
    ) -> Option<usize> {
        ui.strong("POLYMETER  /  STEPS");
        let extra = if synth {
            3
        } else if row >= 2 {
            2
        } else {
            0
        };
        let rack = Rack {
            origin: ui.cursor().min,
            scale: 1.0,
        };
        let mut picked = None;
        egui::Grid::new(("pattern-lengths", row))
            .num_columns(4)
            .spacing(Vec2::splat(4.0))
            .show(ui, |ui| {
                for n in (1..=16usize).chain([32, 64, 128].into_iter().take(extra)) {
                    let (_, rect) = ui.allocate_space(Vec2::new(40.0, 25.0));
                    if accent_button(
                        ui,
                        rack,
                        rect,
                        (row, "loop-length", n),
                        &n.to_string(),
                        count == n,
                        ACID,
                    )
                    .clicked()
                    {
                        picked = Some(n);
                    }
                    if n <= 16 && n % 4 == 0 {
                        ui.end_row();
                    }
                }
            });
        if let Some(n) = picked {
            if synth {
                use orb_engine::studio::acid_synth::PhraseLength;
                self.studio.settings.synth_slots[row].set_length(PhraseLength::Steps(n as u16));
                self.studio.changed();
                self.doc.modified = true;
            } else if row < 2 {
                self.panel.set_pattern_length(row, n as u8);
            } else {
                self.drum_set_length(row, n);
            }
            ui.close();
        }
        picked
    }
}

#[test]
fn polymeter_short_and_extended_lengths_are_reachable_in_fit_and_rack() {
    use crate::model::Panel;
    use egui::{Context, Event, Id, Pos2, Rect, vec2};

    for fit in [true, false] {
        let ctx = Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut app = App::new(Panel::new(), None);
        app.studio.modern = true;
        app.panel.transport.playing = true;
        app.panel.transport.position = 123;
        let size = if fit {
            vec2(1024.0, 768.0)
        } else {
            vec2(super::WIDTH, super::HEIGHT)
        };
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let frame = |app: &mut App, events| {
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                if fit {
                    app.live_surface(ui, screen);
                } else {
                    app.graphite_rack(ui, screen);
                }
            });
            out.textures_delta.clear();
        };
        let click = |app: &mut App, id| {
            frame(app, vec![]);
            frame(app, vec![]);
            let response = ctx.read_response(id).expect("length selector");
            assert!(screen.contains_rect(response.rect));
            let pos = response.interact_rect.center();
            for pressed in [true, false] {
                frame(
                    app,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
        };
        for (row, n) in [(2usize, 11usize), (3, 7), (2, 64), (3, 32), (2, 9), (3, 6)] {
            if !fit && n <= 16 && app.drum_length(row) <= 16 {
                click(
                    &mut app,
                    Id::unique(("graphite-button", (row, "short-length", n))),
                );
            } else {
                let menu = if fit {
                    Id::unique(("graphite-button", ("fit-page", row)))
                } else {
                    Id::unique(("graphite-button", (row, "drum-length")))
                };
                click(&mut app, menu);
                click(
                    &mut app,
                    Id::unique(("graphite-button", (row, "loop-length", n))),
                );
            }
            assert_eq!(app.drum_length(row), n, "fit {fit}, row {row}");
        }
        assert_eq!((app.drum_length(2), app.drum_length(3)), (9, 6));
        assert_eq!(app.panel.transport.position, 123);
        assert!(app.panel.transport.playing && app.doc.modified);
    }
}
