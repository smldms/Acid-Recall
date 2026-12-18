//! One shared delay. Column zero of each strip is the whole kit.
//! Accent (AC) is sequencer information and does not have an audio bus.
use super::*;
use egui::{Id, pos2, vec2};

fn label(ui: &Ui, p: Pos2, text: &str, size: f32, color: Color32) {
    ui.painter().text(
        p,
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(size),
        color,
    );
}

pub(super) fn dial(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    n: i32,
    limits: (i32, i32),
    reset: i32,
) -> (egui::Response, i32) {
    let key = if ui.layer_id().order == egui::Order::Foreground {
        ui.make_persistent_id(("tr-menu",id))
    } else {
        Id::unique(("tr-matrix",id))
    };
    let resp = ui
        .interact(r, key, Sense::click_and_drag())
        .midi_menu(ui, id);
    let mut value = n;
    let (lo, hi) = limits;
    if resp.double_clicked() {
        value = reset;
    } else if resp.dragged_by(egui::PointerButton::Primary) {
        let acc = resp.id.with("acc");
        let delta = -resp.drag_delta().y
            * if ui.input(|i| i.modifiers.shift) {
                0.08
            } else {
                (hi - lo) as f32 / 150.
            };
        let base = if resp.drag_started() {
            n as f32
        } else {
            ui.data(|d| d.get_temp::<f32>(acc)).unwrap_or(n as f32)
        };
        let next = (base + delta).clamp(lo as f32, hi as f32);
        ui.data_mut(|d| d.insert_temp(acc, next));
        value = next.round() as i32;
    }
    (resp, value)
}

impl App {
    pub(super) fn sends_window(&mut self, ctx: &egui::Context) {
        let key = Id::unique("show-tr-sends");
        let mut open = ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
        if !open || self.panel.vintage {
            return;
        }
        egui::Window::new("TR-808 + TR-909   /   DELAY")
            .id(key.with("window")).open(&mut open).resizable(false).collapsible(false)
            .show(ctx,|ui|{
                let w = (ctx.content_rect().width()-60.).clamp(280.,730.);
                let (r,_) = ui.allocate_exact_size(vec2(w,252.),Sense::hover());
                self.send_matrix(ui,r);
                ui.small("Click for 99 or off. Drag to adjust. Leave KIT at zero to echo individual tracks.");
            });
        ctx.data_mut(|d| d.insert_temp(key, open));
    }

    pub(super) fn send_matrix(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter()
            .rect_filled(r, 4., Color32::from_rgb(21, 27, 34));
        ui.painter().rect_stroke(
            r,
            4.,
            Stroke::new(1., FX.gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        );
        let b = r.shrink(5.);
        let scale = (b.width() / 420.).clamp(0.84, 1.3);
        let rack = Rack {
            origin: b.min,
            scale,
        };
        let h = (b.height() * 0.23).clamp(26., 55.);
        let head = Rect::from_min_size(b.min, vec2(b.width(), h));
        let on = self.panel.toggle_on("delay.on");
        let power = Rect::from_min_size(head.min, vec2(head.width() * 0.21, h));
        if accent_button(
            ui,
            rack,
            power,
            "tr-delay-power",
            if on { "DELAY ON" } else { "DELAY OFF" },
            on,
            FX,
        )
        .midi_menu(ui, "delay.on")
        .on_hover_text("Switch the shared delay for all machines")
        .clicked()
        {
            self.panel.press("delay.on", 0.);
        }
        let grid = Rect::from_min_size(power.right_top() + vec2(4., 0.), vec2(b.width() * 0.18, h));
        let straight = self.panel.switch_position("delay.triplet") != 0;
        if button(
            ui,
            rack,
            grid,
            "tr-grid",
            if straight { "STRAIGHT" } else { "TRIPLET" },
            !straight,
        )
        .midi_menu(ui, "delay.triplet")
        .clicked()
        {
            self.panel.set_switch("delay.triplet", u8::from(!straight));
        }
        let span = (b.right() - grid.right()) / 3.;
        for (i, (id, name)) in [
            ("delay.steps", "STEPS"),
            ("delay.feedback", "FDBK"),
            ("delay.pan", "PAN"),
        ]
        .into_iter()
        .enumerate()
        {
            let area = Rect::from_min_size(
                grid.right_top() + vec2(i as f32 * span + 3., 0.),
                vec2(span - 3., h),
            );
            let (n, limits, reset) = if i == 0 {
                (self.panel.display(id).unwrap_or(3), (1, 32), 3)
            } else {
                (
                    self.panel.knob(id),
                    (0, 1000),
                    if i == 1 { 320 } else { 500 },
                )
            };
            let (resp, v) = dial(ui, area, id, n, limits, reset);
            if v != n {
                if i == 0 {
                    self.panel.set_delay_steps(v);
                } else {
                    self.panel.set_knob(id, v);
                }
            }
            let side = h.min(area.width() * 0.5).min(42.);
            let center = area.left_center() + vec2(side * 0.5, 0.);
            paint_mix_knob(
                ui,
                scale,
                Rect::from_center_size(center, Vec2::splat(side)),
                (v - limits.0) as f32 / (limits.1 - limits.0) as f32,
            );
            let at = area.center() + vec2(side * 0.5, 0.);
            let value = if i == 0 {
                v.to_string()
            } else {
                format!("{:.2}", v as f32 * 0.001)
            };
            label(
                ui,
                at - vec2(0., h * 0.185),
                name,
                (area.width() / 7.3).clamp(7., 11.),
                FX,
            );
            label(ui, at + vec2(0., h * 0.185), &value, 10.5 * scale, INK);
            resp.on_hover_text(format!("{name} · {value}   /   Shared delay"));
        }
        if self.panel.vintage {
            label(
                ui,
                b.center(),
                "Per-track sends require Studio sound",
                12. * scale,
                DIM,
            );
            return;
        }
        let height = (b.height() - h - 4.) * 0.5;
        let width = b.width() / 12.;
        for (k, color) in [TR_808, TR_909].into_iter().enumerate() {
            let row = k + 2;
            let y = head.bottom() + 4. + height * k as f32;
            ui.painter()
                .hline(b.x_range(), y, Stroke::new(1., color.gamma_multiply(0.5)));
            for col in 0..12 {
                let area = Rect::from_min_size(
                    pos2(b.left() + col as f32 * width, y + 1.),
                    vec2(width, height - 2.),
                );
                let kit = col == 0;
                let id = if kit {
                    format!("mixer{}.delay", row + 1)
                } else {
                    format!(
                        "studio.tr{}.{}.delay_send",
                        if k == 0 { 808 } else { 909 },
                        col
                    )
                };
                let old = if kit {
                    i32::from(self.panel.value(&id).unwrap_or(0))
                } else {
                    i32::from(self.studio.settings.kits[k].lanes[col].delay_send)
                };
                let (resp, mut v) = dial(ui, area, &id, old, (0, 127), 0);
                if resp.clicked() && !kit {
                    v = if old == 0 { 99 } else { 0 };
                }
                if v != old {
                    if kit {
                        if v > old {
                            crate::studio::midi::engage_tr_delay(&mut self.panel);
                        }
                        self.panel.set_knob(&id, (v * 1000 + 63) / 127);
                    } else {
                        self.set_tr_send(row, col, v);
                    }
                }
                let (name, short) = if kit {
                    (
                        format!("TR-{} / Whole kit", if k == 0 { 808 } else { 909 }),
                        if k == 0 { "808" } else { "909" },
                    )
                } else {
                    self.drum_labels(row, col)
                };
                let bright = v > 0 && self.panel.toggle_on("delay.on");
                if kit || bright || resp.hovered() {
                    let tint = if kit { color } else { FX };
                    ui.painter().rect_filled(
                        area.shrink(0.6),
                        2.,
                        tint.gamma_multiply(if bright { 0.19 } else { 0.08 }),
                    );
                }
                let size = (width / 3.).clamp(8., 13.).min(height * 0.22);
                let side = (width - 1.).min(height - size * 2. - 4.).clamp(12., 46.);
                let center = area.center();
                label(
                    ui,
                    center - vec2(0., side * 0.5 + size * 0.56),
                    short,
                    size,
                    color,
                );
                paint_mix_knob(
                    ui,
                    scale,
                    Rect::from_center_size(center, Vec2::splat(side)),
                    v as f32 / 127.,
                );
                let txt = if kit && v == 0 {
                    "KIT".into()
                } else if v == 0 {
                    "–".into()
                } else {
                    v.to_string()
                };
                label(
                    ui,
                    center + vec2(0., side * 0.5 + size * 0.56),
                    &txt,
                    size,
                    if bright {
                        FX
                    } else if v == 0 {
                        DIM
                    } else {
                        INK
                    },
                );
                let hint = if kit {
                    "Shared kit level. Drag or double-click to reset."
                } else {
                    "Click 99 / off. Drag for amount. Shift for fine adjustment."
                };
                resp.on_hover_text(format!("{name}   /   DELAY {v}   /   {hint}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;
    use egui::{Context, Event, PointerButton, RawInput};

    fn frame(ctx: &Context, app: &mut App, events: Vec<Event>) {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(1366., 768.));
        let raw = RawInput {
            screen_rect: Some(r),
            focused: true,
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| app.live_surface(ui, r)).textures_delta.clear();
    }

    fn click(ctx: &Context, app: &mut App, id: Id) {
        let at = ctx
            .read_response(id)
            .expect("missing send")
            .interact_rect
            .center();
        for pressed in [true, false] {
            frame(
                ctx,
                app,
                vec![
                    Event::PointerMoved(at),
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    }

    #[test]
    fn all_twenty_two_sends_work_without_selecting_a_track_or_sending_the_kit() {
        for live in [false, true] {
            let ctx = Context::default();
            let mut app = App::new(Panel::new(), None);
            app.studio.modern = true;
            app.set_performance(live);
            app.panel.adopt("delay.on", 0);
            let selected = (app.panel.inst808, app.panel.inst909);
            frame(&ctx, &mut app, vec![]);
            if !live {
                click(
                    &ctx,
                    &mut app,
                    Id::unique(("graphite-button", ("sends", 3usize))),
                );
                for _ in 0..4 {
                    frame(&ctx, &mut app, vec![]);
                }
            }
            for (machine, name) in ["808", "909"].into_iter().enumerate() {
                for col in 1..=11 {
                    let id = Id::unique(("tr-matrix", format!("studio.tr{name}.{col}.delay_send")));
                    click(&ctx, &mut app, id);
                    assert_eq!(
                        app.studio.settings.kits[machine].lanes[col].delay_send, 99,
                        "{name} / {col}, live={live}"
                    );
                    assert!(app.panel.toggle_on("delay.on"));
                    click(&ctx, &mut app, id);
                    assert_eq!(app.studio.settings.kits[machine].lanes[col].delay_send, 0);
                }
                assert_eq!(
                    app.panel.value(&format!("mixer{}.delay", machine + 3)),
                    Some(0)
                );
            }
            assert_eq!(selected, (app.panel.inst808, app.panel.inst909));
            assert!(
                app.studio
                    .settings
                    .kits
                    .iter()
                    .all(|kit| kit.lanes.iter().all(|lane| lane.delay_ms == 0))
            );
        }
    }
}
