//! AcidSynth voice controls and the live trigger pattern from one TR instrument.
use super::super::{DRUM_NAMES, SYN, TR_808, TR_909, acid_synth::pitch_name};
use super::{
    App, BORDER, DIM, INK, SCREEN, Slot, TEAL, Ui, UserBank, egui, midi_label, module,
    rotary_control, target,
};
use crate::midi::MidiMenu;
use crate::studio::midi::acid;
use egui::{Color32, Id, RichText, Stroke};

fn tab_id(row: usize) -> Id {
    Id::unique(("acid-voice-tab", row))
}

impl App {
    pub(crate) fn open_acid_voice(ctx: &egui::Context, row: usize) {
        ctx.data_mut(|d| {
            d.insert_temp(Id::unique("graphite-edit"), Some(row));
            d.insert_temp(tab_id(row), true);
            d.insert_temp(super::preset_browser_id(row), false);
        });
    }
}

/// A copy of the selected trigger track, including any polymetric pages.
/// The UI never needs to modify the TR's own instrument selection.
#[derive(Default)]
pub(super) struct Readout {
    notes: [u8; 12],
    maracas: bool,
    playing: bool,
    trigger: (u8, u8),
    head: Option<usize>,
    hits: u64,
    length: usize,
}

impl Readout {
    pub(super) fn capture(app: &App, row: usize) -> Self {
        let gate = app.studio.settings.synth_slots[row].gater;
        let tr = if gate.source == 3 { 2 } else { 3 };
        let column = usize::from(gate.instrument.clamp(1, 11));
        let length = app.drum_length(tr).clamp(1, 64);
        let panel = &app.panel;
        let head = if !panel.transport.playing {
            None
        } else if length > 16 {
            Some(panel.transport.position.max(0) as usize / 48 % length)
        } else if tr == 2 {
            panel.playing_step808
        } else {
            panel.playing_step909
        };
        let mut hits = 0;
        for i in 0..length {
            if app.drum_step(tr, column, i) != 0 {
                hits |= 1u64 << i;
            }
        }
        Self {
            notes: panel.synth_notes[row],
            maracas: panel.switch_position("tr808.slot7_switch") == 0,
            playing: panel.transport.playing,
            trigger: (gate.source, gate.instrument),
            head,
            hits,
            length,
        }
    }

    fn label(&self, source: u8, column: u8) -> &'static str {
        if source == 3 && column == 7 && self.maracas {
            return "MAR";
        }
        DRUM_NAMES[usize::from(source != 3)][usize::from(column.clamp(1, 11))]
    }

    fn strip(&self, ui: &mut Ui, tint: Color32) {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, SCREEN);
        let inner = rect.shrink(3.0);
        let width = inner.width() / self.length.max(1) as f32;
        for i in 0..self.length {
            let start = inner.left_top() + egui::vec2(i as f32 * width, 0.0);
            let gap = if i % 4 == 3 { 4.0 } else { 2.0 };
            let step = egui::Rect::from_min_size(start, egui::vec2(width - gap, inner.height()));
            painter.rect_filled(
                step,
                1.5,
                if self.hits & (1u64 << i) != 0 {
                    tint
                } else {
                    BORDER
                },
            );
            if self.head == Some(i) {
                painter.rect_stroke(
                    step.expand(1.0),
                    2.0,
                    Stroke::new(2.0, INK),
                    egui::StrokeKind::Inside,
                );
            }
        }
        response
            .on_hover_text("Trigger steps in the current drum pattern. Edit these hits on the TR.");
    }
}

fn key(ui: &mut Ui, label: &str, active: bool, color: Color32, width: f32) -> egui::Response {
    let (paper, ink) = if active {
        (color, SCREEN)
    } else {
        (SCREEN, INK)
    };
    ui.add_sized(
        [width, 23.0],
        egui::Button::new(RichText::new(label).size(12.0).strong().color(ink))
            .fill(paper)
            .stroke(Stroke::new(1.0, if active { color } else { BORDER })),
    )
}

pub(super) fn tabs(ui: &mut Ui, row: usize, slot: &Slot, live: &Readout) -> bool {
    let id = tab_id(row);
    let mut voice = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(id))
        .unwrap_or_default();
    let g = slot.gater;
    ui.horizontal_wrapped(|ui| {
        if key(ui, "SOUND", !voice, SYN[row], 84.0).clicked() {
            voice = false;
        }
        if key(ui, "VOICE", voice, SYN[row], 84.0)
            .on_hover_text("Polyphony, patch trim and TR gater")
            .clicked()
        {
            voice = true;
        }
        let mode = if slot.patch.mono { "MONO" } else { "POLY" };
        let trim = slot.patch.trim_db;
        ui.label(
            RichText::new(format!("{mode}   {trim:+.1} dB"))
                .monospace()
                .color(INK),
        );
        let (label, color) = if g.enabled {
            let tr = if g.source == 3 { "808" } else { "909" };
            (
                format!("GATER   {tr} / {}", live.label(g.source, g.instrument)),
                TEAL,
            )
        } else {
            ("GATER   OFF".into(), DIM)
        };
        if voice {
            ui.label(RichText::new(label).monospace().color(color));
        } else if ui
            .button(RichText::new(label).monospace().color(color))
            .on_hover_text("Open VOICE to edit the gater")
            .clicked()
        {
            voice = true;
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, voice));
    ui.add_space(4.0);
    voice
}

/// Use the MIDI and main-panel transfer curves here too. Simply looking at a knob
/// must not round-trip its value (especially the log-scaled envelope times).
fn knob(
    ui: &mut Ui,
    slot: &mut Slot,
    row: usize,
    field: &str,
    name: &str,
    ink: Color32,
    bank: &UserBank,
) {
    let id = target(row, field);
    let (_, mapping) = acid::target(&id).expect("voice knob MIDI field");
    ui.vertical_centered(|ui| {
        midi_label(ui, RichText::new(name).color(INK).size(11.0), &id);
        let mut value = mapping.position(slot);
        let initial = value;
        let trim = field == "trim_db";
        let zero = if trim {
            -super::Patch::TRIM_MIN_DB / (super::Patch::TRIM_MAX_DB - super::Patch::TRIM_MIN_DB)
        } else {
            0.0
        };
        let response = rotary_control(ui, &mut value, ink, &id, zero, None);
        if response.double_clicked_by(egui::PointerButton::Primary) {
            if trim {
                // A USER preset may have its own trim. Read it without recalling
                // the other sound parameters or the main-panel layout.
                slot.patch.trim_db = if slot.user_preset.is_empty() {
                    super::PRESETS
                        .get(usize::from(slot.preset))
                        .map_or(0.0, |(_, patch)| patch.trim_db)
                } else if let Some(entry) = bank.entries.iter().find(|e| e.name == slot.user_preset)
                {
                    let mut saved = Slot::default();
                    entry.sound.recall(&mut saved, &entry.name);
                    saved.patch.trim_db
                } else {
                    0.0
                };
            } else {
                mapping.copy_value(slot, &Slot::default());
            }
        } else if initial != value {
            mapping.set_position(slot, value);
        }
        let text = if field == "glide" {
            format!("{:.0} ms", 320.0 * slot.patch.glide.powi(2))
        } else {
            mapping.display(slot)
        };
        let reset = if trim {
            "restore the preset level"
        } else {
            "reset"
        };
        response.on_hover_text(format!(
            "{}   {text}\nShift for fine adjustment. Double-click to {reset}.",
            mapping.label
        ));
        midi_label(
            ui,
            RichText::new(text).size(12.0).monospace().color(ink),
            &id,
        );
    });
}

pub(super) fn panel(ui: &mut Ui, row: usize, slot: &mut Slot, bank: &UserBank, live: &Readout) {
    let ink = SYN[row];
    module(ui, "PLAYBACK", ink, |ui| {
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.horizontal(|ui| {
                for (active, name) in [(false, "POLY"), (true, "MONO")] {
                    if key(ui, name, slot.patch.mono == active, ink, 78.0)
                        .midi_menu(ui, &target(row, "mono"))
                        .clicked()
                    {
                        slot.patch.mono = active;
                    }
                }
            });
            ui.weak(if slot.patch.mono {
                "First note only. Glide is active."
            } else {
                "4 notes per step  /  12 voices"
            });
            if key(
                ui,
                "DRIVE COMP + MONO BASS",
                slot.patch.compensated,
                ink,
                180.0,
            )
            .midi_menu(ui, &target(row, "compensated"))
            .on_hover_text("Compensate drive gain and narrow the low frequencies.")
            .clicked()
            {
                slot.patch.compensated = !slot.patch.compensated;
            }
            cols[1].columns(2, |cols| {
                let glide = if slot.patch.mono { ink } else { DIM };
                knob(&mut cols[0], slot, row, "glide", "GLIDE", glide, bank);
                knob(&mut cols[1], slot, row, "trim_db", "TRIM", ink, bank);
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("HELD").monospace().color(DIM));
            let mut notes = live.notes;
            notes.sort_unstable();
            if notes.iter().all(|n| *n == 0) {
                ui.weak("—");
            }
            for note in notes.into_iter().filter(|n| *n != 0) {
                ui.label(RichText::new(pitch_name(note)).monospace().color(ink));
            }
        });
    });
    ui.add_space(5.0);
    module(ui, "TR GATER", TEAL, |ui| {
        let gate = &mut slot.gater;
        ui.horizontal_wrapped(|ui| {
            let label = if gate.enabled {
                "GATER ON"
            } else {
                "GATER OFF"
            };
            if key(ui, label, gate.enabled, TEAL, 96.0)
                .midi_menu(ui, &target(row, "gater_enabled"))
                .clicked()
            {
                gate.enabled = !gate.enabled;
            }
            for (source, name, color) in [(3, "TR-808", TR_808), (4, "TR-909", TR_909)] {
                if key(ui, name, gate.source == source, color, 82.0)
                    .midi_menu(ui, &target(row, "gater_source"))
                    .clicked()
                {
                    gate.source = source;
                }
            }
            if gate.enabled && !live.playing {
                ui.weak("Bypassed while stopped");
            }
        });
        let tint = if gate.source == 3 { TR_808 } else { TR_909 };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let width = (ui.available_width() - 30.0) / 11.0;
            for column in 1..=11 {
                let label = live.label(gate.source, column);
                if key(ui, label, gate.instrument == column, tint, width)
                    .midi_menu(ui, &target(row, "gater_instrument"))
                    .clicked()
                {
                    gate.instrument = column;
                }
            }
        });
        live.strip(ui, if gate.enabled { tint } else { DIM });
        let valid = live.trigger == (gate.source, gate.instrument);
        if valid && live.hits == 0 {
            ui.colored_label(
                TR_808,
                "No trigger steps. Add hits on the TR or choose another instrument.",
            );
        } else {
            let caption = format!(
                "{} hits  /  {} steps     Each hit opens the synth.",
                live.hits.count_ones(),
                live.length
            );
            ui.label(RichText::new(caption).color(DIM).size(12.0));
        }
        ui.add_space(5.0);
        ui.columns(4, |cols| {
            for (col, (id, label)) in cols.iter_mut().zip([
                ("gater_depth", "DEPTH"),
                ("gater_attack_ms", "ATTACK"),
                ("gater_hold", "HOLD"),
                ("gater_release_ms", "RELEASE"),
            ]) {
                knob(col, slot, row, id, label, TEAL, bank);
            }
        });
        // Keep exact musical values reachable even when the logarithmic dial
        // or a 7-bit MIDI controller cannot land on a division.
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            const TIMES: [&str; 8] = [
                "1/128", "1/64", "1/32", "1/16", "1/8", "1/4", "1/2", "1 bar",
            ];
            ui.spacing_mut().item_spacing.x = 3.0;
            let midi = target(row, "gater_hold");
            midi_label(
                ui,
                RichText::new("HOLD SYNC").monospace().size(11.0).color(DIM),
                &midi,
            );
            let width = (ui.available_width() - 21.0) / 8.0;
            for (i, label) in TIMES.into_iter().enumerate() {
                let fraction = 2f64.powi(i as i32 - 3);
                if key(
                    ui,
                    label,
                    (slot.gater.hold - fraction).abs() < 0.00001,
                    TEAL,
                    width,
                )
                .midi_menu(ui, &midi)
                .on_hover_text("Set the hold duration in musical time.")
                .clicked()
                {
                    slot.gater.hold = fraction;
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;

    #[test]
    fn readout_uses_the_trigger_column_and_the_whole_drum_cycle() {
        let mut app = App::new(Panel::new(), None);
        app.panel.select_instrument(true, 1);
        app.panel.select_instrument(false, 2);
        for (row, tr, n, column) in [(0, 2, 7, 11), (1, 3, 64, 8)] {
            let g = &mut app.studio.settings.synth_slots[row].gater;
            g.source = (tr + 1) as u8;
            g.instrument = column as u8;
            app.drum_set_length(tr, n);
            app.drum_set_step(tr, column, n - 1, 1);
            let live = Readout::capture(&app, row);
            assert_eq!(live.length, n);
            assert_eq!(live.hits, 1u64 << (n - 1));
            assert_eq!(live.label(live.trigger.0, live.trigger.1), "CH");
            assert_eq!((app.panel.inst808, app.panel.inst909), (1, 2));
        }
    }
}
