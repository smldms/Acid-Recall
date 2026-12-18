//! Additional mix settings, persisted locally and included in audio exports.

use eframe::egui::{self, Align2, Color32, Context, FontId, Rect, RichText, Sense, Ui, Vec2};
use orb_engine::sidechain::{Config, Source};
use orb_player::Command;
use serde::{Deserialize, Serialize};

use crate::app::{App, View};
use crate::graphite_rack::{FX, mixer_button, paint_mix_knob};
use crate::midi::MidiMenu;
use crate::model::Event;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub source: u8,
    pub instrument: u8,
    pub depth: [u8; 2],
    pub release_ms: u16,
    pub bypass: [bool; 2],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            source: 2,
            instrument: 1,
            depth: [55, 55],
            release_ms: 180,
            bypass: [false; 2],
        }
    }
}

impl Settings {
    pub(crate) fn set_tb_enabled(&mut self, row: usize, on: bool) {
        if on && !self.enabled {
            self.bypass = [true; 2];
            self.enabled = true;
        }
        self.bypass[row] = !on;
    }

    pub fn sanitize(&mut self) {
        self.source = self.source.min(2);
        self.instrument = self.instrument.clamp(1, 11);
        self.depth = self.depth.map(|v| v.min(100));
        self.release_ms = self.release_ms.clamp(20, 1000);
    }

    pub fn engine_config(&self) -> Config {
        Config {
            enabled: self.enabled,
            instrument: self.instrument,
            source: match self.source {
                0 => Source::Tr808,
                1 => Source::Tr909,
                _ => Source::Both,
            },
            depth: std::array::from_fn(|i| if self.bypass[i] { 0 } else { self.depth[i] }),
            release_ms: self.release_ms,
        }
        .sanitized()
    }
}

pub struct SidechainUi {
    pub open: bool,
    sent: Option<Config>,
    hat_sent: Option<Option<u8>>,
    save_at: Option<f64>,
}

fn instruments(source: u8, maracas: bool) -> [&'static str; 11] {
    let mut names = match source {
        0 => [
            "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CB", "CY", "OH", "CH",
        ],
        1 => [
            "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CC", "RC",
        ],
        _ => [
            "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CB/CH", "CY/OH", "OH/CC", "CH/RC",
        ],
    };
    if maracas && source != 1 {
        names[6] = if source == 0 { "MAR" } else { "MAR/CP" };
    }
    names
}

fn trigger_selectors(ui: &mut Ui, settings: &mut Settings, maracas: bool) {
    for (source, label) in [(0, "TR-808"), (1, "TR-909"), (2, "BOTH")] {
        ui.selectable_value(&mut settings.source, source, label)
            .midi_menu(ui, "duck.source");
    }
    let labels = instruments(settings.source, maracas);
    egui::ComboBox::from_id_salt("sidechain-instrument")
        .width(76.0)
        .selected_text(labels[usize::from(settings.instrument.clamp(1, 11) - 1)])
        .show_ui(ui, |ui| {
            for (i, label) in labels.into_iter().enumerate() {
                ui.selectable_value(&mut settings.instrument, i as u8 + 1, label)
                    .midi_menu(ui, "duck.instrument");
            }
        })
        .response
        .midi_menu(ui, "duck.instrument")
        .on_hover_text("Trigger voice. BOTH labels show 808 / 909 native columns.");
}

/// Keep the same controls on the small strips and in the editor. Each instance
/// has its own pointer state, including the two views of the shared release.
#[derive(Clone, Copy)]
enum Dial {
    Depth(usize),
    Release,
}

impl Dial {
    fn read(self, s: &Settings) -> u16 {
        match self {
            Self::Depth(row) => u16::from(s.depth[row]),
            Self::Release => s.release_ms,
        }
    }

    fn draw(self, ui: &mut Ui, rect: Rect, s: &mut Settings, owner: usize) {
        let (route, label, unit, lo, hi) = match self {
            Self::Depth(row) => (["duck1.depth", "duck2.depth"][row], "Depth", "%", 0, 100),
            Self::Release => ("duck.release", "Shared release", " ms", 20, 1000),
        };
        let id = egui::Id::unique(("sidechain-dial", owner, route));
        let response = ui
            .interact(rect, id, Sense::click_and_drag())
            .midi_menu(ui, route);
        let mut value = self.read(s);
        let span = f32::from(hi - lo);
        let primary = egui::PointerButton::Primary;
        if response.clicked_by(primary) {
            response.request_focus();
        }
        if response.double_clicked_by(primary) {
            value = self.read(&Settings::default());
        } else if response.dragged_by(primary) {
            // Carry the fractional part so that slow movement and Shift still
            // work with integer controls. Consume a pointer delta only once.
            let (now, scale) = ui.input(|i| (i.time, if i.modifiers.shift { 0.1 } else { 1.0 }));
            let origin = id.with("drag");
            let (mut current, consumed) = ui
                .data(|d| d.get_temp::<(f32, f64)>(origin))
                .unwrap_or((f32::from(value), f64::NEG_INFINITY));
            if now != consumed {
                if response.drag_started_by(primary) {
                    current = f32::from(value);
                }
                current = (current - response.drag_delta().y * span * scale / 160.0)
                    .clamp(f32::from(lo), f32::from(hi));
                ui.data_mut(|d| d.insert_temp(origin, (current, now)));
            }
            value = current.round() as u16;
        } else if response.has_focus() {
            ui.input(|i| {
                use egui::Key::*;
                if i.key_pressed(ArrowUp) || i.key_pressed(ArrowRight) {
                    value = value.saturating_add(1).min(hi);
                } else if i.key_pressed(ArrowDown) || i.key_pressed(ArrowLeft) {
                    value = value.saturating_sub(1).max(lo);
                }
            });
        }
        match self {
            Self::Depth(row) => s.depth[row] = value as u8,
            Self::Release => s.release_ms = value,
        }
        let size = rect.width().min(rect.height());
        let show_value = rect.width() - size >= 27.0;
        let center = if show_value {
            rect.left_center() + egui::vec2(size / 2., 0.)
        } else {
            rect.center()
        };
        let dial = Rect::from_center_size(center, Vec2::splat(size));
        let scale = (size / 30.).clamp(0.7, 1.3);
        paint_mix_knob(ui, scale, dial, f32::from(value.saturating_sub(lo)) / span);
        if response.has_focus() {
            ui.painter()
                .circle_stroke(dial.center(), size / 2., (1., FX));
        }
        if show_value {
            ui.painter().text(
                (dial.right_center() + (rect.right_center() - dial.right_center()) * 0.5).round(),
                Align2::CENTER_CENTER,
                if matches!(self, Self::Release) {
                    format!("{value}")
                } else {
                    format!("{value}%")
                },
                FontId::proportional(10.0),
                FX,
            );
        }
        let response = response.on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical);
        if response.dragged_by(primary) {
            response.show_tooltip_text(format!("{label}  {value}{unit}"));
        } else {
            response.on_hover_text(format!(
                "{label}  {value}{unit}\nDrag vertically or use arrow keys. Shift for fine adjustment.\n\
                 Double-click to reset. Right-click for MIDI Learn."
            ));
        }
    }

    fn editor(self, ui: &mut Ui, s: &mut Settings, reduction: [u8; 2]) {
        if let Self::Depth(row) = self {
            let on = s.enabled && !s.bypass[row];
            let title = ["A  TB / SYN", "B  TB / SYN"][row];
            if ui
                .add_sized([100., 22.], egui::Button::new(title).selected(on))
                .midi_menu(ui, &format!("duck{}.on", row + 1))
                .on_hover_text("Enable ducking on this strip")
                .clicked()
            {
                s.set_tb_enabled(row, !on);
            }
        } else {
            ui.add_sized(
                [100., 22.],
                egui::Label::new(RichText::new("SHARED").color(FX)),
            );
        }
        ui.add_space(4.);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(52.), Sense::hover());
        self.draw(ui, rect, s, 2);
        let value = self.read(s);
        let label = match self {
            Self::Depth(_) => format!("DEPTH  {value}%"),
            Self::Release => format!("REL  {value} ms"),
        };
        ui.label(RichText::new(label).monospace().color(FX));
        if let Self::Depth(row) = self {
            let amount = reduction[row];
            let (bar, response) = ui.allocate_exact_size(egui::vec2(100., 8.), Sense::hover());
            for i in 0..16 {
                let x = bar.left() + i as f32 * bar.width() / 16.;
                let segment = Rect::from_x_y_ranges(x..=x + 4.8, bar.y_range());
                let fill = if u16::from(amount) * 16 > i * 100 {
                    FX
                } else {
                    Color32::from_gray(62)
                };
                ui.painter().rect_filled(segment, 1., fill);
            }
            response.on_hover_text("Live gain reduction");
            ui.small(format!("GR  {amount}%"));
        } else {
            ui.small("A + B / sampler");
        }
    }
}

impl Default for SidechainUi {
    fn default() -> Self {
        Self {
            open: false,
            // A fresh player already has these defaults. Avoid sending no-op commands
            // that would delay the first legacy snapshot behind a command barrier.
            sent: Some(Config::default()),
            hat_sent: Some(None),
            save_at: None,
        }
    }
}

impl App {
    pub(crate) fn sidechain_changed(&mut self, ctx: &Context) {
        if self.studio.content {
            self.doc.modified = true;
        }
        self.settings.sidechain.sanitize();
        self.sidechain.save_at = Some(ctx.input(|i| i.time) + 0.35);
        self.sync_effects(ctx);
        ctx.request_repaint();
    }

    pub(crate) fn sidechain_strip(&mut self, ui: &mut Ui, rect: Rect, row: usize) {
        self.draw_sidechain_strip(ui, rect, row, false);
    }

    pub(crate) fn graphite_sidechain(&mut self, ui: &mut Ui, rect: Rect, row: usize) {
        self.draw_sidechain_strip(ui, rect, row, rect.width() >= 114.);
    }

    fn draw_sidechain_strip(&mut self, ui: &mut Ui, rect: Rect, row: usize, full: bool) {
        let s = &mut self.settings.sidechain;
        let before = s.clone();
        let scale = (rect.height() / 30.).clamp(0.7, 1.35);
        let part = |start: f32, end: f32| {
            let at = |t| rect.left() + t * rect.width();
            Rect::from_x_y_ranges((at(start) + 1.)..=(at(end) - 1.), rect.y_range())
        };
        let (switch, end) = if full { (0.18, 0.86) } else { (0.30, 0.78) };
        let on = s.enabled && !s.bypass[row];
        if mixer_button(
            ui,
            part(0., switch),
            scale,
            &format!("duck{}.on", row + 1),
            "SC",
            on,
        )
        .on_hover_text("Sidechain on this strip. TB and synth share the same depth.")
        .clicked()
        {
            s.set_tb_enabled(row, !on);
        }
        Dial::Depth(row).draw(ui, part(switch, if full { 0.38 } else { end }), s, row);
        if full {
            let source = ["808", "909", "BOTH"][usize::from(s.source.min(2))];
            let maracas = self.panel.switch_position("tr808.slot7_switch") == 0;
            let voice = instruments(s.source, maracas)[usize::from(s.instrument.clamp(1, 11) - 1)];
            let title = format!("{source} {voice}");
            let key = mixer_button(
                ui,
                part(0.38, 0.66),
                scale,
                &format!("sc-key-{row}"),
                &title,
                false,
            )
            .on_hover_text(format!(
                "Trigger  {title}\nChoose a TR source and instrument."
            ));
            egui::Popup::menu(&key).show(|ui| {
                ui.style_mut().override_font_id = Some(FontId::proportional(13.0));
                ui.horizontal(|ui| trigger_selectors(ui, s, maracas));
            });
            Dial::Release.draw(ui, part(0.66, end), s, row);
        }
        if mixer_button(
            ui,
            part(end, 1.),
            scale,
            &format!("sc-editor-{row}"),
            ">",
            false,
        )
        .on_hover_text("Edit sidechain source, depth and shared release")
        .clicked()
        {
            self.sidechain.open = true;
        }
        if *s != before {
            self.sidechain_changed(ui.ctx());
        }
    }

    /// CH edits use the normal mouse/MIDI panel route; these extensions are sent through
    /// the same ordered queue and snapshot barrier as the original controls.
    pub fn sync_effects(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let level = self
            .panel
            .events
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::Set { id, value } if id == "tr909.ch_level" => {
                    Some((*value).clamp(0, 127) as u8)
                }
                _ => None,
            });
        // Editing either hat opts into independence. Until then, legacy songs retain
        // their original shared-level behavior, including existing automation.
        let level =
            level.or_else(|| {
                (self.settings.closed_hat_level.is_none()
                    && self.panel.events.iter().any(
                        |event| matches!(event, Event::Set { id, .. } if id == "tr909.hh_level"),
                    ))
                .then(|| self.panel.value("tr909.ch_level").unwrap_or(100))
            });
        if let Some(level) = level
            && self.settings.closed_hat_level != Some(level)
        {
            self.settings.closed_hat_level = Some(level);
            if self.studio.content {
                self.doc.modified = true;
            }
            self.sidechain.save_at = Some(now + 0.35);
        }
        if let Some(link) = &mut self.link {
            let config = self.settings.sidechain.engine_config();
            if self.sidechain.sent != Some(config) {
                link.effect_command(Command::Sidechain(config));
                self.sidechain.sent = Some(config);
            }
            if self.sidechain.hat_sent != Some(self.settings.closed_hat_level) {
                link.effect_command(Command::ClosedHatLevel(self.settings.closed_hat_level));
                self.sidechain.hat_sent = Some(self.settings.closed_hat_level);
            }
        }
        if let Some(level) = self.settings.closed_hat_level {
            self.panel.adopt("tr909.ch_level", i32::from(level));
        }
        if let Some(at) = self.sidechain.save_at {
            if (now >= at && !ctx.input(|i| i.pointer.any_down()))
                || ctx.input(|i| i.viewport().close_requested())
            {
                self.sidechain.save_at = None;
                if let Err(e) = self.settings.save() {
                    self.fail(format!("Cannot save mix settings: {e}"));
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(40));
            }
        }
    }

    pub(crate) fn sidechain_button(&mut self, ui: &mut Ui, view: &View) {
        if self.browsing() || self.prompting() || self.error_open() {
            return;
        }
        let rect = view.rect(454.0, 28.0, 18.0, 14.0);
        let response = ui.interact(rect, egui::Id::unique("kick-sidechain"), Sense::click());
        let fill = if self.settings.sidechain.enabled {
            Color32::from_rgb(0x4a, 0x53, 0x32)
        } else {
            Color32::from_rgb(0x30, 0x30, 0x34)
        };
        ui.painter().rect_filled(rect, 2.0 * view.scale, fill);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "SC",
            FontId::proportional(6.5 * view.scale),
            crate::palette::INK,
        );
        if response
            .on_hover_text("TR sidechain: make room for the selected 808/909 voice")
            .clicked()
        {
            self.sidechain.open = true;
        }
    }

    pub(crate) fn sidechain_ui(&mut self, ctx: &Context) {
        if !self.sidechain.open {
            return;
        }
        let reduction = self
            .link
            .as_mut()
            .map(|l| l.player().snapshot().sidechain_reduction)
            .unwrap_or([0; 2]);
        let mut open = true;
        let before = self.settings.sidechain.clone();
        egui::Window::new("TR Sidechain")
            .open(&mut open)
            .default_width(420.0)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .resizable(false)
            .show(ctx, |ui| {
                let s = &mut self.settings.sidechain;
                ui.set_min_width(400.);
                ui.visuals_mut().selection.bg_fill = Color32::from_rgb(39, 78, 92);
                ui.visuals_mut().selection.stroke = egui::Stroke::new(1., FX);
                ui.horizontal(|ui| {
                    let state = if s.enabled { "ON" } else { "OFF" };
                    if ui
                        .selectable_label(s.enabled, state)
                        .on_hover_text("Bypass both strips")
                        .clicked()
                    {
                        s.enabled = !s.enabled;
                    }
                    ui.label(RichText::new("TRIGGER").color(FX).strong());
                    trigger_selectors(ui, s, self.panel.switch_position("tr808.slot7_switch") == 0);
                });
                ui.add_space(6.);
                egui::Frame::new()
                    .fill(Color32::from_rgb(26, 29, 32))
                    .corner_radius(5.)
                    .inner_margin(10.)
                    .show(ui, |ui| {
                        ui.columns(3, |cols| {
                            let dials = [Dial::Depth(0), Dial::Depth(1), Dial::Release];
                            for (col, dial) in cols.iter_mut().zip(dials) {
                                col.vertical_centered(|ui| dial.editor(ui, s, reduction));
                            }
                        });
                    });
                ui.add_space(4.);
                ui.small("Each trigger ducks the selected strips. Double-click a knob to reset.");
                ui.small("Saved with .recall projects and included in audio exports.");
            });
        self.sidechain.open = open;
        if self.settings.sidechain != before {
            self.sidechain_changed(ctx);
        }
        if self.settings.sidechain.enabled {
            ctx.request_repaint_after(crate::app::METER_FRAME);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;
    use egui::{Event, Id, Modifiers, PointerButton, RawInput, pos2, vec2};

    #[test]
    fn strip_knobs_edit_their_own_depth_and_the_shared_release() {
        let ctx = Context::default();
        let mut app = App::new(Panel::new(), None);
        app.studio.content = true;
        app.settings.sidechain = Settings::default();
        let a = Rect::from_min_size(pos2(40., 190.), vec2(76., 24.));
        let b = Rect::from_min_size(pos2(40., 230.), vec2(154., 25.));
        let frame = |app: &mut App, events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                app.sidechain_strip(ui, a, 0);
                app.graphite_sidechain(ui, b, 1);
            });
            out.textures_delta.clear();
        };
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        };
        frame(&mut app, vec![]);
        let dial = |i: usize, id: &str| {
            ctx.read_response(Id::unique(("sidechain-dial", i, id)))
                .unwrap()
                .interact_rect
        };
        let depth = dial(0, "duck1.depth");
        let release = dial(1, "duck.release");
        assert!(a.contains_rect(depth) && b.contains_rect(release));
        assert!(!dial(1, "duck2.depth").intersects(release));
        let start = depth.center();
        let end = start - vec2(0., 32.);
        frame(
            &mut app,
            vec![Event::PointerMoved(start), pointer(start, true)],
        );
        frame(&mut app, vec![Event::PointerMoved(end)]);
        assert_eq!(app.settings.sidechain.depth, [75, 55]);
        let shift = Modifiers {
            shift: true,
            ..Default::default()
        };
        frame(&mut app, vec![Event::ModifiersChanged(shift)]);
        assert_eq!(app.settings.sidechain.depth, [75, 55]);
        let fine = end - vec2(0., 16.);
        frame(&mut app, vec![Event::PointerMoved(fine)]);
        assert_eq!(app.settings.sidechain.depth, [76, 55]);
        frame(
            &mut app,
            vec![
                pointer(fine, false),
                Event::ModifiersChanged(Modifiers::default()),
            ],
        );
        let start = release.center();
        let end = start - vec2(0., 80.);
        frame(
            &mut app,
            vec![Event::PointerMoved(start), pointer(start, true)],
        );
        frame(&mut app, vec![Event::PointerMoved(end)]);
        frame(&mut app, vec![pointer(end, false)]);
        assert_eq!(app.settings.sidechain.engine_config().release_ms, 670);
        assert!(app.doc.modified);
        assert!(!app.settings.sidechain.enabled);

        // A single click on the small strip must arm only A. The disclosure
        // button opens the full editor and must not flip either channel.
        for (x, open) in [(0.15, false), (0.89, true)] {
            let at = pos2(a.left() + a.width() * x, a.center().y);
            frame(&mut app, vec![Event::PointerMoved(at), pointer(at, true)]);
            frame(&mut app, vec![pointer(at, false)]);
            assert_eq!(app.sidechain.open, open);
            assert!(app.settings.sidechain.enabled);
            assert_eq!(app.settings.sidechain.engine_config().depth, [76, 0]);
        }
    }

    #[test]
    fn editor_and_rack_own_distinct_release_dials() {
        let ctx = Context::default();
        let mut app = App::new(Panel::new(), None);
        app.settings.sidechain = Settings::default();
        app.sidechain.open = true;
        for _ in 0..4 {
            let mut out = ctx.run_ui(RawInput::default(), |ui| {
                for i in 0..2 {
                    let rect =
                        Rect::from_min_size(pos2(12., 17. + i as f32 * 50.), vec2(210., 35.));
                    app.graphite_sidechain(ui, rect, i);
                }
                app.sidechain_ui(&ctx);
            });
            out.textures_delta.clear();
        }
        for i in 0..3_usize {
            let key = Id::unique(("sidechain-dial", i, "duck.release"));
            let r = ctx.read_response(key).unwrap().interact_rect;
            assert!(r.is_positive());
            if i == 2 {
                assert_eq!(r.width(), 52.0);
            }
        }
        assert_eq!(app.settings.sidechain, Settings::default());
    }
}
