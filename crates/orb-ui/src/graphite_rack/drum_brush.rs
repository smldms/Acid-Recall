//! One stroke writes a fixed value across one visible drum lane in both rack layouts.
use super::{App, egui};
use egui::{Event, Id, Modifiers, PointerButton, Rect, Response, Ui};

#[derive(Clone, Copy)]
struct Stroke {
    button: PointerButton,
    value: u8,
    last: Option<usize>,
    lane: (u8, usize, usize, usize),
    grid: Rect,
    frame: u64,
}

pub(super) fn hint(row: usize, instrument: usize, value: u8) -> String {
    if row == 2 || instrument == 0 {
        return "Click or drag from an empty step to add hits. Start on a hit to erase.".into();
    }
    let kind = match value {
        1 => "Soft",
        2 => "Strong",
        3 => "Flam",
        4 => "Strong flam",
        _ => "Empty",
    };
    format!(
        "{kind} · Click or drag to add strong hits or erase lit steps.\nShift, Ctrl or right-click for soft hits · Alt for strong · Ctrl+Alt for flam."
    )
}

fn brush_value(current: u8, binary: Option<u8>, soft: bool, mods: Modifiers, flam: bool) -> u8 {
    if let Some(on) = binary {
        return if current == 0 { on } else { 0 };
    }
    if mods.ctrl && mods.alt {
        3
    } else if soft || mods.ctrl || mods.shift {
        1
    } else if mods.alt {
        2
    } else if current != 0 {
        0
    } else if flam {
        3
    } else {
        2
    }
}

impl App {
    pub(super) fn drum_brush(
        &mut self,
        ui: &Ui,
        row: usize,
        instrument: usize,
        page: usize,
        length: usize,
        buttons: &[Response; 16],
    ) {
        let id = Id::unique(("drum-brush", row));
        let frame = ui.ctx().cumulative_frame_nr();
        let base = page * 16;
        let active = &buttons[..length.saturating_sub(base).min(16)];
        let lane = (self.panel.rows[row].pattern, instrument, page, length);
        let Some(last) = active.last() else { return };
        let grid = active[0].rect.union(last.rect).intersect(ui.clip_rect());
        // A follow-page switch, MIDI selection, resize or rack scroll ends the stroke.
        let mut stroke = ui
            .data_mut(|d| d.remove_temp::<Option<Stroke>>(id).flatten())
            .filter(|s| s.lane == lane && s.grid == grid && frame.saturating_sub(s.frame) <= 1);
        if !grid.is_positive() || !ui.is_enabled() || !ui.input(|i| i.focused) {
            return;
        }
        let binary = if row == 2 {
            Some(1)
        } else if instrument == 0 {
            Some(2)
        } else {
            None
        };
        let flam = self.panel.toggle_on("tr909.flam_button");

        // A keyboard or accessibility click has no corresponding pointer events.
        if let Some(step) = active
            .iter()
            .position(|r| r.clicked() && !r.clicked_by(PointerButton::Primary))
        {
            let at = base + step;
            let value = brush_value(
                self.drum_step(row, instrument, at),
                binary,
                false,
                ui.input(|i| i.modifiers),
                flam,
            );
            self.panel.focus = row;
            self.drum_set_step(row, instrument, at, value);
        }
        if stroke.is_none() && !ui.input(|i| i.pointer.any_pressed()) {
            return;
        }

        // Process all motion reports in order. Even a fast reversal or a full
        // press/move/release in one frame must not drop hits or toggle them twice.
        let events = ui.input(|i| {
            i.events
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        Event::PointerButton { .. }
                            | Event::PointerMoved(_)
                            | Event::PointerGone
                            | Event::WindowFocused(false)
                    )
                })
                .cloned()
                .collect::<Vec<_>>()
        });
        for event in events {
            let (pos, press, up) = match event {
                Event::PointerButton {
                    pos,
                    button: button @ (PointerButton::Primary | PointerButton::Secondary),
                    pressed: true,
                    modifiers,
                } => {
                    stroke = None;
                    (pos, Some((button, modifiers)), false)
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    ..
                } if stroke.is_some_and(|s| s.button == button) => (pos, None, true),
                Event::PointerMoved(pos) if stroke.is_some() => (pos, None, false),
                Event::PointerGone | Event::WindowFocused(false) => {
                    stroke = None;
                    continue;
                }
                _ => continue,
            };
            // The final event of a fast horizontal sweep can already be past
            // the last pad. Finish at its edge, never in the inactive tail.
            let mut pos = pos;
            if stroke.as_ref().is_some_and(|s| s.last.is_some()) {
                pos.x = pos.x.clamp(grid.left(), grid.right());
            }
            if !grid.contains(pos) || ui.ctx().layer_id_at(pos) != Some(ui.layer_id()) {
                // Leaving the strip must not bridge across a different control.
                if let Some(s) = &mut stroke {
                    s.last = None;
                }
            } else if let Some(step) = active.iter().position(|r| r.interact_rect.contains(pos)) {
                if let Some((button, modifiers)) = press {
                    let current = self.drum_step(row, instrument, base + step);
                    let value = brush_value(
                        current,
                        binary,
                        button == PointerButton::Secondary,
                        modifiers,
                        flam,
                    );
                    self.panel.focus = row;
                    stroke = Some(Stroke {
                        button,
                        value,
                        last: None,
                        lane,
                        grid,
                        frame,
                    });
                }
                if let Some(s) = &mut stroke {
                    let from = s.last.replace(step).unwrap_or(step);
                    for i in from.min(step)..=from.max(step) {
                        if self.drum_step(row, instrument, base + i) != s.value {
                            self.drum_set_step(row, instrument, base + i, s.value);
                        }
                    }
                }
            }
            if up {
                stroke = None;
            }
        }
        if let Some(s) = stroke
            && ui.input(|i| i.pointer.button_down(s.button))
        {
            ui.data_mut(|d| d.insert_temp(id, Some(Stroke { frame, ..s })));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        graphite_rack::{HEIGHT, WIDTH},
        model::Panel,
    };
    use egui::{Context, Pos2, RawInput, vec2};

    fn frame(ctx: &Context, app: &mut App, fit: bool, events: Vec<Event>) {
        let size = if fit {
            vec2(1366., 768.)
        } else {
            vec2(WIDTH, HEIGHT)
        };
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                if fit {
                    app.live_surface(ui, screen);
                } else {
                    app.graphite_rack(ui, screen);
                }
            },
        );
        output.textures_delta.clear();
    }

    fn pos(ctx: &Context, row: usize, step: usize) -> Pos2 {
        let id = Id::unique(("graphite-button", (row, "drum-step", step)));
        ctx.read_response(id).unwrap().interact_rect.center()
    }

    fn mouse(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn one_pointer_click_wakes_each_tr_insert_in_fit_and_rack() {
        for fit in [true, false] {
            let ctx = Context::default();
            let mut app = App::new(Panel::new(), None);
            app.studio.modern = true;
            frame(&ctx, &mut app, fit, vec![]);
            for row in [2usize, 3] {
                for (i, fx) in ["dist", "pcf", "comp", "rev"].into_iter().enumerate() {
                    if fx == "rev" && fit {
                        continue;
                    }
                    let id = format!("mixer{}.{fx}", row + 1);
                    let widget = if fit {
                        Id::unique(("graphite-button", id.as_str()))
                    } else {
                        Id::unique(("graphite-button", (row, "route", i)))
                    };
                    let pos = ctx.read_response(widget).unwrap().interact_rect.center();
                    if fx == "rev" {
                        app.studio.settings.enabled = false;
                        app.studio.settings.sends[row] = 0.6;
                    } else {
                        app.panel.adopt(&format!("{fx}.on"), 0);
                        assert!(!app.panel.insert_active(&id));
                    }
                    for expected in [true, false] {
                        for pressed in [true, false] {
                            frame(&ctx, &mut app, fit, vec![mouse(pos, pressed)]);
                        }
                        if fx == "rev" {
                            assert!(app.studio.settings.enabled);
                            assert_eq!(app.studio.settings.sends[row], if expected { 0.6 } else { 0.0 });
                        } else {
                            assert_eq!(app.panel.insert_active(&id), expected, "{id} fit={fit}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn drag_fills_skipped_hits_and_erases_on_reverse_in_both_studio_layouts() {
        for fit in [true, false] {
            let ctx = Context::default();
            let mut app = App::new(Panel::new(), None);
            app.studio.modern = true;
            app.panel.transport.playing = true;
            frame(&ctx, &mut app, fit, vec![]);
            for row in [2, 3] {
                let p = |i| pos(&ctx, row, i);
                frame(&ctx, &mut app, fit, vec![mouse(p(2), true)]);
                assert_eq!(app.drum_step(row, 1, 2), if row == 2 { 1 } else { 2 });
                frame(
                    &ctx,
                    &mut app,
                    fit,
                    vec![Event::PointerMoved(p(13)), Event::PointerMoved(p(6))],
                );
                frame(&ctx, &mut app, fit, vec![mouse(p(6), false)]);
                for i in 0..16 {
                    let expected = if (2..=13).contains(&i) {
                        if row == 2 { 1 } else { 2 }
                    } else {
                        0
                    };
                    assert_eq!(
                        app.drum_step(row, 1, i),
                        expected,
                        "layout fit={fit}, row={row}, step={i}"
                    );
                }
                frame(
                    &ctx,
                    &mut app,
                    fit,
                    vec![
                        mouse(p(13), true),
                        Event::PointerMoved(p(2)),
                        mouse(p(2), false),
                    ],
                );
                assert!((0..16).all(|s| app.drum_step(row, 1, s) == 0));
                assert_eq!(app.panel.focus, row);
                assert!(app.panel.transport.playing);
            }
        }
    }

    #[test]
    fn one_click_erases_all_909_strengths_and_flam_while_modifiers_set_velocity() {
        let ctx = Context::default();
        let mut app = App::new(Panel::new(), None);
        frame(&ctx, &mut app, true, vec![]);
        let key = pos(&ctx, 3, 7);
        for value in 1..=4 {
            app.drum_set_step(3, 1, 7, value);
            frame(
                &ctx,
                &mut app,
                true,
                vec![mouse(key, true), mouse(key, false)],
            );
            assert_eq!(app.drum_step(3, 1, 7), 0);
        }
        for (modifiers, button, expected) in [
            (Modifiers::SHIFT, PointerButton::Primary, 1),
            (Modifiers::ALT, PointerButton::Primary, 2),
            (Modifiers::CTRL | Modifiers::ALT, PointerButton::Primary, 3),
            (Modifiers::NONE, PointerButton::Secondary, 1),
        ] {
            let press = |pressed| Event::PointerButton {
                pos: key,
                pressed,
                button,
                modifiers,
            };
            frame(&ctx, &mut app, true, vec![press(true), press(false)]);
            assert_eq!(app.drum_step(3, 1, 7), expected);
        }
        app.panel.press("tr909.flam_button", 0.);
        for expected in [0, 3, 0] {
            frame(
                &ctx,
                &mut app,
                true,
                vec![mouse(key, true), mouse(key, false)],
            );
            assert_eq!(app.drum_step(3, 1, 7), expected);
        }
        app.panel.select_instrument(false, 0);
        frame(
            &ctx,
            &mut app,
            true,
            vec![mouse(key, true), mouse(key, false)],
        );
        assert_eq!(app.drum_step(3, 0, 7), 2);
    }

    #[test]
    fn short_phrases_and_follow_page_switches_never_write_past_the_active_grid() {
        let ctx = Context::default();
        let mut app = App::new(Panel::new(), None);
        app.drum_set_length(2, 7);
        frame(&ctx, &mut app, true, vec![]);
        let p = |i| pos(&ctx, 2, i);
        frame(
            &ctx,
            &mut app,
            true,
            vec![mouse(p(0), true), mouse(p(11), false)],
        );
        assert!((0..16).all(|i| app.drum_step(2, 1, i) == u8::from(i < 7)));
        let other = pos(&ctx, 3, 3);
        frame(
            &ctx,
            &mut app,
            true,
            vec![
                mouse(p(2), true),
                Event::PointerMoved(other),
                mouse(other, false),
            ],
        );
        assert_eq!(app.drum_step(2, 1, 2), 0);
        assert_eq!(app.drum_step(3, 1, 3), 0);
        app.drum_set_length(2, 64);
        ctx.data_mut(|d| d.insert_temp(Id::unique(("drum-follow", 2_usize)), true));
        app.panel.playing_step808 = Some(40);
        frame(
            &ctx,
            &mut app,
            true,
            vec![mouse(p(2), true), Event::PointerMoved(p(5))],
        );
        app.panel.playing_step808 = Some(49);
        frame(&ctx, &mut app, true, vec![mouse(p(10), false)]);
        assert!((32..64).all(|s| app.drum_step(2, 1, s) == u8::from((34..=37).contains(&s))));
    }
}
