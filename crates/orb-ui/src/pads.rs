//! Live gestures do not belong in the song, macro banks or undo history.
use crate::{app::App, midi::MidiMenu};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::time::Duration;

const NAMES: [&str; 16] = [
    "ROLL 1/4",
    "ROLL 1/8",
    "ROLL 1/16",
    "ROLL 1/32",
    "REVERSE",
    "BRAKE",
    "FREEZE",
    "STUTTER",
    "HP FILTER",
    "LP FILTER",
    "DUB ECHO",
    "REVERB",
    "CRUSH",
    "METAL",
    "DESTROY",
    "SILENCE",
];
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
    midi: u16,
    pointer: u16,
    touch: [Option<(u64, u64)>; 16],
    silence_midi: bool,
    armed: Option<f64>,
    brake_started: f64,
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
        // A single tape head is shared by the first two rows. A new gesture
        // replaces its predecessor rather than stacking incompatible speeds.
        if !self.latch {
            self.active &= after | KILL;
        }
        for k in 0..15 {
            let bit = 1 << k;
            if pressed & bit == 0 {
                continue;
            }
            if self.latch && self.active & bit != 0 {
                self.active &= !bit;
                continue;
            }
            if k < 8 {
                self.active &= !0xff;
            }
            if k == 5 {
                self.brake_started = self.now;
            }
            self.active |= bit;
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
fn header_button(ui: &Ui, r: Rect, name: &str, selected: bool) -> bool {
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
    resp.clicked()
}

impl App {
    pub(crate) fn pad_midi(&mut self, index: usize, down: bool) {
        if index >= 16 || (index == 15 && !self.silence_midi_enabled() && down) {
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
        if self.pads.now - self.pads.brake_started
            > 120_000.0 / f64::from(self.panel.transport.tempo.clamp(20_000, 400_000))
        {
            self.pads.active &= !(1 << 5);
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
        if let Some(link) = &mut self.link {
            link.player()
                .performance_pads(self.pads.active, self.pads.crush);
        }
        if self.pads.armed.is_some() || self.pad_active(5) {
            ui.ctx().request_repaint_after(Duration::from_millis(12));
        }
    }

    pub(crate) fn pads_view(&mut self, ui: &mut Ui, rect: Rect) {
        self.pads.visible = true;
        ui.painter().rect_filled(rect, 4.0, DARK);
        let inside = rect.shrink(6.0);
        let gap = if inside.width() > 360.0 { 7.0 } else { 4.0 };
        let hh = (inside.height() * 0.10).clamp(20.0, 32.0);
        let header = Rect::from_min_size(inside.min, vec2(inside.width(), hh));
        ui.painter().text(
            header.left_center(),
            Align2::LEFT_CENTER,
            "FX PADS",
            FontId::proportional((inside.width() / 22.0).clamp(10.0, 18.0)),
            GREEN,
        );
        let bw = (inside.width() * 0.205).min(86.0);
        let hb = |i: f32| {
            Rect::from_min_size(
                pos2(inside.right() - bw - i * (bw + gap), inside.top()),
                vec2(bw, hh),
            )
        };
        if header_button(ui, hb(2.0), "CLEAR FX", false) {
            self.clear_pads();
        }
        let hold = header_button(ui, hb(1.0), "HOLD", !self.pads.latch);
        let latch = header_button(ui, hb(0.0), "LATCH", self.pads.latch);
        if (hold && self.pads.latch) || (latch && !self.pads.latch) {
            self.clear_pads();
            self.pads.latch = latch;
        }
        let w = (inside.width() - 3.0 * gap) * 0.25;
        let h = (inside.height() - hh - 4.0 * gap) * 0.25;
        if w < 8.0 || h < 8.0 {
            self.clear_pads();
            return;
        }
        let rects: [Rect; 16] = std::array::from_fn(|i| {
            Rect::from_min_size(
                pos2(
                    inside.left() + (i % 4) as f32 * (w + gap),
                    header.bottom() + gap + (i / 4) as f32 * (h + gap),
                ),
                vec2(w, h),
            )
        });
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
        for (k, &r) in rects.iter().enumerate() {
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
        for (k, (&r, name)) in rects.iter().zip(NAMES).enumerate() {
            let on = self.pad_active(k);
            let held = k == 15 && self.pads.armed.is_some();
            let bg = if on {
                if k == 15 { AMBER } else { GREEN }
            } else {
                Color32::from_rgb(38, 40, 40)
            };
            let fg = if on { DARK } else { WHITE };
            ui.painter().rect_filled(r, 5.0, bg);
            ui.painter().rect_stroke(
                r,
                5.0,
                Stroke::new(
                    if k == 15 { 1.8 } else { 1.0 },
                    if k == 15 { AMBER } else { BORDER },
                ),
                egui::StrokeKind::Inside,
            );
            let size = (w / 6.7).clamp(8.0, 16.0);
            let text_rect = if k == 15 {
                r.translate(vec2(0.0, (h * 0.17).min(13.0)))
            } else {
                r
            };
            label(ui, text_rect, name, size, fg);
            if k == 15 {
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
    fn tape_head_is_exclusive_but_other_effects_stack() {
        let mut p = Pads::default();
        press(&mut p, 1 | 1024);
        press(&mut p, 1 | 2 | 1024);
        assert_eq!(p.active, 2 | 1024);
        press(&mut p, 1 | 1024);
        assert_eq!(p.active, 1024);
        press(&mut p, 0);
        assert_eq!(p.active, 0);
    }
    #[test]
    fn silence_never_latches_even_with_repeated_pressed_messages() {
        let mut p = Pads {
            latch: true,
            ..Default::default()
        };
        press(&mut p, 1024 | KILL);
        p.protect(0.20);
        press(&mut p, 0);
        assert_eq!(p.active, 1024);
        press(&mut p, KILL);
        for i in 1..=7 {
            p.protect(0.2 + i as f64 * 0.1);
            press(&mut p, KILL);
        }
        assert_eq!(p.active, 1024 | KILL);
        press(&mut p, 0);
        assert_eq!(p.active, 1024);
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

    fn paint(app: &mut App, ctx: &egui::Context, now: f64, events: Vec<egui::Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(440., 440.))),
            time: Some(now),
            focused: true,
            events,
            ..Default::default()
        };
        let mut result = ctx.run_ui(raw, |ui| {
            app.begin_pad_frame(ui);
            app.pads_view(ui, Rect::from_min_size(pos2(20., 20.), vec2(400., 400.)));
            app.end_pad_frame(ui);
        });
        result.textures_delta.clear();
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
    fn two_fingers_play_simultaneous_pads_and_cancellation_releases_everything() {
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
                touch(2, Start, pos2(267., 260.)),
            ],
        );
        assert_eq!(a.pads.active, 1 | 1024);
        paint(&mut a, &ctx, 0.02, vec![touch(2, Cancel, pos2(267., 260.))]);
        assert_eq!(a.pads.active, 0);
    }
}
