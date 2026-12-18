use super::*;
use crate::{
    graphite_rack::{mix_fader, mix_knob},
    midi::MidiMenu,
};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

const OVERVIEW: &str = "Pattern = one machine’s notes or hits. A scene stores all current patterns, sounds, levels, sends, FX, macros and mutes together. Transport and master level stay live.";
const ACID: Color32 = Color32::from_rgb(199, 236, 119);
const EDGE: Color32 = Color32::from_rgb(64, 72, 74);
const DIM: Color32 = Color32::from_rgb(175, 183, 178);
const INK: Color32 = Color32::from_rgb(235, 240, 236);
const WARN: Color32 = Color32::from_rgb(246, 175, 88);

#[derive(Clone, Copy)]
struct Strip(Rect);

impl Strip {
    fn r(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let sx = self.0.width() / 1300.;
        let sy = self.0.height() / 84.;
        Rect::from_min_size(self.0.min + vec2(x * sx, y * sy), vec2(w * sx, h * sy))
    }

    fn label(self, ui: &Ui, x: f32, y: f32, text: &str, color: Color32, size: f32) {
        let r = self.r(x, y, 0., 0.);
        ui.painter().text(
            r.min,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(
                (size * (self.0.width() / 1300.).min(self.0.height() / 84.)).clamp(8., 18.),
            ),
            color,
        );
    }

    fn button(self, ui: &mut Ui, area: [f32; 4], id: &str, title: &str, lit: bool) -> Response {
        let [x, y, w, h] = area;
        let r = self.r(x, y, w, h);
        let response = ui.interact(r, egui::Id::unique(("recall-unit", id)), Sense::click());
        let target = id.starts_with("target.");
        let background = if lit && target {
            Color32::from_rgb(55, 70, 46)
        } else if lit {
            ACID
        } else if response.hovered() {
            EDGE
        } else {
            Color32::from_rgb(40, 44, 43)
        };
        ui.painter().rect_filled(r, 3., background);
        ui.painter().rect_stroke(
            r,
            3.,
            Stroke::new(1., if lit && target { Color32::from_rgb(106,132,80) } else if lit { ACID } else { EDGE }),
            egui::StrokeKind::Inside,
        );
        self.label(
            ui,
            x + w / 2.,
            y + h / 2.,
            title,
            if lit && target { ACID } else if lit { Color32::BLACK } else { INK },
            12.,
        );
        if id.starts_with("scene.") {
            response.midi_menu(ui, id)
        } else {
            response
        }
    }
}

impl App {
    pub(crate) fn recall_view(&mut self, ui: &mut Ui, rect: Rect) {
        let mut scenes = std::mem::take(&mut self.scenes);
        scenes.update(self, ui);
        scenes.paint(self, ui, Strip(rect));
        scenes.remask(self);
        self.scenes = scenes;
    }
}

impl Scenes {
    fn paint(&mut self, app: &mut App, ui: &mut Ui, s: Strip) {
        let rect = s.0;
        ui.painter()
            .rect_filled(rect, 4., Color32::from_rgb(26, 30, 33));
        ui.painter()
            .rect_stroke(rect, 4., Stroke::new(1., EDGE), egui::StrokeKind::Inside);
        let label = s.r(2., 2., 121., 80.);
        ui.painter().rect_filled(label, 3., Color32::from_rgb(39, 49, 37));
        for x in [125., 470., 863., 1038.] {
            let at = s.r(x, 9., 0., 66.);
            ui.painter()
                .line_segment([at.min, at.max], Stroke::new(1., EDGE));
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.cancel(app);
            self.options = false;
        }
        s.label(ui, 62., 12., "RECALL UNIT", ACID, 15.);
        if s.button(
            ui,
            [12., 24., 100., 23.],
            "scene.store",
            if self.store == Store::Idle {
                "STORE SCENE"
            } else {
                "CANCEL"
            },
            self.store != Store::Idle,
        )
        .on_hover_text(format!("{OVERVIEW}\nChoose a number after STORE. Press twice to overwrite. Includes an audible EVOLVE preview."))
        .clicked()
        {
            self.action(app, "scene.store", 1.);
        }
        if s.button(
            ui,
            [12., 52., 100., 24.],
            "scene.recall",
            "RECALL",
            self.pending.is_none(),
        )
        .on_hover_text(format!(
            "{OVERVIEW}\nSelect a number, then RECALL. Targets and locks apply."
        ))
        .clicked()
        {
            self.request(app, false);
        }

        let status = if !self.notice.is_empty() {
            self.notice.clone()
        } else if let Some(p) = &self.pending {
            let beats = (p.due - app.scene_ticks()).max(0) as f64 / 192.;
            format!(
                "{} · {beats:.1} beats · Esc to cancel",
                if p.restore { "RETURN" } else { "QUEUED" }
            )
        } else if self.store != Store::Idle {
            "Choose a memory to save".into()
        } else if self.phrase_due.is_some() {
            "Engine / length at next bar".into()
        } else if self.bank.slot(self.selected).is_some() {
            let n = self.selected;
            let name = self.bank.names[n].trim();
            let state = if self.active != Some(n) {
                "READY"
            } else if self.modified {
                "EDITED"
            } else {
                "LIVE"
            };
            format!(
                "{:02} · {} · {state}",
                n + 1,
                if name.is_empty() { "SCENE" } else { name }
            )
        } else {
            "SCENES  ·  Patterns + mix + FX".into()
        };
        let full = ui.interact(
            s.r(135., 2., 242., 19.),
            egui::Id::unique("scene-status"),
            Sense::click(),
        );
        if full
            .on_hover_text(format!(
                "{status}\n{OVERVIEW}\nClick to name the selected scene."
            ))
            .clicked()
        {
            self.options = true;
        }
        let short = if status.chars().count() > 32 {
            status.chars().take(30).collect::<String>() + "…"
        } else {
            status
        };
        s.label(
            ui,
            256.,
            12.,
            &short,
            if self.notice.is_empty() { DIM } else { WARN },
            11.,
        );
        for i in 0..8 {
            let x = 136. + i as f32 * 30.;
            let id = format!("scene.{}", i + 1);
            let number = format!("{}", i + 1);
            let r = s.button(ui, [x, 25., 26., 29.], &id, &number, self.active == Some(i));
            if self.selected == i {
                ui.painter().rect_stroke(
                    r.rect.expand(1.),
                    3.,
                    Stroke::new(1., ACID),
                    egui::StrokeKind::Outside,
                );
            }
            if self.bank.slot(i).is_some() {
                let queued = self.pending.as_ref().is_some_and(|p| p.slot == Some(i));
                let color = if queued || self.active == Some(i) && self.modified {
                    WARN
                } else {
                    ACID
                };
                ui.painter()
                    .rect_filled(s.r(x + 3., 57., 20., 2.5), 0., color);
            }
            let name = self.bank.names[i].trim();
            let label = if self.bank.slot(i).is_none() {
                "Empty".to_string()
            } else if name.is_empty() {
                "Scene".to_string()
            } else {
                name.to_owned()
            };
            let r = r.on_hover_text(format!("{number} · {label}\nSelect, then RECALL to switch the whole mix. Click the title above to edit the name."));
            if r.clicked() {
                self.select(app, i);
            }
        }
        let temp = s
            .button(
                ui,
                [137., 63., 61., 17.],
                "memory.temp",
                "TEMP",
                self.temp_down,
            )
            .on_hover_text("Hold to recall this memory. Release to restore the previous groove.");
        let down = temp.is_pointer_button_down_on()
            && ui.input(|i| i.focused && i.pointer.primary_down())
            && ui.is_enabled();
        if down != self.temp_down {
            self.temp_down = down;
            if down {
                self.request(app, true);
            } else {
                self.return_temp(app);
            }
        }
        if s.button(ui, [203., 63., 75., 17.], "memory.undo", "UNDO", false)
            .on_hover_text("Undo the last memory overwrite")
            .clicked()
            && let Some((n, old)) = self.undo_store.take()
        {
            self.bank.write(n, old);
            self.modified = true;
            Self::mark(app);
        }
        if s.button(ui, [282., 63., 88., 17.], "memory.clear", "CANCEL", false)
            .on_hover_text("Cancel queued recall, preview, recording or auto morph")
            .clicked()
        {
            self.cancel(app);
        }
        s.label(ui, 421., 17., "QUANTIZE", DIM, 11.);
        if s.button(
            ui,
            [382., 30., 78., 30.],
            "memory.quant",
            ["NOW", "BEAT", "1 BAR", "4 BARS", "8 BARS", "16 BARS"][self.bank.quant],
            false,
        )
        .on_hover_text("Cycle recall quantization")
        .clicked()
        {
            self.bank.quant = (self.bank.quant + 1) % QUANT.len();
            Self::mark(app);
        }

        let scale = (rect.width() / 1300.).min(rect.height() / 84.);
        if s.button(
            ui,
            [481., 3., 83., 18.],
            "tab.evolve",
            "EVOLVE",
            !self.evolution.classic,
        )
        .on_hover_text("Develop the current loop in four phases. No second scene needed.")
        .clicked()
        {
            self.evolution.classic = false;
            self.auto = None;
        }
        if s.button(ui, [570., 3., 105., 18.], "tab.morph", "MORPH A/B", self.evolution.classic)
            .on_hover_text("Blend two saved scenes. PATTERN and FULL can replace notes, lengths and machine selections. Switching here ends EVOLVE.")
            .clicked()
        {
            self.stop_evolution(app, false);
            self.evolution.classic = true;
        }
        if self.evolution.classic {
            self.paint_morph(app, ui, s, scale);
        } else {
            self.paint_evolution(app, ui, s, scale);
        }
        if self.evolution.active() {
            s.label(ui, 907., 13., "PREVIEW", ACID, 12.);
            let layers = self.evolution.layers();
            for (i, label) in ["TB A", "SYN A", "TB B", "SYN B", "808", "909", "SMP"]
                .iter()
                .enumerate()
            {
                let x = 891. + (i % 2) as f32 * 36.;
                let y = 28. + (i / 2) as f32 * 14.;
                s.label(
                    ui,
                    x,
                    y,
                    label,
                    if layers[i] {
                        ACID
                    } else {
                        Color32::from_gray(123)
                    },
                    10.,
                );
            }
            ui.interact(s.r(867., 3., 82., 77.), egui::Id::unique("evolve-layers"), Sense::hover())
                .on_hover_text("Green marks the layers changing now. KEEP writes this variation. RESET removes the overlay and keeps any live edits.");
        } else {
            s.label(ui, 907., 12., "MUTATE", ACID, 13.);
            let mut amount = i32::from(self.amount);
            let w = s.r(0., 0., 50., 48.).size().min_elem();
            let k = Rect::from_center_size(s.r(907., 43., 0., 0.).min, vec2(w, w));
            if mix_knob(ui, scale, "scene.mutate", "", k, &mut amount).changed() {
                self.change_amount(app, amount as u16);
            }
            s.label(
                ui,
                907.,
                74.,
                &format!("{:.0}%", self.amount as f32 / 10.),
                INK,
                11.,
            );
        }
        for (i, (id, label)) in [
            ("scene.new", "NEW"),
            ("scene.keep", "KEEP"),
            ("scene.reset", "RESET"),
        ]
        .iter()
        .enumerate()
        {
            let hint = if self.evolution.active() {
                [
                    "New seed for the next phrase",
                    "Write the variation to the current patterns and stop EVOLVE",
                    "Return to your own patterns, including live edits",
                ]
            } else {
                [
                    "New seed for Mutate and EVOLVE",
                    "Keep this mutation",
                    "Remove this mutation",
                ]
            };
            if s.button(ui, [951., 6. + i as f32 * 25., 75., 22.], id, label, false)
                .on_hover_text(hint[i])
                .clicked()
            {
                self.action(app, id, 1.);
            }
        }
        s.label(ui, 1081., 13., "TARGET", DIM, 11.);
        if s.button(
            ui,
            [1146., 3., 139., 20.],
            "memory.locks",
            "LOCK / OPTIONS",
            self.options,
        )
        .clicked()
        {
            self.options = !self.options;
        }
        for (i, label) in NAMES.iter().enumerate() {
            let x = 1051. + (i % 4) as f32 * 60.;
            let y = 28. + (i / 4) as f32 * 26.;
            let locked = self.bank.locks[i] != 0;
            let response = s
                .button(
                    ui,
                    [x, y, 55., 22.],
                    &format!("target.{i}"),
                    label,
                    self.bank.targets[i] && self.bank.locks[i] != ALL,
                )
                .on_hover_text("Click to target. Right-click for machine and parameter locks.");
            if locked {
                ui.painter().circle_filled(
                    pos2(response.rect.right() - 3., response.rect.top() + 3.),
                    2.5,
                    WARN,
                );
            }
            if response.secondary_clicked() {
                self.options = true;
                self.target_group = i;
            }
            if response.clicked() {
                self.bank.targets[i] = !self.bank.targets[i];
                Self::mark(app);
            }
        }
        if self.options {
            self.locks(app, ui);
        }
    }

    fn paint_evolution(&mut self, app: &mut App, ui: &mut Ui, s: Strip, scale: f32) {
        let active = self.evolution.active();
        s.label(
            ui,
            765.,
            12.,
            &self.evolution.status(app.scene_ticks()),
            if active { ACID } else { DIM },
            11.,
        );
        if s.button(ui, [481., 29., 80., 25.], "scene.evolve", if active { "STOP" } else { "START" }, active)
            .on_hover_text("Preview from the next bar. Accents, gates and dynamics evolve around the original attacks. Kick, pulse and phrase lengths stay fixed. STOP or Esc restores the source.")
            .clicked()
        {
            self.toggle_evolution(app);
        }
        let mut depth = (f32::from(self.evolution.depth) * 0.999).round() as i32;
        if mix_fader(ui, scale, "scene.depth", s.r(576., 36., 178., 11.), false, &mut depth)
            .on_hover_text("Depth applies on the next change. Above 62% EVOLVE can also borrow nearby notes already in the phrase and scale.")
            .changed()
        {
            self.evolution.depth = (depth as f32 / 0.999).round() as u16;
        }
        if s.button(
            ui,
            [769., 29., 81., 25.],
            "scene.rate",
            &format!("{} BAR", self.evolution.bars()),
            false,
        )
        .on_hover_text(
            "Time between variations. Change rate to restart the interval at the next bar.",
        )
        .clicked()
        {
            self.evolution.step_rate(app);
        }
        s.label(ui, 521., 68., "LIVE LOOP", DIM, 10.);
        s.label(
            ui,
            665.,
            68.,
            &format!("DEPTH  {:.0}%", self.evolution.depth as f32 / 10.),
            INK,
            11.,
        );
        s.label(ui, 810., 68., "RATE", DIM, 10.);
    }

    fn paint_morph(&mut self, app: &mut App, ui: &mut Ui, s: Strip, scale: f32) {
        for side in 0..2 {
            let x = if side == 0 { 481. } else { 788. };
            let text = format!("{} {:02}", ["A", "B"][side], self.bank.ends[side] + 1);
            if s.button(
                ui,
                [x, 24., 62., 24.],
                ["morph.a", "morph.b"][side],
                &text,
                false,
            )
            .on_hover_text("Select a filled memory first, then assign it to this side")
            .clicked()
            {
                if self.bank.slot(self.selected).is_some() {
                    self.bank.ends[side] = self.selected;
                    self.rides = [None; 16];
                    self.auto = None;
                    self.notice.clear();
                    self.change_due = None;
                    self.phrase_due = None;
                    self.needs_morph = false;
                    Self::mark(app);
                } else {
                    self.notice = "Select a filled memory".into();
                }
            }
        }
        let mut value = (f32::from(self.morph) * 0.999).round() as i32;
        if mix_fader(
            ui,
            scale,
            "scene.morph",
            s.r(556., 31., 220., 10.),
            false,
            &mut value,
        )
        .changed()
        {
            self.move_fader(app, (value as f32 / 0.999).round() as u16);
        }
        s.label(
            ui,
            731.,
            12.,
            &format!("{:.0}%", self.morph as f32 / 10.),
            DIM,
            11.,
        );
        if s.button(
            ui,
            [481., 55., 91., 22.],
            "morph.mode",
            match self.bank.mode {
                Mode::Sound => "SOUND",
                Mode::Pattern => "PATTERN",
                Mode::Full => "FULL",
            },
            false,
        )
        .on_hover_text("Cycle SOUND / PATTERN / FULL")
        .clicked()
        {
            self.bank.mode = match self.bank.mode {
                Mode::Sound => Mode::Pattern,
                Mode::Pattern => Mode::Full,
                Mode::Full => Mode::Sound,
            };
            Self::mark(app);
        }
        if s.button(ui, [579., 55., 63., 22.], "morph.flip", "FLIP", false)
            .clicked()
        {
            self.flip(app);
        }
        if s.button(
            ui,
            [648., 55., 91., 22.],
            "morph.auto",
            "AUTO",
            self.auto.is_some(),
        )
        .clicked()
            && self.auto.take().is_none()
            && self.ready()
        {
            if app.panel.transport.playing {
                let to = if self.morph == 1000 { 0 } else { 1000 };
                self.auto = Some(Auto {
                    start: app.scene_ticks(),
                    from: self.morph,
                    to,
                    length: BARS[self.bank.bars] * 768,
                });
            } else {
                self.notice = "Start playback for AUTO".into();
            }
        }
        if s.button(
            ui,
            [745., 55., 105., 22.],
            "morph.bars",
            &format!("{} BAR", BARS[self.bank.bars]),
            false,
        )
        .clicked()
        {
            self.bank.bars = (self.bank.bars + 1) % BARS.len();
            Self::mark(app);
        }
    }

    fn locks(&mut self, app: &mut App, ui: &Ui) {
        let mut open = true;
        egui::Window::new("Recall Unit / Locks")
            .open(&mut open)
            .default_width(430.)
            .max_height(420.)
            .vscroll(true)
            .show(ui.ctx(), |ui| {
                let mut dirty = false;
                ui.horizontal(|ui| {
                    ui.strong(format!("Scene {:02}", self.selected + 1));
                    let mut name = self.bank.names[self.selected].clone();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut name)
                                .char_limit(18)
                                .hint_text("Name this scene"),
                        )
                        .changed()
                    {
                        self.bank.set_name(self.selected, &name);
                        dirty = true;
                    }
                });
                ui.label(OVERVIEW);
                ui.separator();
                ui.label("Protection always takes priority over TARGET.");
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in NAMES.iter().enumerate() {
                        ui.selectable_value(&mut self.target_group, i, *name);
                    }
                });
                let g = self.target_group;
                let flags = |ui: &mut Ui, value: &mut u8| -> bool {
                    let before = *value;
                    for (flag, title) in [(RECALL, "R"), (MUTATE, "U"), (MORPH, "M")] {
                        if ui.selectable_label(*value & flag != 0, title).clicked() {
                            *value ^= flag;
                        }
                    }
                    before != *value
                };
                ui.label("R = Recall    U = Mutate / Evolve    M = Morph");
                ui.horizontal(|ui| {
                    dirty |= flags(ui, &mut self.bank.locks[g]);
                    ui.strong("Whole machine");
                });
                ui.separator();
                ui.strong("Mutation constraints");
                ui.horizontal_wrapped(|ui| {
                    let p = &mut self.bank.guards;
                    for (name, v) in [
                        ("Kick", &mut p.kick),
                        ("Root", &mut p.root),
                        ("Scale", &mut p.scale),
                        ("Register", &mut p.register),
                        ("Density", &mut p.density),
                        ("Groove", &mut p.groove),
                    ] {
                        dirty |= ui.checkbox(v, name).changed();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(format!("Seed {}", self.bank.seed));
                    if ui
                        .add_enabled(
                            self.undo_keep.is_some() && !self.evolution.active(),
                            egui::Button::new("Undo Mutate Keep"),
                        )
                        .clicked()
                    {
                        self.reference = self.undo_keep.take();
                        self.change_amount(app, 0);
                    }
                });
                ui.separator();
                ui.label("Locked parameters");
                let mut ids = app
                    .capture_scene()
                    .controls
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>();
                ids.extend(
                    crate::studio::midi::registered_controls()
                        .iter()
                        .map(|(id, _)| id.clone())
                        .filter(|id| {
                            !crate::studio::midi::is_action(id)
                                && !id.starts_with("scene.")
                                && !id.starts_with("performance.")
                        }),
                );
                for i in 1..=4 {
                    ids.push(format!("pattern{i}.steps"));
                }
                for i in 1..=2 {
                    ids.push(format!("acidsynth{i}.steps"));
                }
                for i in 1..=8 {
                    ids.push(format!("sampler{i}.steps"));
                }
                ids.sort();
                ids.dedup();
                for id in ids.into_iter().filter(|id| music::group(id) == g) {
                    ui.push_id(&id, |ui| {
                        ui.horizontal(|ui| {
                            let mut v = *self.bank.protected.get(&id).unwrap_or(&0);
                            if flags(ui, &mut v) {
                                if v == 0 {
                                    self.bank.protected.remove(&id);
                                } else {
                                    self.bank.protected.insert(id.clone(), v);
                                }
                                dirty = true;
                            }
                            ui.label(&id);
                        });
                    });
                }
                if dirty {
                    Self::mark(app);
                }
            });
        self.options = open;
    }
}
