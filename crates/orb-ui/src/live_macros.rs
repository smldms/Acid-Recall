//! Performance controls operate on existing parameter IDs. Only the resulting absolute
//! values are sent to the engine. A scene stores those values and the macro positions,
//! so loading or selecting a bank must never apply a second dose of modulation.
use crate::{
    app::App,
    behavior,
    midi::{self, Binding, Kind, MidiMenu, ValueRange},
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const LIME: Color32 = Color32::from_rgb(201, 230, 126);
const WHITE: Color32 = Color32::from_rgb(235, 239, 236);
const DARK: Color32 = Color32::from_rgb(28, 31, 31);
const EDGE: Color32 = Color32::from_rgb(62, 67, 65);
const CHAOS: &str = "performance.chaos";
const CRUSH: &str = "performance.crush";
const MUTATE: &str = "scene.mutate";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectMidi {
    pub bindings: Vec<Binding>,
    pub ranges: BTreeMap<String, ValueRange>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Route {
    id: String,
    low: f32,
    high: f32,
    curve: f32,
}

impl Route {
    fn new(id: &str, depth: f32) -> Self {
        Self {
            id: id.into(),
            low: (-depth).max(0.),
            high: depth.max(0.),
            curve: 1.,
        }
    }

    fn contribution(&self, x: f32, zero: f32) -> f32 {
        let c = self.curve.clamp(0.2, 5.);
        let y = |v: f32| v.clamp(0., 1.).powf(c);
        (self.high.clamp(0., 1.) - self.low.clamp(0., 1.)) * (y(x) - y(zero))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Control {
    name: String,
    neutral: f32,
    routes: Vec<Route>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Anchor {
    // Preserve the unsaturated input across sweeps that hit an endpoint.
    base: f32,
    last: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroBank {
    pub values: [f32; 16],
    controls: [Control; 16],
    anchors: BTreeMap<String, Anchor>,
    crush: f32,
    pub(crate) chaos: f32,
}

impl Default for MacroBank {
    fn default() -> Self {
        let knob = |name: &str, routes: &[(&str, f32)]| Control {
            name: name.into(),
            neutral: 0.,
            routes: routes
                .iter()
                .map(|(id, depth)| Route::new(id, *depth))
                .collect(),
        };
        Self {
            values: [0.; 16],
            controls: [
                knob(
                    "PRESSURE",
                    &[
                        ("tr808.bd_decay", 0.30),
                        ("tr909.bd_attack", 0.20),
                        ("studio.rumble.dirt", 0.42),
                        ("studio.rumble.depth", 0.20),
                    ],
                ),
                knob(
                    "ACID",
                    &[
                        ("tb303_1.cutoff", 0.70),
                        ("tb303_2.cutoff", 0.70),
                        ("tb303_1.reso", 0.23),
                        ("tb303_2.reso", 0.23),
                    ],
                ),
                knob(
                    "DARKNESS",
                    &[
                        ("studio.filter1", -0.36),
                        ("studio.filter2", -0.36),
                        ("studio.send1", 0.45),
                        ("studio.send2", 0.45),
                    ],
                ),
                knob(
                    "CHAOS",
                    &[
                        (CHAOS, 1.0),
                        ("tr808.sd_snappy", 0.67),
                        ("tr909.sd_snappy", 0.65),
                        ("tr909.ch_level", 0.25),
                        ("tr909.hh_level", -0.20),
                        ("mixer3.delay", 0.29),
                        ("mixer4.delay", 0.27),
                    ],
                ),
                knob(
                    "METAL",
                    &[
                        ("acidsynth1.fm_index", 0.46),
                        ("acidsynth2.fm_index", 0.46),
                        ("acidsynth1.fold", 0.54),
                        ("acidsynth2.fold", 0.54),
                        ("studio.rumble.tone", 0.23),
                    ],
                ),
                knob(
                    "TENSION",
                    &[
                        ("studio.filter1", 0.32),
                        ("studio.filter2", 0.32),
                        ("mixer1.delay", 0.5),
                        ("mixer2.delay", 0.5),
                        ("delay.feedback", 0.40),
                    ],
                ),
                knob(
                    "DESTROY",
                    &[
                        ("dist.amount", 0.6),
                        ("acidsynth1.drive", 0.52),
                        ("acidsynth2.drive", 0.52),
                        (CRUSH, 0.65),
                    ],
                ),
                knob(
                    "SPACE",
                    &[
                        ("studio.return", 0.4),
                        ("studio.width", 0.38),
                        ("acidsynth1.space", 0.49),
                        ("acidsynth2.space", 0.49),
                    ],
                ),
                knob(
                    "DRIVE",
                    &[
                        ("acidsynth1.drive", 0.64),
                        ("acidsynth2.drive", 0.64),
                        ("studio.rumble.dirt", 0.3),
                    ],
                ),
                knob(
                    "RESONANCE",
                    &[
                        ("tb303_1.reso", 0.42),
                        ("tb303_2.reso", 0.42),
                        ("acidsynth1.resonance", 0.32),
                        ("acidsynth2.resonance", 0.32),
                    ],
                ),
                knob(
                    "FREQUENCY",
                    &[("acidsynth1.cutoff", 0.66), ("acidsynth2.cutoff", 0.66)],
                ),
                knob("EVOLUTION", &[(MUTATE, 0.87)]),
                knob(
                    "INDUSTRIAL",
                    &[
                        ("studio.rumble.dirt", 0.4),
                        ("dist.shape", 0.6),
                        ("studio.rumble.pump", 0.35),
                    ],
                ),
                knob(
                    "BUILD UP",
                    &[
                        ("studio.filter3", 0.38),
                        ("studio.filter4", 0.38),
                        ("studio.filter5", 0.38),
                        ("studio.rumble.depth", -0.72),
                    ],
                ),
                knob(
                    "FEEDBACK",
                    &[("delay.feedback", 0.70), ("mixer2.delay", 0.32)],
                ),
                knob(
                    "ATMOSPHERE",
                    &[
                        ("studio.send1", 0.34),
                        ("studio.send2", 0.34),
                        ("sampler.send", 0.45),
                        ("studio.width", 0.23),
                    ],
                ),
            ],
            anchors: Default::default(),
            crush: 0.,
            chaos: 0.,
        }
    }
}

fn allowed(id: &str) -> bool {
    if matches!(id, CRUSH | MUTATE | CHAOS) {
        return true;
    }
    if id.starts_with("master.")
        || id.starts_with("transport.")
        || id.starts_with("performance.")
        || id.starts_with("scene.")
    {
        return false;
    }
    if let Some((_, f)) = crate::studio::midi::acid::target(id) {
        use crate::studio::midi::acid::Domain;
        return matches!(f.domain, Domain::Unit | Domain::Ratio | Domain::Bipolar);
    }
    matches!(midi::kind(id), Some(Kind::Knob | Kind::Fader))
        && !matches!(
            id,
            "studio.rumble.source" | "studio.rumble.cadence" | "studio.rumble.division" | "studio.rumble.preset"
        )
}

impl MacroBank {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn sanitize(&mut self) {
        for (c, v) in self.controls.iter_mut().zip(&mut self.values) {
            *v = finite(*v).clamp(0., 1.);
            c.neutral = finite(c.neutral).clamp(0., 1.);
            c.name = c
                .name
                .chars()
                .filter(|ch| !ch.is_control())
                .take(18)
                .collect();
            let mut ids = BTreeSet::new();
            c.routes.truncate(24);
            c.routes
                .retain(|r| allowed(&r.id) && ids.insert(r.id.clone()));
            for r in &mut c.routes {
                r.low = finite(r.low).clamp(0., 1.);
                r.high = finite(r.high).clamp(0., 1.);
                r.curve = finite(r.curve).clamp(0.2, 5.);
            }
        }
        self.chaos = finite(self.chaos).clamp(0., 1.);
        self.crush = finite(self.crush).clamp(0., 1.);
        self.anchors.retain(|id, a| {
            allowed(id) && a.base.is_finite() && a.base.abs() <= 17. && a.last < 128
        });
    }

    fn sum(&self, id: &str) -> f32 {
        self.controls
            .iter()
            .zip(self.values)
            .map(|(c, v)| {
                c.routes
                    .iter()
                    .filter(|r| r.id == id)
                    .map(|r| r.contribution(v, c.neutral))
                    .sum::<f32>()
            })
            .sum()
    }
    fn move_to(&mut self, slot: usize, value: f32, current: &[(String, u8)]) -> Vec<(String, u8)> {
        for (id, raw) in current {
            if self.anchors.get(id).is_none_or(|a| a.last != *raw) {
                let base = f32::from(*raw) / 127. - self.sum(id);
                self.anchors.insert(id.clone(), Anchor { base, last: *raw });
            }
        }
        self.values[slot] = finite(value).clamp(0., 1.);
        current
            .iter()
            .map(|(id, _)| {
                let offset = self.sum(id);
                let a = self.anchors.get_mut(id).expect("anchored above");
                let max = match id.as_str() {
                    "delay.feedback" => 107,
                    "tb303_1.reso"
                    | "tb303_2.reso"
                    | "acidsynth1.resonance"
                    | "acidsynth2.resonance" => 118,
                    _ => 127,
                };
                // Restore the exact previous neutral even if a manually set value exceeded our ceiling.
                let ceiling = if offset <= 0. { 127 } else { max };
                a.last = ((a.base + offset) * 127.).round().clamp(0., ceiling as f32) as u8;
                (id.clone(), a.last)
            })
            .collect()
    }
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0. }
}

impl App {
    pub(crate) fn set_live_macro(&mut self, index: usize, value: f32) {
        if index >= 16 || !value.is_finite() {
            return;
        }
        self.scenes.touch_macro(index, value);
        self.drive_macro(index, value, None);
    }

    pub(crate) fn drive_macro(
        &mut self,
        index: usize,
        value: f32,
        during_morph: Option<&crate::scenes::Bank>,
    ) {
        let bank = during_morph.unwrap_or(&self.scenes.bank);
        let current: Vec<_> = self.studio.performance_macros.controls[index]
            .routes
            .iter()
            .filter(|r| allowed(&r.id) && !bank.performance_locked(&r.id))
            // The variation layer has already run for this Morph step.
            .filter(|r| during_morph.is_none() || !matches!(r.id.as_str(), MUTATE | CHAOS))
            .filter_map(|r| {
                let raw = match r.id.as_str() {
                    CHAOS => (self.studio.performance_macros.chaos * 127.).round() as u8,
                    CRUSH => (self.studio.performance_macros.crush * 127.).round() as u8,
                    MUTATE => (self.scene_midi_value(MUTATE) * 127.).round() as u8,
                    _ => self.panel.value(&r.id)?,
                };
                Some((r.id.clone(), raw))
            })
            .collect();
        // A locked route may miss a sweep. Re-anchor on unlock instead of jumping.
        let bank = &mut self.studio.performance_macros;
        for r in &bank.controls[index].routes {
            if !current.iter().any(|(id, _)| id == &r.id) {
                bank.anchors.remove(&r.id);
            }
        }
        let edits = self
            .studio
            .performance_macros
            .move_to(index, value, &current);
        for (id, raw) in edits {
            match id.as_str() {
                MUTATE => self.scene_midi(MUTATE, f32::from(raw) / 127.),
                CHAOS => {
                    let amount = f32::from(raw) / 127.;
                    self.studio.performance_macros.chaos = amount;
                    self.scene_chaos(amount);
                }
                CRUSH => {
                    let mix = f32::from(raw) / 127.;
                    self.studio.performance_macros.crush = mix;
                    self.crush_mix(mix);
                }
                _ => {
                    let pos = behavior::knob_from_engine(i32::from(raw));
                    if midi::kind(&id) == Some(Kind::Fader) {
                        self.panel.set_fader(&id, pos);
                    } else {
                        self.panel.set_knob(&id, pos);
                    }
                }
            }
        }
        self.studio.changed();
        self.doc.modified = true;
    }

    pub(crate) fn restore_crush(&mut self) {
        self.crush_mix(finite(self.studio.performance_macros.crush).clamp(0., 1.));
    }
}

fn text(ui: &Ui, at: Pos2, s: &str, size: f32, color: Color32) {
    ui.painter().text(
        at,
        Align2::CENTER_CENTER,
        s,
        FontId::proportional(size),
        color,
    );
}

impl App {
    pub(crate) fn macros_view(&mut self, ui: &mut Ui, rect: Rect) {
        let scale = (rect.height() / 280.)
            .min(rect.width() / 760.)
            .clamp(0.7, 1.5);
        let header = 30. * scale;
        let paint = ui.painter().clone();
        paint.rect_filled(rect, 4., DARK);
        paint.rect_stroke(rect, 4., Stroke::new(1., EDGE), egui::StrokeKind::Inside);
        paint.text(
            rect.left_top() + egui::vec2(9., header / 2.),
            Align2::LEFT_CENTER,
            "PERFORMANCE MACROS",
            FontId::proportional(14. * scale),
            LIME,
        );
        paint.hline(rect.x_range(), rect.top() + header, Stroke::new(1., EDGE));
        for (i, label) in ["BANK A", "BANK B", "MIDI LEARN"].iter().enumerate() {
            let at = egui::pos2(
                rect.right() - ((2 - i) as f32 * 85. + 50.) * scale,
                rect.top() + header / 2.,
            );
            let r = Rect::from_center_size(at, egui::vec2([70., 70., 90.][i] * scale, 19. * scale));
            let hit = ui.interact(r, egui::Id::unique(("macro-pages", i)), Sense::click());
            let hit = if i < 2 {
                hit.midi_menu(ui, &format!("performance.bank{i}"))
            } else {
                hit
            };
            if hit.clicked() {
                if i == 2 {
                    self.midi.open = true;
                } else {
                    self.midi.macro_page = i;
                    self.rearm_performance_pickup();
                }
            }
            let on = i == self.midi.macro_page;
            paint.rect_filled(
                r,
                2.,
                if on {
                    LIME
                } else if hit.hovered() {
                    Color32::DARK_GRAY
                } else {
                    EDGE
                },
            );
            text(ui, at, label, 10. * scale, if on { DARK } else { WHITE });
        }
        let row = (rect.height() - header) * 0.5;
        let col = rect.width() * 0.25;
        for i in 0..8 {
            let slot = self.midi.macro_page * 8 + i;
            let name = self.studio.performance_macros.controls[slot].name.clone();
            let id = format!("performance.macro{i}");
            let center = rect.left_top()
                + egui::vec2(
                    col * ((i % 4) as f32 + 0.5),
                    header + row * ((i / 4) as f32 + 0.5),
                );
            let diameter = (row - 45. * scale).min(col * 0.66).max(16.);
            let accent = [LIME, crate::graphite_rack::FX, Color32::from_rgb(183,160,246),
                Color32::from_rgb(250,142,107)][i % 4];
            let hit = Rect::from_center_size(center, egui::vec2(col * 0.94, row * 0.97));
            let response = ui
                .interact(
                    hit,
                    egui::Id::unique(("perf-knob", i)),
                    Sense::click_and_drag(),
                )
                .midi_menu(ui, &id);
            let mut value = self.studio.performance_macros.values[slot];
            if response.double_clicked() {
                value = self.studio.performance_macros.controls[slot].neutral;
            } else if response.dragged_by(egui::PointerButton::Primary) {
                value = (value
                    - ui.input(|i| {
                        i.pointer.delta().y * if i.modifiers.shift { 0.001 } else { 0.006 }
                    }))
                .clamp(0., 1.);
            }
            if value != self.studio.performance_macros.values[slot] {
                self.set_live_macro(slot, value);
            }
            let hint = self.midi.macro_pickup_hint(&id, value);
            let label = if hint.is_empty() {
                format!("{:.0}%", value * 100.)
            } else {
                format!("{hint}  {:.0}%", value * 100.)
            };
            let font = (col / (0.7 * name.chars().count().max(1) as f32)).min(14. * scale);
            let face = Rect::from_center_size(center,egui::vec2(col-6.,row-6.));
            paint.rect_filled(face, 4., Color32::from_rgb(22,25,29));
            paint.rect_stroke(face, 4., Stroke::new(1., Color32::from_rgb(53,61,65)), egui::StrokeKind::Inside);
            text(
                ui,
                center - egui::vec2(0., row * 0.5 - 15. * scale),
                &name,
                font,
                accent,
            );
            text(
                ui,
                center + egui::vec2(0., row * 0.5 - 14. * scale),
                &label,
                12. * scale,
                WHITE,
            );
            let radius = diameter * 0.44;
            let point = |f: f32, r: f32| {
                let a = (f - 0.5) * std::f32::consts::PI * 1.5;
                center + egui::vec2(a.sin(), -a.cos()) * r
            };
            let p = ui.painter();
            p.circle_filled(
                center,
                radius - 1.,
                if response.hovered() {
                    Color32::from_gray(49)
                } else {
                    Color32::from_rgb(39,44,49)
                },
            );
            for k in 0..=20 {
                let f = k as f32 * 0.05;
                p.line_segment(
                    [point(f, radius + 2.), point(f, radius + 5. * scale)],
                    Stroke::new(0.8, Color32::GRAY),
                );
            }
            for (end, color) in [(1., EDGE), (value, accent)] {
                // A zero-length path has no normal for antialiasing.
                if end <= 0.0001 {
                    continue;
                }
                p.add(egui::Shape::line(
                    (0..=48)
                        .map(|k| point(end * k as f32 / 48., radius))
                        .collect(),
                    Stroke::new(2.4 * scale, color),
                ));
            }
            p.line_segment(
                [point(value, radius * 0.48), point(value, radius * 0.84)],
                Stroke::new(2.5 * scale, accent),
            );
            response.on_hover_ui(|ui| {
                ui.strong(&name);
                ui.small("Drag • Shift fine • Double click neutral • Right click edit / learn");
                for route in &self.studio.performance_macros.controls[slot].routes {
                    let lock = if self.performance_locked(&route.id) {
                        " [LOCK]"
                    } else {
                        ""
                    };
                    ui.label(format!(
                        "{}  {:+.0}%{lock}",
                        midi::label(&route.id),
                        100. * (route.high - route.low)
                    ));
                }
            });
        }
        if let Some(slot) = self.midi.macro_editor {
            self.edit_macro(ui.ctx(), slot);
        }
    }

    fn edit_macro(&mut self, ctx: &egui::Context, slot: usize) {
        let mut open = true;
        let mut swap = slot;
        let mut listen = self.studio.performance_macros.values[slot];
        let mut edit = self.studio.performance_macros.controls[slot].clone();
        let other_routes = self
            .studio
            .performance_macros
            .controls
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != slot)
            .flat_map(|(_, m)| m.routes.iter().map(|r| r.id.as_str()))
            .collect::<BTreeSet<_>>();
        egui::Window::new("Performance macro")
            .id(egui::Id::unique("macro-editor"))
            .open(&mut open)
            .default_width(470.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.add(
                        egui::TextEdit::singleline(&mut edit.name)
                            .char_limit(18)
                            .desired_width(160.),
                    );
                    ui.label("Move to");
                    egui::ComboBox::from_id_salt("move-macro")
                        .selected_text(format!(
                            "{}{}",
                            if slot < 8 { 'A' } else { 'B' },
                            slot % 8 + 1
                        ))
                        .show_ui(ui, |ui| {
                            for (n, c) in self.studio.performance_macros.controls.iter().enumerate()
                            {
                                ui.selectable_value(
                                    &mut swap,
                                    n,
                                    format!(
                                        "{}{}  {}",
                                        if n < 8 { 'A' } else { 'B' },
                                        n % 8 + 1,
                                        c.name
                                    ),
                                );
                            }
                        });
                });
                ui.add(egui::Slider::new(&mut edit.neutral, 0.0..=1.0).text("Neutral"));
                ui.add(egui::Slider::new(&mut listen, 0.0..=1.0).text("Listen"));
                ui.label("Relative to neutral • shared destinations sum before clipping");
                let mut remove = None;
                for (i, r) in edit.routes.iter_mut().enumerate() {
                    ui.separator();
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(midi::label(&r.id));
                            if self.performance_locked(&r.id) {
                                ui.colored_label(LIME, "LOCK");
                            }
                            if other_routes.contains(r.id.as_str()) {
                                ui.colored_label(Color32::LIGHT_YELLOW, "SHARED");
                            }
                            if ui.small_button("Remove").clicked() {
                                remove = Some(i);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut r.low)
                                    .range(0.0..=1.0)
                                    .speed(0.005)
                                    .prefix("From "),
                            );
                            ui.add(
                                egui::DragValue::new(&mut r.high)
                                    .range(0.0..=1.0)
                                    .speed(0.005)
                                    .prefix("To "),
                            );
                            if ui.button("Invert").clicked() {
                                std::mem::swap(&mut r.low, &mut r.high);
                            }
                            ui.add(
                                egui::DragValue::new(&mut r.curve)
                                    .range(0.2..=5.)
                                    .speed(0.02)
                                    .prefix("Curve "),
                            );
                        });
                    });
                }
                if let Some(i) = remove {
                    edit.routes.remove(i);
                }
                ui.separator();
                if edit.routes.len() < 24 {
                    egui::ComboBox::from_id_salt("add-route")
                        .width(300.)
                        .selected_text("+ Add destination")
                        .show_ui(ui, |ui| {
                            let mut targets = midi::targets();
                            targets.push((CRUSH.into(), Kind::Knob));
                            targets.push((CHAOS.into(), Kind::Knob));
                            for (id, _) in targets {
                                if allowed(&id)
                                    && !edit.routes.iter().any(|r| r.id == id)
                                    && ui.selectable_label(false, midi::label(&id)).clicked()
                                {
                                    edit.routes.push(Route::new(&id, 0.5));
                                }
                            }
                        });
                }
            });
        if !open {
            self.midi.macro_editor = None;
        }
        let bank = &mut self.studio.performance_macros;
        if edit != bank.controls[slot] || swap != slot {
            if edit.routes != bank.controls[slot].routes
                || edit.neutral != bank.controls[slot].neutral
            {
                bank.anchors.clear();
            }
            bank.controls[slot] = edit;
            if swap != slot {
                bank.controls.swap(slot, swap);
                bank.values.swap(slot, swap);
                self.midi.macro_editor = Some(swap);
                self.midi.macro_page = swap / 8;
                self.rearm_performance_pickup();
            }
            self.studio.changed();
            self.doc.modified = true;
        }
        if listen != self.studio.performance_macros.values[swap] {
            self.set_live_macro(swap, listen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;

    #[test]
    fn factory_destinations_exist_and_forbidden_controls_are_filtered() {
        let mut b = MacroBank::default();
        for c in &b.controls {
            for r in &c.routes {
                assert!(allowed(&r.id), "{}", r.id);
            }
        }
        let expected = b.clone();
        for id in [
            "master.fader",
            "transport.stop",
            "performance.pad15",
            "performance.macro0",
            "scene.recall",
            "made.up",
        ] {
            b.controls[0].routes.push(Route::new(id, 1.));
        }
        b.sanitize();
        assert_eq!(b, expected);
    }

    #[test]
    fn relative_sum_survives_saturation_reversal_and_project_roundtrip() {
        let mut b = MacroBank::default();
        let id = "studio.rumble.dirt".to_string();
        let mut current = vec![(id.clone(), 96)];
        current = b.move_to(0, 1., &current);
        assert_eq!(current[0].1, 127);
        current = b.move_to(8, 1., &current);
        assert_eq!(current[0].1, 127);
        let text = toml::to_string(&b).unwrap();
        let mut restored: MacroBank = toml::from_str(&text).unwrap();
        restored.sanitize();
        assert_eq!(restored, b);
        current = restored.move_to(0, 0., &current);
        current = restored.move_to(8, 0., &current);
        assert_eq!(current[0].1, 96);
    }

    #[test]
    fn destinations_drive_real_parameters_and_do_not_touch_master_or_clock() {
        let mut a = App::new(Panel::new(), None);
        a.studio_mirror();
        let master = a.panel.value("master.fader");
        let bpm = a.panel.transport.tempo_display();
        let before = a.studio.settings.filters;
        a.set_live_macro(2, 1.0);
        a.route_studio_midi();
        assert!(a.studio.settings.filters[0] < before[0]);
        assert!(a.studio.settings.filters[1] < before[1]);
        assert_eq!(a.studio.settings.filters[2..], before[2..]);
        assert_eq!(a.panel.value("master.fader"), master);
        assert_eq!(a.panel.transport.tempo_display(), bpm);
    }
}
