//! Shared kick return for Graphite and Performance, plus a small personal bank.
use crate::{app::App, midi::MidiMenu};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use orb_engine::studio::rumble::{DIVISIONS, GROOVES, KNOBS, PRESETS, Rumble};
use std::path::{Path, PathBuf};

const RUMBLE: Color32 = Color32::from_rgb(255, 171, 105);

const CADENCES: [(&str, &str); GROOVES.len() + 1] = [
    ("ROOM", "Room · no rhythmic taps"),
    ("1/16", "Gallop · three sixteenths"),
    ("1/8 T", "Triplet · two triplet eighths"),
    ("1/8", "Offbeat · one eighth"),
    ("16 + T", "Forge · sixteenth + triplet"),
];

fn factory_name(r: &Rumble) -> Option<&'static str> {
    if r.cadence == 0 {
        PRESETS.iter().find(|p| p.1 == r.values).map(|p| p.0)
    } else {
        GROOVES
            .get(usize::from(r.cadence - 1))
            .filter(|p| p.1 == r.values)
            .map(|p| p.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Library {
    sounds: std::collections::BTreeMap<String, Rumble>,
}

#[derive(Default)]
pub(super) struct Bank {
    file: Option<PathBuf>,
    entries: Library,
    name: String,
    replace: Option<String>,
    error: Option<String>,
}

fn read(path: &Path) -> Result<Library, String> {
    match std::fs::read_to_string(path) {
        Ok(data) => toml::from_str(&data).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Library::default()),
        Err(e) => Err(e.to_string()),
    }
}

impl Bank {
    fn open(&mut self, settings: Option<&Path>) {
        let Some(config) = settings else { return };
        if self.file.is_some() {
            return;
        }
        let path = config.with_file_name("rumble-user.toml");
        match read(&path) {
            Ok(data) => self.entries = data,
            Err(e) => self.error = Some(e),
        }
        self.file = Some(path);
    }

    fn save(&mut self, patch: Rumble) -> Result<(), String> {
        let path = self.file.as_deref().ok_or("Missing preferences path")?;
        let name = self.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err("Choose a 1–40 character name".into());
        }
        let mut next = read(path)?;
        if next.sounds.contains_key(&name)
            && (self.replace.as_ref() != Some(&name)
                || self.entries.sounds.get(&name) != next.sounds.get(&name))
        {
            self.replace = Some(name);
            self.entries = next;
            return Ok(());
        }
        self.replace = None;
        next.sounds.insert(name, patch);
        let text = toml::to_string(&next).map_err(|e| e.to_string())?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&tmp, text)
            .and_then(|_| std::fs::rename(&tmp, path))
            .map_err(|e| e.to_string())?;
        self.entries = next;
        Ok(())
    }

    fn choices(&mut self, ui: &mut Ui, r: &mut Rumble) {
        ui.set_min_width(170.0);
        ui.label("GROOVE · SYNC");
        let selected = factory_name(r);
        for (i, (name, _)) in GROOVES.into_iter().enumerate() {
            if ui.selectable_label(selected == Some(name), name).clicked() {
                r.apply_groove(i as u8 + 1);
                self.replace = None;
                ui.close();
            }
        }
        ui.separator();
        ui.label("ROOM");
        for (name, values) in PRESETS {
            if ui.selectable_label(selected == Some(name), name).clicked() {
                r.cadence = 0;
                r.sync = false;
                r.values = values;
                self.replace = None;
                ui.close();
            }
        }
        ui.separator();
        ui.label("USER");
        for (name, patch) in &self.entries.sounds {
            if ui
                .selectable_label(
                    patch.values == r.values && r.sync == patch.sync && r.cadence == patch.cadence,
                    name,
                )
                .clicked()
            {
                r.values = patch.values;
                r.sync = patch.sync;
                r.cadence = patch.cadence;
                r.sanitize();
                self.name = name.clone();
                self.replace = None;
                ui.close();
            }
        }
        if ui.text_edit_singleline(&mut self.name).changed() {
            self.replace = None;
        }
        let label = if self.replace.is_some() {
            "Confirm replacement"
        } else {
            "Save to USER"
        };
        if ui.button(label).clicked() {
            self.error = self.save(*r).err();
        }
        if let Some(e) = &self.error {
            ui.colored_label(Color32::LIGHT_RED, e);
        }
    }
}

fn label_button(ui: &mut Ui, area: Rect, label: &str, on: bool) -> egui::Response {
    let resp = ui.interact(area, ui.scope_id().with(label), Sense::click());
    ui.painter().rect_filled(
        area,
        2.0,
        if on {
            RUMBLE
        } else if resp.hovered() {
            Color32::from_gray(60)
        } else {
            Color32::from_rgb(43, 46, 46)
        },
    );
    ui.painter().text(
        area.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.0),
        if on {
            Color32::BLACK
        } else {
            Color32::LIGHT_GRAY
        },
    );
    resp
}

fn control(ui: &mut Ui, area: Rect, i: usize, r: &mut Rumble, bpm: f32) {
    let key = KNOBS[i];
    let id = format!("studio.rumble.{key}");
    let mut response = ui
        .interact(area, ui.scope_id().with(&id), Sense::click_and_drag())
        .midi_menu(ui, &id);
    let value = &mut r.values[i];
    if response.dragged_by(egui::PointerButton::Primary) {
        let delta = ui.input(|input| {
            -input.pointer.delta().y * if input.modifiers.shift { 0.0007 } else { 0.007 }
        });
        *value = (*value + delta).clamp(0.0, 1.0);
        response.mark_changed();
    }
    if response.double_clicked() {
        *value = match r.cadence {
            0 => PRESETS[1].1[i],
            n => GROOVES[usize::from(n - 1)].1[i],
        };
    }
    let pos = *value;
    let radius = (area.height() * 0.26)
        .min(area.width() * 0.33)
        .clamp(5.0, 21.0);
    let center = area.center_top() + vec2(0.0, radius + 2.0);
    ui.painter()
        .circle_filled(center, radius, Color32::from_rgb(35, 38, 38));
    ui.painter()
        .circle_stroke(center, radius, Stroke::new(1.0, Color32::from_gray(70)));
    let angle = |v: f32| std::f32::consts::PI * (-1.25 + 1.5 * v);
    if pos > 0.0001 {
        let arc = (0..=24)
            .map(|k| center + Vec2::angled(angle(pos * (k as f32 / 24.0))) * radius)
            .collect();
        ui.painter()
            .add(egui::Shape::line(arc, Stroke::new(1.4, RUMBLE)));
    }
    ui.painter().line_segment(
        [center, center + Vec2::angled(angle(pos)) * radius * 0.8],
        Stroke::new(1.2, Color32::WHITE),
    );
    let detail = if i == 1 && r.sync {
        format!("{} bt", DIVISIONS[r.division()])
    } else if i == 1 {
        format!("{:.0}ms", r.length_ms(bpm))
    } else {
        format!("{:.0}%", 100.0 * pos)
    };
    let title = if area.height() < 45.0 && response.hovered() {
        detail.clone()
    } else {
        key.to_ascii_uppercase()
    };
    ui.painter().text(
        center + vec2(0.0, radius + 2.0),
        Align2::CENTER_TOP,
        title,
        FontId::proportional(9.0),
        Color32::LIGHT_GRAY,
    );
    if area.height() >= 45.0 {
        ui.painter().text(
            area.center_bottom(),
            Align2::CENTER_BOTTOM,
            &detail,
            FontId::monospace(9.0),
            RUMBLE,
        );
    }
    response.on_hover_text(format!(
        "{key} • {detail}\nDrag vertically • Shift for fine adjustment"
    ));
}

impl App {
    pub(crate) fn rumble_view(&mut self, ui: &mut Ui, rect: Rect) {
        let mut r = self.studio.settings.rumble;
        r.sanitize();
        let bank = &mut self.studio.rumble_bank;
        let tempo = self.panel.transport.tempo as f32 * 0.001;
        let area = rect.shrink(6.0);
        let w = area.width();
        let top = area.top();
        let x = area.left();
        ui.painter()
            .rect_filled(rect, 4.0, Color32::from_rgb(40, 34, 31));
        ui.painter().rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, Color32::from_rgb(132, 91, 68)),
            egui::StrokeKind::Inside,
        );
        ui.scope_builder(
            egui::UiBuilder::new().id_salt("kick-rumble").max_rect(area),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(rect));
                ui.style_mut().override_font_id = Some(FontId::proportional(10.0));
                ui.spacing_mut().interact_size.y = 17.0;
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                let strip = |offset: f32, y: f32, width: f32| {
                    Rect::from_min_size(pos2(x + offset, top + y), vec2(width, 18.0))
                };
                ui.painter().text(
                    pos2(x, top + 9.0),
                    Align2::LEFT_CENTER,
                    "KICK RUMBLE",
                    FontId::proportional(12.0),
                    RUMBLE,
                );
                let cw = (w - 126.0).clamp(54.0, 110.0);
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(strip(w - cw - 40.0, 0.0, cw)),
                    |ui| {
                        egui::ComboBox::from_id_salt("rumble-cadence")
                            .width(cw)
                            .selected_text(CADENCES[usize::from(r.cadence)].0)
                            .show_ui(ui, |ui| {
                                ui.label("RHYTHM · KEEP CONTROLS");
                                for (i, (_, name)) in CADENCES.iter().enumerate() {
                                    ui.selectable_value(&mut r.cadence, i as u8, *name);
                                }
                            })
                            .response
                            .midi_menu(ui, "studio.rumble.cadence")
                            .on_hover_text("Change the kick rhythm without moving any knobs. Taps follow the tempo even with Sync off.");
                    },
                );
                if label_button(
                    ui,
                    strip(w - 36.0, 0.0, 36.0),
                    if r.enabled { "ON" } else { "OFF" },
                    r.enabled,
                )
                .midi_menu(ui, "studio.rumble.enabled")
                .clicked()
                {
                    r.enabled = !r.enabled;
                }
                let sw = (w - 9.0) * 0.25;
                for (i, label) in ["808", "909", "BOTH"].into_iter().enumerate() {
                    if label_button(
                        ui,
                        strip((sw + 3.0) * i as f32, 21.0, sw),
                        label,
                        r.source == i as u8,
                    )
                    .midi_menu(ui, "studio.rumble.source")
                    .clicked()
                    {
                        r.source = i as u8;
                    }
                }
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(strip(3.0 * (sw + 3.0), 21.0, sw)),
                    |ui| {
                        let current = if r.source < 3 {
                            "SMP".into()
                        } else {
                            format!("S{}", r.source - 2)
                        };
                        egui::ComboBox::from_id_salt("rumble-lane")
                            .width(sw)
                            .selected_text(current)
                            .show_ui(ui, |ui| {
                                for i in 0..8 {
                                    ui.selectable_value(
                                        &mut r.source,
                                        i + 3,
                                        format!("Sample {}", i + 1),
                                    );
                                }
                            });
                    },
                );
                let preset = factory_name(&r).unwrap_or("USER / EDIT");
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(strip(0.0, 42.0, w - 55.0)),
                    |ui| {
                        egui::ComboBox::from_id_salt("rumble-bank")
                            .width(w - 55.0)
                            .selected_text(preset.to_ascii_uppercase())
                            .show_ui(ui, |ui| {
                                bank.open(self.settings.file.as_deref());
                                bank.choices(ui, &mut r);
                            });
                    },
                );
                if label_button(ui, strip(w - 51.0, 42.0, 51.0), "SYNC", r.sync)
                    .midi_menu(ui, "studio.rumble.sync")
                    .on_hover_text("Sync the room decay to the tempo. Rhythmic taps always follow the tempo.")
                    .clicked()
                {
                    r.sync = !r.sync;
                }
                let n = if w >= 288.0 || area.height() < 142.0 {
                    6
                } else {
                    3
                };
                let size = vec2(w / n as f32, (area.height() - 63.0) / (6 / n) as f32);
                for i in 0..6 {
                    let start = pos2(
                        x + size.x * (i % n) as f32,
                        top + 63.0 + size.y * (i / n) as f32,
                    );
                    control(ui, Rect::from_min_size(start, size), i, &mut r, tempo);
                }
            },
        );
        if r != self.studio.settings.rumble {
            self.studio.settings.rumble = r;
            self.studio.changed();
            self.doc.modified = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn user_bank_without_rhythm_keeps_its_original_sound_and_sync() {
        let old: Library = toml::from_str(
            "[sounds.Basement]
source = 0
sync = true
values = [0.42, 0.26, 0.18, 0.23, 0.60, 0.12]",
        )
        .unwrap();
        let r = old.sounds["Basement"];
        assert_eq!(r.cadence, 0);
        assert!(r.sync);
        assert_eq!(factory_name(&r), Some("Basement"));
        let mut edited = Rumble::default();
        assert_eq!(factory_name(&edited), Some("Gallop"));
        edited.cadence = 2;
        assert_eq!(factory_name(&edited), None);
    }

    #[test]
    fn shared_rumble_bank_roundtrip_and_confirmation() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("prefs.toml");
        let mut bank = Bank::default();
        bank.open(Some(&file));
        bank.name = "Grit".into();
        let mut patch = Rumble::default();
        bank.save(patch).unwrap();
        patch.apply_groove(4);
        bank.save(patch).unwrap();
        assert_ne!(bank.entries.sounds["Grit"], patch);
        bank.save(patch).unwrap();
        let mut other = Bank::default();
        other.open(Some(&file));
        assert_eq!(other.entries.sounds["Grit"], patch);
    }
}
