//! Per-instrument Studio sounds. The drum column remains stable when changing its voice.
use super::{
    App, DRUM_NAMES, INK, MACHINES, MidiMenu, Rack, Rect, Ui, VOICES_808, VOICES_909,
    accent_button, egui, fitted_button_font, mix_knob, paint_mix_knob,
};
use egui::{Align2, Id, Response, Sense, Vec2, vec2};
use orb_engine::studio::{
    iron,
    kit::{CLASSIC, FIRST_IRON, INHERIT, IRON, LAST_IRON, Lane, USER},
};
use std::sync::Arc;

const TAIL: [&str; 2] = ["studio.ch808", "studio.ride909"];

#[derive(Clone, Copy)]
enum Trim {
    Tune,
    Decay,
    Delay,
    Shift,
}
const TRIMS: [Trim; 3] = [Trim::Tune, Trim::Decay, Trim::Delay];
impl Trim {
    fn spec(self, lane: &Lane) -> (&'static str, &'static str, i32, i32, i32, i32) {
        match self {
            Self::Tune => ("tune", "TUNE", lane.tune.into(), -24, 24, 0),
            Self::Decay => ("decay", "DEC", lane.decay.into(), 0, 127, 127),
            Self::Delay => ("delay_send", "DELAY", lane.delay_send.into(), 0, 127, 0),
            // Preserve the original MIDI and Recall assignments for the Alpha 12 offset.
            Self::Shift => ("delay", "SHIFT", lane.delay_ms.into(), 0, 50, 0),
        }
    }

    fn set(self, lane: &mut Lane, v: i32) {
        match self {
            Self::Tune => lane.tune = v as i8,
            Self::Decay => lane.decay = v as u8,
            Self::Delay => lane.delay_send = v as u8,
            Self::Shift => lane.delay_ms = v as u8,
        }
    }
}

fn trim_id(row: usize, column: usize, key: &str) -> String {
    let machine = if row == 2 { "808" } else { "909" };
    format!("studio.tr{machine}.{column}.{key}")
}

pub(super) fn short_name(name: &str, n: usize) -> String {
    if name.chars().count() > n {
        format!("{}…", name.chars().take(n - 1).collect::<String>())
    } else {
        name.into()
    }
}

impl App {
    fn drum_lane(&self, row: usize, column: usize) -> &Lane {
        &self.studio.settings.kits[row - 2].lanes[column]
    }

    fn set_drum_trim(&mut self, row: usize, column: usize, trim: Trim, v: i32) {
        let lane = &mut Arc::make_mut(&mut self.studio.settings.kits[row - 2]).lanes[column];
        if matches!(trim, Trim::Delay) && v > i32::from(lane.delay_send) {
            crate::studio::midi::engage_tr_delay(&mut self.panel);
        }
        trim.set(lane, v);
        self.tr_dirty();
    }

    fn tr_dirty(&mut self) {
        self.studio.changed();
        self.doc.modified = true;
    }

    pub(super) fn drum_column(&self, row: usize) -> usize {
        if row == 2 {
            self.panel.inst808
        } else {
            self.panel.inst909
        }
    }

    fn source(&self, row: usize, column: usize) -> u8 {
        if column == 0 || self.panel.vintage {
            return CLASSIC;
        }
        let lane = self.drum_lane(row, column);
        match lane.source {
            INHERIT => {
                let clap = row == 2
                    && column == 7
                    && self.panel.switch_position("tr808.slot7_switch") != 0;
                if self.studio.settings.iron[row - 2]
                    && !clap
                    && iron::name(row - 2, column).is_some()
                {
                    IRON
                } else {
                    CLASSIC
                }
            }
            USER if lane.sample.is_none() => CLASSIC,
            s => s,
        }
    }

    pub(super) fn drum_labels(&self, row: usize, column: usize) -> (String, &'static str) {
        let native =
            if row == 2 && column == 7 && self.panel.switch_position("tr808.slot7_switch") == 0 {
                "MAR"
            } else {
                DRUM_NAMES[row - 2][column]
            };
        let name = match self.source(row, column) {
            USER => &self.drum_lane(row, column).name,
            IRON => iron::name(row - 2, column).unwrap_or(native),
            s @ FIRST_IRON..=LAST_IRON => iron::VOICES[usize::from(s - FIRST_IRON)].2,
            _ => native,
        };
        (name.to_owned(), native)
    }

    pub(super) fn is_sample(&self, row: usize, column: usize) -> bool {
        self.source(row, column) >= USER
    }

    pub(super) fn matched_iron(&self, row: usize, column: usize) -> bool {
        self.source(row, column) == IRON
    }

    fn select_drum_sound(&mut self, row: usize, column: usize, source: u8) {
        Arc::make_mut(&mut self.studio.settings.kits[row - 2]).lanes[column].source = source;
        self.tr_dirty();
    }

    fn clear_drum_sample(&mut self, row: usize, column: usize) {
        let lane = &mut Arc::make_mut(&mut self.studio.settings.kits[row - 2]).lanes[column];
        lane.sample = None;
        lane.asset = None;
        lane.name.clear();
        if lane.source == USER {
            lane.source = CLASSIC;
        }
        self.tr_dirty();
    }

    fn load_drum_kit(&mut self, row: usize, iron: bool) {
        self.studio.settings.iron[row - 2] = iron;
        for lane in &mut Arc::make_mut(&mut self.studio.settings.kits[row - 2]).lanes[1..] {
            lane.source = INHERIT;
        }
        self.tr_dirty();
    }

    pub(super) fn toggle_808_variant(&mut self, column: usize, original: bool) {
        if column == 7 && self.drum_lane(2, 7).source == IRON && !self.panel.vintage {
            // Explicit LINK overrides the shared MAR/CP switch until the user picks clap.
            self.select_drum_sound(2, 7, INHERIT);
        }
        self.panel
            .set_switch(&format!("tr808.slot{column}_switch"), u8::from(!original));
    }

    pub(super) fn drum_selector(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        column: usize,
        rect: Rect,
        compact: bool,
    ) {
        let (name, native) = self.drum_labels(row, column);
        let selected = self.drum_column(row) == column;
        let label = if compact {
            native.to_owned()
        } else {
            short_name(&name, 6)
        };
        let response = accent_button(
            ui,
            rack,
            rect,
            (row, "instrument", column),
            &label,
            selected,
            self.machine_colors(row).0,
        );
        if response.clicked() || response.secondary_clicked() {
            self.panel.select_instrument(row == 2, column);
            self.panel.focus = row;
        }
        if column == 0 {
            response.on_hover_text("Accent lane");
            return;
        }
        let tip = if self.panel.vintage {
            format!("{native} · Vintage")
        } else {
            let lane = self.drum_lane(row, column);
            let delay = lane.delay_send;
            let shift = lane.delay_ms;
            // Small underlines show exactly which voices feed the shared echo.
            if delay > 0 && self.panel.toggle_on("delay.on") {
                let w = (rect.width() * 0.45).min(16. * rack.scale);
                let center = rect.center_bottom() - vec2(0., 4. * rack.scale);
                ui.painter().rect_filled(
                    Rect::from_center_size(center, vec2(w, 2. * rack.scale)),
                    1.,
                    if selected {
                        egui::Color32::BLACK
                    } else {
                        super::FX
                    },
                );
            }
            format!(
                "{native} · {name}   /   DELAY {delay}   /   SHIFT {shift} ms\n\
                 Right-click or click again for sound controls. Drop WAV / MP3 here."
            )
        };
        let response = response.on_hover_text(tip);
        let mut target = rect;
        if !compact {
            target.min.y -= 169. * rack.scale;
        }
        self.tr_drop_target(ui, row, column, target);
        if !self.panel.vintage {
            let open = response.secondary_clicked() || (selected && response.clicked());
            self.sound_popup(&response, row, column, open);
        }
    }

    pub(super) fn sound_button(&mut self, ui: &mut Ui, rack: Rack, row: usize, rect: Rect) {
        let column = self.drum_column(row);
        let label = if self.panel.vintage {
            "VINTAGE"
        } else if column == 0 {
            "KIT"
        } else {
            "SOUND"
        };
        let response = accent_button(
            ui,
            rack,
            rect,
            (row, "track-sound"),
            label,
            !self.panel.vintage,
            self.machine_colors(row).0,
        );
        if column != 0 {
            self.tr_drop_target(ui, row, column, rect);
        }
        if self.panel.vintage {
            response.on_hover_text("Leave Vintage sound mode for Studio drum samples and timing.");
            return;
        }
        let response =
            response.on_hover_text("Choose this sound, drop WAV / MP3 or load a complete kit.");
        if rect.width() > 56. * rack.scale {
            let at = rect.right_center() - vec2(8. * rack.scale, 0.);
            let points = [vec2(-3., -2.), vec2(3., -2.), vec2(0., 2.)].map(|p| at + p * rack.scale);
            ui.painter().add(egui::Shape::convex_polygon(
                points.to_vec(),
                egui::Color32::BLACK,
                egui::Stroke::NONE,
            ));
        }
        self.sound_popup(&response, row, column, response.clicked());
    }

    fn sound_popup(&mut self, response: &Response, row: usize, column: usize, open: bool) {
        egui::Popup::from_response(response)
            .open_memory(open.then_some(egui::SetOpenCommand::Toggle))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(347.0)
            .show(|ui| self.track_menu(ui, row, column));
    }

    fn track_menu(&mut self, ui: &mut Ui, row: usize, column: usize) {
        ui.set_width(347.);
        ui.spacing_mut().item_spacing = vec2(5., 6.);
        let (name, native) = self.drum_labels(row, column);
        let color = self.machine_colors(row).0;
        ui.visuals_mut().selection.bg_fill = color.gamma_multiply(0.35);
        ui.horizontal(|ui| {
            ui.colored_label(color, format!("{}   /   {native}", MACHINES[row]));
            if name != native {
                ui.strong(short_name(&name, 20)).on_hover_text(&name);
            }
        });
        if column > 0 {
            let source = self.source(row, column);
            let lane = self.drum_lane(row, column);
            let has_sample = lane.sample.is_some();
            let sample_name = lane.name.clone();
            let mut pick = None;
            ui.horizontal(|ui| {
                // The original 808 shares each tom, rim and clap slot with a second
                // articulation. Keep both choices available even on a short FIT strip.
                if row == 2 && (3..=7).contains(&column) {
                    let titles = match column {
                        3..=5 => ["Conga", "Tom"],
                        6 => ["Clave", "Rimshot"],
                        _ => ["Maraca", "Clap"],
                    };
                    let id = format!("tr808.slot{column}_switch");
                    let pos = self.panel.switch_position(&id);
                    ui.label("Classic");
                    for (n, title) in titles.into_iter().enumerate() {
                        if ui
                            .selectable_label(source == CLASSIC && n as u8 == pos, title)
                            .clicked()
                        {
                            self.panel.set_switch(&id, n as u8);
                            pick = Some(CLASSIC);
                        }
                    }
                } else if ui
                    .selectable_label(source == CLASSIC, format!("Classic {native}"))
                    .clicked()
                {
                    pick = Some(CLASSIC);
                }
                if ui.button("Load WAV / MP3…").clicked() {
                    self.tr_pick_file(row, column);
                    ui.close();
                }
            });
            if has_sample {
                ui.horizontal(|ui| {
                    ui.label("USER");
                    if ui
                        .selectable_label(source == USER, short_name(&sample_name, 20))
                        .on_hover_text(&sample_name)
                        .clicked()
                    {
                        pick = Some(USER);
                    }
                    if ui
                        .small_button("Clear")
                        .on_hover_text("Remove this lane’s copy. The original file is untouched.")
                        .clicked()
                    {
                        self.clear_drum_sample(row, column);
                    }
                });
            }
            ui.label("IRON   /   factory sounds");
            for (group, voices) in iron::VOICES.chunks(5).enumerate() {
                ui.horizontal(|ui| {
                    for (i, &(machine, slot, title)) in voices.iter().enumerate() {
                        let same = machine == row - 2 && slot == column;
                        let key = if same {
                            IRON
                        } else {
                            FIRST_IRON + (group * 5 + i) as u8
                        };
                        let button = egui::Button::selectable(source == key, title);
                        if ui.add_sized([64., 23.], button).clicked() {
                            pick = Some(key);
                        }
                    }
                });
            }
            if let Some(key) = pick {
                self.select_drum_sound(row, column, key);
            }
            ui.separator();
            let native_kick = column == 1 && self.source(row, column) == CLASSIC;
            let fields = if native_kick { 5 } else { 4 };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.), Sense::hover());
            let w = r.width() / fields as f32;
            for k in 0..fields {
                let trim = [Trim::Tune, Trim::Decay, Trim::Delay, Trim::Shift].get(k).copied();
                let (key, name, old, lo, hi, reset) = match trim {
                    Some(t) => t.spec(self.drum_lane(row, column)),
                    None => ("impact", "IMPACT",
                        i32::from(self.studio.settings.kits[row-2].impact), 0, 127, 0),
                };
                let id = trim_id(row,column,key);
                let area=Rect::from_min_size(r.min+vec2(w*k as f32,0.),vec2(w,r.height()));
                let (resp,mut value) = super::sends::dial(ui, area, &id, old, (lo, hi), reset);
                if resp.clicked() && matches!(trim, Some(Trim::Delay)) {
                    value = if old==0 {99} else {0};
                }
                if value != old {
                    if let Some(t) = trim {
                        self.set_drum_trim(row,column,t,value);
                    } else {
                        Arc::make_mut(&mut self.studio.settings.kits[row-2]).impact = value as u8;
                        self.tr_dirty();
                    }
                }
                let (text, help) = match trim {
                    Some(Trim::Tune) => (format!("{value:+} st"), "Pitch offset"),
                    Some(Trim::Decay) => (value.to_string(), "127 preserves the original tail"),
                    Some(Trim::Delay) => (value.to_string(), "Send to DELAY. Click for 99 or off"),
                    Some(Trim::Shift) => (format!("{value} ms"), "Delay the start of each hit"),
                    None => (value.to_string(), "Original BD attack and body. Zero bypasses Impact"),
                };
                resp.on_hover_text(format!("{help}. Drag vertically. Double-click to reset."));
                let tint = if key=="delay_send" {super::FX} else {color};
                let font=egui::FontId::proportional(11.);
                ui.painter().text(area.center_top(),Align2::CENTER_TOP,name,font.clone(),tint);
                let knob=Rect::from_center_size(area.center(),Vec2::splat(43.));
                paint_mix_knob(ui, 1., knob, (value-lo) as f32/(hi-lo) as f32);
                ui.painter().text(area.center_bottom(),Align2::CENTER_BOTTOM,text,font,INK);
            }
            ui.horizontal(|ui| {
                if ui.small_button("Reset knobs").clicked() {
                    let kit = Arc::make_mut(&mut self.studio.settings.kits[row - 2]);
                    if native_kick {
                        kit.impact = 0;
                    }
                    let lane = &mut kit.lanes[column];
                    lane.tune = 0;
                    lane.decay = 127;
                    lane.delay_ms = 0;
                    lane.delay_send = 0;
                    self.tr_dirty();
                }
                ui.weak("Shift moves each hit later.");
            });
        } else {
            ui.label("Select an instrument to change its sound.");
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.colored_label(color, "WHOLE KIT");
            let hint = "Replace the sounds on this TR. Keep the pattern, timing and user samples.";
            for (iron, label) in [(false, "Load Classic"), (true, "Load Iron")] {
                if ui.button(label).on_hover_text(hint).clicked() {
                    self.load_drum_kit(row, iron);
                    ui.close();
                }
            }
        });
    }

    /// Accumulate sub-step movement in the drag so slow, fine adjustments are not lost.
    fn trim_knob(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        column: usize,
        trim: Trim,
        area: Rect,
        vertical: bool,
    ) {
        let (key, label, current, lo, hi, neutral) = trim.spec(self.drum_lane(row, column));
        let id = trim_id(row, column, key);
        let response = ui
            .interact(
                area,
                Id::unique(("tr-knob", &id, vertical)),
                Sense::click_and_drag(),
            )
            .midi_menu(ui, &id);
        let drag = response.id.with("acc");
        let mut v = current;
        if response.double_clicked() {
            v = neutral;
        } else if response.clicked() && matches!(trim, Trim::Delay) {
            v = if current == 0 { 99 } else { 0 };
        }
        if response.dragged_by(egui::PointerButton::Primary) {
            let delta = -response.drag_delta().y
                * if ui.input(|i| i.modifiers.shift) {
                    0.08
                } else {
                    (hi - lo) as f32 / 170.0
                };
            let start = if response.drag_started() {
                current as f32
            } else {
                ui.data(|d| d.get_temp::<f32>(drag))
                    .unwrap_or(current as f32)
            };
            let updated = (start + delta).clamp(lo as f32, hi as f32);
            ui.data_mut(|d| d.insert_temp(drag, updated));
            v = updated.round() as i32;
        }
        if current != v {
            self.set_drum_trim(row, column, trim, v);
        }
        let side = if vertical {
            area.width()
        } else {
            area.height().min(area.width() * 0.43)
        };
        let origin = if vertical {
            area.min
        } else {
            area.left_center() - vec2(0., side * 0.5)
        };
        let dial = Rect::from_min_size(origin, Vec2::splat(side));
        paint_mix_knob(ui, rack.scale, dial, (v - lo) as f32 / (hi - lo) as f32);
        let value = match trim {
            Trim::Tune => format!("{v:+} st"),
            Trim::Shift => format!("{v} ms"),
            Trim::Decay | Trim::Delay => v.to_string(),
        };
        let help = match trim {
            Trim::Tune => "Pitch offset from the original voice",
            Trim::Decay => "Extra tail trim. At 127 the original decay is unchanged",
            Trim::Delay => "Send to the shared DELAY. Click for 99 or off",
            Trim::Shift => "Shift each hit later",
        };
        let text = if response.dragged() {
            value.clone()
        } else if matches!(trim, Trim::Delay) && v != 0 {
            format!("DLY {v}")
        } else {
            label.into()
        };
        let rect = if vertical {
            Rect::from_center_size(
                area.center_bottom() - vec2(0., 3. * rack.scale),
                vec2(45., 16.) * rack.scale,
            )
        } else {
            Rect::from_min_max(egui::pos2(dial.right(), area.top()), area.max)
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            &text,
            fitted_button_font(ui, rect, &text, 10.5 * rack.scale, rack.scale),
            if matches!(trim, Trim::Delay) && v > 0 {
                if self.panel.toggle_on("delay.on") {
                    super::FX
                } else {
                    super::DIM
                }
            } else if v != neutral {
                self.machine_colors(row).0
            } else {
                INK
            },
        );
        response.on_hover_ui(|ui| {
            ui.label(format!("{help} · {value}"));
            if matches!(trim, Trim::Delay) {
                let on = self.panel.toggle_on("delay.on");
                let steps = self.panel.display("delay.steps").unwrap_or(3);
                let grid = if self.panel.switch_position("delay.triplet") == 0 {
                    "TRIPLET"
                } else {
                    "STRAIGHT"
                };
                let feedback = self.panel.value("delay.feedback").unwrap_or_default();
                ui.colored_label(super::FX, format!("{steps} × {grid}   /   FDBK {feedback}"));
                if !on {
                    ui.label("DELAY is off. Enable it in FX or raise this send.");
                }
                let machine = self
                    .panel
                    .value(&format!("mixer{}.delay", row + 1))
                    .unwrap_or_default();
                if machine > 0 {
                    ui.label(format!(
                        "The whole kit also sends at {machine}. Set it to zero for individual sends."
                    ));
                }
            }
            ui.small("Drag vertically. Shift for fine control. Double-click to reset.");
        });
    }

    fn level_id(row: usize, column: usize) -> String {
        let (prefix, voices) = if row == 2 {
            ("tr808", &VOICES_808)
        } else {
            ("tr909", &VOICES_909)
        };
        format!("{prefix}.{}", voices[column][0].0)
    }

    pub(super) fn quick_drum_controls(&mut self, ui: &mut Ui, rack: Rack, row: usize, area: Rect) {
        let column = self.drum_column(row);
        let w = area.width() / 5.;
        let cell = |i: usize| {
            Rect::from_min_size(
                area.min + vec2(w * i as f32, 0.),
                vec2(w - 3., area.height()),
            )
        };
        let region = cell(0);
        let side = region.height().min(region.width() * 0.45);
        let dial = Rect::from_center_size(
            region.left_center() + vec2(side * 0.5, 0.),
            Vec2::splat(side),
        );
        let label_area = Rect::from_min_max(egui::pos2(dial.right(), region.top()), region.max);
        self.rack_knob(ui, rack, &Self::level_id(row, column), "", dial);
        ui.painter().text(
            label_area.center(),
            Align2::CENTER_CENTER,
            "LEVEL",
            fitted_button_font(ui, label_area, "LEVEL", 10.5 * rack.scale, rack.scale),
            INK,
        );
        if column != 0 && !self.panel.vintage {
            for (i, trim) in TRIMS.into_iter().enumerate() {
                self.trim_knob(ui, rack, row, column, trim, cell(i + 1), false);
            }
        } else {
            let text = if column == 0 {
                "ACCENT LANE"
            } else {
                "VINTAGE SOUND"
            };
            ui.painter().text(
                cell(2).center(),
                Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(10.5 * rack.scale),
                super::DIM,
            );
        }
        self.sound_button(ui, rack, row, cell(4));
    }

    pub(super) fn rack_drum_controls(&mut self, ui: &mut Ui, rack: Rack, row: usize, y: f32) {
        let column = self.drum_column(row);
        self.sound_button(ui, rack, row, rack.rect(124., y + 7., 82., 22.));
        if column == 0 || self.panel.vintage {
            return;
        }
        let (name, native) = self.drum_labels(row, column);
        let title = if name == native {
            native.into()
        } else {
            format!("{native} / {}", short_name(&name, 14))
        };
        rack.text(ui, 331., y + 17., 11., &title, self.machine_colors(row).0);
        for (i, trim) in TRIMS.into_iter().enumerate() {
            self.trim_knob(
                ui,
                rack,
                row,
                column,
                trim,
                rack.rect(463. + i as f32 * 90., y + 5., 81., 24.),
                false,
            );
        }
    }

    pub(super) fn set_tr_send(&mut self, row: usize, column: usize, value: i32) {
        self.set_drum_trim(row, column, Trim::Delay, value);
    }

    pub(super) fn rack_delay_knob(&mut self, ui: &mut Ui, rack: Rack, row: usize, column: usize, area: Rect) {
        self.trim_knob(ui, rack, row, column, Trim::Delay, area, true);
    }

    pub(super) fn rack_sample_knobs(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        column: usize,
        x: f32,
        y: f32,
    ) {
        for (index, trim) in [Trim::Tune, Trim::Decay].into_iter().enumerate() {
            self.trim_knob(
                ui,
                rack,
                row,
                column,
                trim,
                rack.rect(x + 12., y + 75. + 40. * index as f32, 22., 40.),
                true,
            );
        }
    }
    pub(super) fn tail_knob(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        rect: Rect,
        label: &str,
    ) {
        let i = row - 2;
        let mut v = (i32::from(self.studio.settings.hat_tail[i]) * 1000 + 63) / 127;
        let response = mix_knob(ui, rack.scale, TAIL[i], label, rect, &mut v).on_hover_text(
            if self.panel.vintage {
                "Vintage sound mode uses the original fixed envelope."
            } else if row == 2 {
                "808 closed hat decay. Fully clockwise keeps the original tail."
            } else {
                "909 ride decay. Fully clockwise keeps the original tail."
            },
        );
        if response.changed() {
            self.studio.settings.hat_tail[i] = ((v * 127 + 500) / 1000) as u8;
            self.studio.changed();
            self.doc.modified = true;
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
    use egui::{Context, Event, PointerButton, Pos2, RawInput};
    use orb_engine::samples::Sample;

    #[test]
    fn studio_new_set_selects_iron_and_binds_valid_controls_for_every_drum() {
        let mut app = App::new(Panel::new(), None);
        app.studio.modern = true;
        app.new_now();
        assert!(app.studio.content);
        assert_eq!(app.studio.settings.iron, [true; 2]);
        assert_eq!(app.studio.settings.drive_model, 2);
        for column in 0..12 {
            for row in 2..=3 {
                let id = App::level_id(row, column);
                assert!(app.panel.value(&id).is_some(), "{id}");
            }
        }
        let old = app.studio.settings.kits.clone();
        let samples = Arc::new(Sample::from_audio(&[1, 2, -1]));
        let lane = &mut Arc::make_mut(&mut app.studio.settings.kits[1]).lanes[8];
        lane.import("Glass".to_owned(), samples.clone());
        lane.delay_ms = 9;
        lane.delay_send = 48;
        let old_pattern = app.panel.pattern_bytes(3);
        app.select_drum_sound(3, 3, CLASSIC);
        app.select_drum_sound(3, 4, FIRST_IRON);
        assert_eq!(app.drum_labels(3, 3).0, "LT");
        assert_eq!(app.drum_labels(3, 4).0, "SUMP");
        assert_eq!(app.drum_labels(3, 5).0, "LATCH");
        assert_eq!(app.drum_labels(3, 8).0, "Glass");
        assert_eq!(old[1].lanes[8], Lane::default());
        app.load_drum_kit(3, false);
        assert!((1..12).all(|c| app.source(3, c) == CLASSIC));
        assert_eq!(app.drum_labels(2, 3).0, "SUMP");
        assert_eq!(app.drum_lane(3, 8).delay_ms, 9);
        assert!(Arc::ptr_eq(
            app.drum_lane(3, 8).sample.as_ref().unwrap(),
            &samples
        ));
        assert_eq!(app.panel.pattern_bytes(3), old_pattern);
        app.select_drum_sound(3, 8, USER);
        let saved = app.studio.settings.kits[1].clone();
        app.clear_drum_sample(3, 8);
        let cleared = app.drum_lane(3, 8);
        assert!(cleared.sample.is_none() && cleared.asset.is_none() && cleared.name.is_empty());
        assert_eq!(cleared.source, CLASSIC);
        assert_eq!(cleared.delay_ms, 9);
        assert_eq!(cleared.delay_send, 48);
        assert!(saved.lanes[8].sample.is_some());
        app.select_drum_sound(2, 7, IRON);
        assert_eq!(app.drum_labels(2, 7).0, "LINK");
        app.toggle_808_variant(7, false);
        assert_eq!(app.drum_labels(2, 7).0, "CP");
        app.panel.vintage = true;
        assert_eq!(app.source(2, 3), CLASSIC);
    }

    fn frame(ctx: &Context, app: &mut App, fit: bool, size: Vec2, events: Vec<Event>) {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let mut out = ctx.run_ui(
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
        out.textures_delta.clear();
    }

    fn mouse(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn fit_and_rack_delay_drag_edits_only_the_active_voice() {
        for (fit, size) in [(true, vec2(1366., 768.)), (false, vec2(WIDTH, HEIGHT))] {
            let ctx = Context::default();
            let mut app = App::new(Panel::new(), None);
            app.studio.modern = true;
            app.panel.select_instrument(true, 11);
            app.panel.select_instrument(false, 8);
            frame(&ctx, &mut app, fit, size, vec![]);
            for (row, column, key) in [
                (2, 11, "studio.tr808.11.delay_send"),
                (3, 8, "studio.tr909.8.delay_send"),
            ] {
                app.panel.adopt("delay.on", 0);
                app.panel.adopt("delay.feedback", 47);
                app.panel.adopt("delay.steps", 5);
                let id = Id::unique(("tr-knob", key, false));
                let at = ctx.read_response(id).unwrap().interact_rect.center();
                let moved = at - vec2(0., 35.);
                frame(
                    &ctx,
                    &mut app,
                    fit,
                    size,
                    vec![Event::PointerMoved(at), mouse(at, true)],
                );
                frame(&ctx, &mut app, fit, size, vec![Event::PointerMoved(moved)]);
                frame(&ctx, &mut app, fit, size, vec![mouse(moved, false)]);
                assert_eq!(app.drum_lane(row, column).delay_send, 26);
                assert_eq!(app.drum_lane(row, column).delay_ms, 0);
                assert_eq!(app.drum_lane(row, 1).delay_send, 0);
                assert!(app.panel.toggle_on("delay.on"));
                assert_eq!(app.panel.display("delay.steps"), Some(5));
                assert_eq!(app.panel.value("delay.feedback"), Some(47));
                assert_eq!(app.panel.value(&format!("mixer{}.delay", row + 1)), Some(0));
                assert!(app.doc.modified);
            }
        }
    }

    #[test]
    fn short_fit_keeps_the_sound_menu_accessible() {
        let ctx = Context::default();
        let mut app = App::new(Panel::new(), None);
        app.studio.modern = true;
        let size = vec2(1160., 680.);
        frame(&ctx, &mut app, true, size, vec![]);
        for row in [2usize, 3] {
            let id = Id::unique(("graphite-button", (row, "track-sound")));
            let response = ctx.read_response(id).unwrap();
            let pos = response.interact_rect.center();
            frame(
                &ctx,
                &mut app,
                true,
                size,
                vec![Event::PointerMoved(pos), mouse(pos, true)],
            );
            frame(&ctx, &mut app, true, size, vec![mouse(pos, false)]);
            assert!(egui::Popup::is_id_open(
                &ctx,
                egui::Popup::default_response_id(&response)
            ));
            egui::Popup::close_all(&ctx);
            frame(&ctx, &mut app, true, size, vec![]);
        }
    }
}
