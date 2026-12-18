//! Live gestures do not belong in the song, macro banks or undo history.
use crate::{app::App, midi::MidiMenu};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use orb_player::PadGrid;
use std::time::Duration;

const GRIDS: [(PadGrid, &str); 5] = [
    (PadGrid::Off, "Q OFF"),
    (PadGrid::Sixteenth, "Q 1/16"),
    (PadGrid::Eighth, "Q 1/8"),
    (PadGrid::Beat, "Q 1/4"),
    (PadGrid::Bar, "Q BAR"),
];

// Preserve the historic four MIDI addresses. Master SILENCE has a separate,
// protected control, deliberately outside the quantised roll strip.
const ROLLS: [&str; 4] = ["1/4", "1/8", "1/16", "1/32"];
const ACTIONS: [usize; 5] = [0, 1, 2, 3, 15];
const GREEN: Color32 = Color32::from_rgb(190, 215, 126);
const WHITE: Color32 = Color32::from_rgb(232, 234, 231);
const DARK: Color32 = Color32::from_rgb(29, 31, 32);
const BORDER: Color32 = Color32::from_rgb(61, 65, 64);
const AMBER: Color32 = Color32::from_rgb(245, 185, 90);
const KILL: u16 = 1 << 15;
const HOLD_SECONDS: f64 = 0.600;
const LOST_RELEASE_SECONDS: f64 = 4.0;

#[derive(Default)]
pub(crate) struct Pads {
    latch: bool,
    active: u16,
    strikes: u16,
    sounding: u16,
    pending: u16,
    grid: PadGrid,
    reset: u32,
    midi: u16,
    pointer: u16,
    touch: [Option<(u64, u64)>; 16],
    silence_midi: bool,
    armed: Option<f64>,
    inhibited: bool,
    now: f64,
    visible: bool,
    crush: f32,
}

impl Pads {
    fn touch_mask(&self) -> u16 {
        self.touch
            .iter()
            .enumerate()
            .fold(0, |mask, (k, p)| mask | (u16::from(p.is_some()) << k))
    }
    fn down(&self) -> u16 {
        self.midi | self.pointer | self.touch_mask()
    }
    fn edges(&mut self, before: u16) {
        let after = self.down();
        let pressed = after & !before;
        if !self.latch {
            self.active &= after | KILL;
        }
        for k in 0..ROLLS.len() {
            let bit = 1 << k;
            if pressed & bit == 0 {
                continue;
            }
            let release = self.latch && self.active & bit != 0;
            self.active &= KILL;
            self.strikes = 0;
            if !release {
                self.active |= bit;
                self.strikes |= bit;
            }
        }
        if after & KILL == 0 {
            self.armed = None;
            self.active &= !KILL;
            self.inhibited = false;
        } else if pressed & KILL != 0 && !self.inhibited {
            self.armed = Some(self.now);
        }
    }
    fn clear(&mut self) {
        self.active = 0;
        self.strikes = 0;
        self.sounding = 0;
        self.pending = 0;
        self.armed = None;
        // Require release after an emergency, even if a controller repeats Note On.
        self.inhibited = self.down() & KILL != 0;
    }
    fn protect(&mut self, now: f64) {
        if let Some(start) = self.armed {
            if now - self.now > 0.25 || now < start || now - start > LOST_RELEASE_SECONDS {
                self.armed = None;
                self.active &= !KILL;
                self.inhibited = true;
            } else if now - start >= HOLD_SECONDS {
                self.active |= KILL;
            }
        }
        self.now = now;
    }
}

fn label(ui: &Ui, r: Rect, name: &str, size: f32, color: Color32) {
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(size),
        color,
    );
}
fn motif(ui: &Ui, k: usize, r: Rect, color: Color32) {
    let count = 2 << k;
    let w = (r.width() * 0.6).min(76.);
    let h = (r.height() * 0.23).clamp(7., 27.);
    for i in 0..count {
        let x = r.center().x + ((i as f32 + 0.5) / count as f32 - 0.5) * w;
        ui.painter().line_segment(
            [
                pos2(x, r.center().y - h * 0.5),
                pos2(x, r.center().y + h * 0.5),
            ],
            Stroke::new((w * 0.5 / count as f32).clamp(1.0, 6.0), color),
        );
    }
}

fn header_button(ui: &Ui, r: Rect, name: &str, selected: bool) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("pads-header", name)), Sense::click());
    ui.painter()
        .rect_filled(r, 3.0, if selected { GREEN } else { BORDER });
    label(
        ui,
        r,
        name,
        (r.width() / 5.5).clamp(8.0, 12.0),
        if selected { DARK } else { WHITE },
    );
    resp
}

impl App {
    pub(crate) fn pad_midi(&mut self, index: usize, down: bool) {
        if !ACTIONS.contains(&index) || (index == 15 && !self.silence_midi_enabled() && down) {
            return;
        }
        let pads = &mut self.pads;
        let before = pads.down();
        if down {
            pads.midi |= 1 << index;
        } else {
            pads.midi &= !(1 << index);
        }
        pads.edges(before);
    }
    pub(crate) fn pad_active(&self, index: usize) -> bool {
        index < 16 && self.pads.active & (1 << index) != 0
    }
    pub(crate) fn silence_midi_enabled(&self) -> bool {
        self.pads.silence_midi
    }
    pub(crate) fn crush_mix(&mut self, amount: f32) {
        self.pads.crush = amount.clamp(0.0, 1.0);
    }
    pub(crate) fn clear_pads(&mut self) {
        self.pads.clear();
        // Clear ownership when a view disappears or the MIDI cable goes away.
        self.pads.touch = [None; 16];
        self.pads.pointer = 0;
        self.pads.midi = 0;
        if let Some(link) = &mut self.link {
            link.player().performance_pads(0, self.pads.crush);
        }
    }

    pub(crate) fn begin_pad_frame(&mut self, ui: &Ui) {
        self.pads.visible = false;
        self.pads.protect(ui.input(|i| i.time));
        if let Some(link) = &mut self.link {
            let status = link.player().pad_status();
            if status.reset != self.pads.reset {
                self.pads.reset = status.reset;
                self.clear_pads();
            } else {
                self.pads.sounding = status.active;
                self.pads.pending = status.pending;
            }
        }
    }

    pub(crate) fn end_pad_frame(&mut self, ui: &Ui) {
        let (focus, cancel) = ui.input(|i| {
            (
                i.focused,
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::WindowFocused(false)
                            | egui::Event::Touch {
                                phase: egui::TouchPhase::Cancel,
                                ..
                            }
                    )
                }),
            )
        });
        if !focus || cancel || self.studio.opening {
            self.clear_pads();
            return;
        }
        if !self.pads.visible {
            let before = self.pads.down();
            self.pads.pointer = 0;
            self.pads.touch = [None; 16];
            self.pads.edges(before);
        }
        let strikes = std::mem::take(&mut self.pads.strikes);
        if let Some(link) = &mut self.link {
            link.player().stage_pads(
                self.pads.active,
                strikes,
                self.pads.crush,
                self.pads.grid,
                self.pads.latch,
            );
        }
        if self.pads.armed.is_some()
            || strikes | self.pads.pending != 0
            || self.pads.sounding != self.pads.active
        {
            ui.ctx().request_repaint_after(Duration::from_millis(12));
        }
    }

    pub(crate) fn rolls_view(&mut self, ui: &mut Ui, rect: Rect, safety: Rect) {
        self.pads.visible = true;
        ui.painter()
            .rect_filled(rect, 4.0, Color32::from_rgb(21, 27, 34));
        ui.painter().rect_stroke(
            rect,
            4.,
            Stroke::new(1., Color32::from_rgb(56, 76, 94)),
            egui::StrokeKind::Inside,
        );
        let inside = rect.shrink(6.0);
        let gap = if inside.width() > 360.0 { 7.0 } else { 4.0 };
        let hh = (inside.height() * 0.10).clamp(20.0, 32.0);
        let header = Rect::from_min_size(inside.min, vec2(inside.width(), hh));
        ui.painter().text(
            header.left_center(),
            Align2::LEFT_CENTER,
            "ROLL",
            FontId::proportional((inside.width() / 22.0).clamp(10.0, 18.0)),
            crate::graphite_rack::FX,
        );
        let bw = (inside.width() * 0.177).min(86.0);
        let hb = |i: f32| {
            Rect::from_min_size(
                pos2(inside.right() - bw - i * (bw + gap), inside.top()),
                vec2(bw, hh),
            )
        };
        let grid_name = GRIDS
            .iter()
            .find(|(grid, _)| *grid == self.pads.grid)
            .unwrap()
            .1;
        let quantize = header_button(ui, hb(3.0), grid_name, self.pads.grid != PadGrid::Off)
            .on_hover_text("Quantize roll starts · Amber = queued · Green = playing");
        egui::Popup::menu(&quantize).show(|ui| {
            ui.strong("QUANTIZE ROLL");
            for (grid, name) in GRIDS {
                if ui.selectable_label(grid == self.pads.grid, name).clicked() {
                    if grid != self.pads.grid {
                        self.clear_pads();
                        self.pads.grid = grid;
                    }
                    ui.close();
                }
            }
            ui.label("Amber = queued · Green = playing");
            ui.label("Short HOLD = one hit on the grid");
        });
        if header_button(ui, hb(2.0), "CLEAR", false).clicked() {
            self.clear_pads();
        }
        let hold = header_button(ui, hb(1.0), "HOLD", !self.pads.latch).clicked();
        let latch = header_button(ui, hb(0.0), "LATCH", self.pads.latch).clicked();
        if (hold && self.pads.latch) || (latch && !self.pads.latch) {
            self.clear_pads();
            self.pads.latch = latch;
        }
        let w = (inside.width() - 3.0 * gap) * 0.25;
        let h = inside.height() - hh - gap;
        if w < 8.0 || h < 8.0 {
            self.clear_pads();
            return;
        }
        let mut rects = [Rect::NOTHING; 16];
        rects[15] = safety;
        for (i, rect) in rects.iter_mut().take(4).enumerate() {
            *rect = Rect::from_min_size(
                pos2(inside.left() + i as f32 * (w + gap), header.bottom() + gap),
                vec2(w, h),
            );
        }
        let enabled = ui.is_enabled() && ui.input(|i| i.focused);
        if !enabled {
            self.clear_pads();
        }
        let touches = ui.input(|input| {
            input
                .events
                .iter()
                .filter_map(|e| match *e {
                    egui::Event::Touch {
                        device_id,
                        id,
                        phase,
                        pos,
                        ..
                    } => Some(((device_id.0, id.0), phase, pos)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        let mut mouse = 0u16;
        let mut touch_seen = !touches.is_empty() || self.pads.touch_mask() != 0;
        if enabled {
            for (id, phase, pos) in touches {
                let before = self.pads.down();
                if let Some(k) = self.pads.touch.iter().position(|v| *v == Some(id)) {
                    if matches!(phase, egui::TouchPhase::Cancel | egui::TouchPhase::End)
                        || !rects[k].contains(pos)
                    {
                        self.pads.touch[k] = None;
                    }
                } else if phase == egui::TouchPhase::Start
                    && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
                    && let Some(k) = rects.iter().position(|r| r.contains(pos))
                {
                    self.pads.touch[k] = Some(id);
                }
                self.pads.edges(before);
            }
        }
        // Touch backends may emit synthetic pointer events as well. A down edge
        // must originate on the pad, never from a drag entering or re-entering it.
        touch_seen |= self.pads.touch_mask() != 0;
        let mut quick = None;
        for k in ACTIONS {
            let r = rects[k];
            let response = ui.interact(
                r,
                ui.scope_id().with(("live-pad", k)),
                Sense::click_and_drag(),
            );
            if !touch_seen
                && enabled
                && response.is_pointer_button_down_on()
                && ui.input(|i| {
                    i.pointer.primary_down()
                        && i.pointer.interact_pos().is_some_and(|p| r.contains(p))
                        && (i.pointer.primary_pressed() || self.pads.pointer & (1 << k) != 0)
                })
            {
                mouse = 1 << k;
            }
            if k == 15 {
                response.container_context_menu(|menu| {
                    menu.strong("SILENCE · HOLD ONLY");
                    menu.label("Hold 600 ms. Release to restore. Safety timeout 4 s.");
                    if menu
                        .checkbox(
                            &mut self.pads.silence_midi,
                            "Allow momentary MIDI this session",
                        )
                        .changed()
                    {
                        self.clear_pads();
                    }
                    if self.pads.silence_midi {
                        if let Some(binding) = self.silence_binding() {
                            menu.label(binding);
                        }
                        if menu.button("Learn protected press + release").clicked() {
                            self.learn_silence();
                            menu.close();
                        }
                        if menu.button("Clear protected binding").clicked() {
                            self.clear_pads();
                            self.forget_silence();
                            menu.close();
                        }
                    }
                });
            } else {
                if !touch_seen && enabled && response.clicked() && self.pads.pointer & (1 << k) == 0
                {
                    quick = Some(k);
                }
                response.midi_menu(ui, &format!("performance.pad{k}"));
            }
        }
        let before = self.pads.down();
        self.pads.pointer = mouse;
        if let Some(k) = quick {
            self.pads.pointer |= 1 << k;
            ui.ctx().request_repaint();
        }
        self.pads.edges(before);
        for k in ACTIONS {
            let r = rects[k];
            let h = r.height();
            let name = if k == 15 { "SILENCE" } else { ROLLS[k] };
            let on = if self.link.is_some() {
                self.pads.sounding & (1 << k) != 0
            } else {
                self.pad_active(k)
            };
            let queued = self.pads.pending & (1 << k) != 0;
            let held = k == 15 && self.pads.armed.is_some();
            let group = crate::graphite_rack::FX;
            let bg = if queued || (on && k == 15) {
                AMBER
            } else if on {
                GREEN
            } else if k == 15 {
                Color32::from_rgb(37, 32, 28)
            } else {
                Color32::from_rgb(34, 53, 66)
            };
            let fg = if on || queued { DARK } else { WHITE };
            ui.painter().rect_filled(r, 5.0, bg);
            ui.painter().rect_stroke(
                r,
                5.0,
                Stroke::new(
                    if k == 15 { 1.8 } else { 1.0 },
                    if k == 15 {
                        AMBER
                    } else {
                        group.gamma_multiply(0.52)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            let size = if k == 15 {
                (r.width() / 6.).clamp(8., 12.)
            } else {
                (w / 5.).clamp(10., 19.)
            };
            let text_rect = if k != 15 && !queued && h >= 38. {
                motif(
                    ui,
                    k,
                    r.translate(vec2(0., -h * 0.15)),
                    if on { DARK } else { group },
                );
                r.translate(vec2(0., h * 0.205))
            } else if k == 15 && h >= 38. {
                r.translate(vec2(0.0, (h * 0.17).min(13.0)))
            } else {
                r
            };
            label(ui, text_rect, name, size, fg);
            if queued {
                label(
                    ui,
                    r.translate(vec2(0., h * 0.28)),
                    "QUEUED",
                    (size * 0.78).min(h * 0.19),
                    DARK,
                );
            }
            if k == 15 && h >= 38. {
                let p = pos2(r.center().x, r.center().y - (h * 0.18).min(15.0));
                let lock_color = if on { DARK } else { AMBER };
                let radius = (h * 0.18).clamp(5.0, 13.0);
                ui.painter().rect_stroke(
                    Rect::from_center_size(p - vec2(0.0, 2.0), vec2(6.0, 8.0)),
                    3.0,
                    Stroke::new(1.3, lock_color),
                    egui::StrokeKind::Inside,
                );
                ui.painter().rect_filled(
                    Rect::from_center_size(p + vec2(0.0, 3.0), vec2(10.0, 7.0)),
                    1.0,
                    lock_color,
                );
                if held {
                    let progress =
                        ((self.pads.now - self.pads.armed.unwrap()) / HOLD_SECONDS).clamp(0.0, 1.0);
                    if progress <= 0.0001 {
                        continue;
                    }
                    let points = (0..=32)
                        .map(|step| {
                            let a = std::f32::consts::TAU
                                * ((step as f32 / 32.0) * progress as f32 - 0.25);
                            p + vec2(a.cos(), a.sin()) * radius
                        })
                        .collect();
                    ui.painter()
                        .add(egui::Shape::line(points, Stroke::new(2.0, lock_color)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(p: &mut Pads, mask: u16) {
        let old = p.down();
        p.pointer = mask;
        p.edges(old);
    }
    #[test]
    fn short_roll_survives_note_off_and_retired_mappings_are_inert() {
        let mut app = App::new(crate::model::Panel::new(), None);
        assert_eq!(app.pads.grid, PadGrid::Sixteenth);
        for index in [0, 7, 3, 10, 15] {
            app.pad_midi(index, true);
            app.pad_midi(index, false);
        }
        assert_eq!(app.pads.active, 0);
        assert_eq!(app.pads.strikes, 1 << 3);
        app.clear_pads();
        assert_eq!(app.pads.strikes, 0);
    }

    #[test]
    fn rolls_are_exclusive_and_old_fx_are_inert() {
        let mut p = Pads::default();
        press(&mut p, 1 | 1024);
        press(&mut p, 1 | 2 | 1024);
        assert_eq!(p.active, 2);
        press(&mut p, 1 | 1024);
        assert_eq!(p.active, 0);
        press(&mut p, 0);
        assert_eq!(p.active, 0);
    }
    #[test]
    fn silence_never_latches_even_with_repeated_pressed_messages() {
        let mut p = Pads {
            latch: true,
            ..Default::default()
        };
        press(&mut p, 1 | KILL);
        p.protect(0.20);
        press(&mut p, 0);
        assert_eq!(p.active, 1);
        press(&mut p, KILL);
        for i in 1..=7 {
            p.protect(0.2 + i as f64 * 0.1);
            press(&mut p, KILL);
        }
        assert_eq!(p.active, 1 | KILL);
        press(&mut p, 0);
        assert_eq!(p.active, 1);
        assert!(p.armed.is_none());
    }
    #[test]
    fn clear_stale_and_lost_release_require_a_fresh_hold() {
        let mut p = Pads::default();
        press(&mut p, KILL);
        p.protect(0.65);
        assert_eq!(p.active, 0);
        press(&mut p, 0);
        press(&mut p, KILL);
        for i in 1..=43 {
            p.protect(0.65 + i as f64 * 0.1);
        }
        assert_eq!(p.active, 0);
        press(&mut p, 0);
        press(&mut p, KILL);
        for i in 1..=7 {
            p.protect(4.95 + i as f64 * 0.1);
        }
        assert_eq!(p.active, KILL);
        p.clear();
        press(&mut p, KILL);
        assert_eq!(p.active, 0);
    }

    fn paint(
        app: &mut App,
        ctx: &egui::Context,
        now: f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(440., 440.))),
            time: Some(now),
            focused: true,
            events,
            ..Default::default()
        };
        let mut result = ctx.run_ui(raw, |ui| {
            app.begin_pad_frame(ui);
            app.rolls_view(
                ui,
                Rect::from_min_size(pos2(20., 20.), vec2(400., 140.)),
                Rect::from_min_size(pos2(330., 330.), vec2(80., 70.)),
            );
            app.end_pad_frame(ui);
        });
        result.textures_delta.clear();
        result
    }

    #[test]
    fn quantize_menu_selects_a_bar_without_hitting_a_pad_beneath_it() {
        let ctx = egui::Context::default();
        let mut a = App::new(crate::model::Panel::new(), None);
        let click = |p| {
            vec![
                egui::Event::PointerMoved(p),
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ]
        };
        paint(&mut a, &ctx, 0., vec![]);
        paint(&mut a, &ctx, 0.02, click(pos2(152., 40.)));
        assert!(egui::Popup::is_any_open(&ctx));
        let menu = paint(&mut a, &ctx, 0.2, vec![]);
        let bar = menu
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Q BAR" => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .expect("bar should be selectable");
        paint(&mut a, &ctx, 0.3, click(bar));
        assert_eq!(a.pads.grid, PadGrid::Bar);
        assert_eq!(a.pads.active, 0);
        assert!(!egui::Popup::is_any_open(&ctx));
    }

    #[test]
    fn protected_mouse_requires_a_deliberate_press_and_releases_on_exit() {
        let ctx = egui::Context::default();
        let mut a = App::new(crate::model::Panel::new(), None);
        let kill = pos2(366., 370.);
        let press = |pressed| egui::Event::PointerButton {
            pos: kill,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        a.pads.latch = true;
        paint(&mut a, &ctx, 0., vec![]);
        paint(
            &mut a,
            &ctx,
            0.01,
            vec![egui::Event::PointerMoved(kill), press(true)],
        );
        assert!(a.pads.armed.is_some());
        for i in 1..6 {
            paint(&mut a, &ctx, i as f64 / 10. + 0.01, vec![]);
            assert!(!a.pad_active(15));
        }
        paint(&mut a, &ctx, 0.65, vec![]);
        assert!(a.pad_active(15));
        paint(
            &mut a,
            &ctx,
            0.67,
            vec![egui::Event::PointerMoved(pos2(120., 120.))],
        );
        assert!(!a.pad_active(15));
        paint(&mut a, &ctx, 0.68, vec![egui::Event::PointerMoved(kill)]);
        assert!(a.pads.armed.is_none());
        paint(&mut a, &ctx, 0.70, vec![press(false)]);
        assert_eq!(a.pads.active, 0);
    }

    #[test]
    fn second_finger_changes_roll_and_cancellation_releases_everything() {
        use egui::TouchPhase::{Cancel, Start};
        let ctx = egui::Context::default();
        let mut a = App::new(crate::model::Panel::new(), None);
        let touch = |id: u64, phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(id),
            phase,
            pos,
            force: None,
        };
        paint(&mut a, &ctx, 0., vec![]);
        paint(
            &mut a,
            &ctx,
            0.01,
            vec![
                touch(1, Start, pos2(67., 90.)),
                touch(2, Start, pos2(267., 90.)),
            ],
        );
        assert_eq!(a.pads.active, 4);
        paint(&mut a, &ctx, 0.02, vec![touch(2, Cancel, pos2(267., 90.))]);
        assert_eq!(a.pads.active, 0);
    }
}
