//! Step selection, voicing construction and manual polyphonic note entry.
use super::{egui, App, Ui, ACID};
use super::acid_synth::{RATES, phrase_length_picker, pitch_name, symbol};

const CHORDS: &[(&str, &[i16])] = &[
    ("Major", &[0, 4, 7]), ("Minor", &[0, 3, 7]),
    ("Sus2", &[0, 2, 7]), ("Sus4", &[0, 5, 7]),
    ("Diminished", &[0, 3, 6]), ("Augmented", &[0, 4, 8]),
    ("Major 7", &[0, 4, 7, 11]), ("Minor 7", &[0, 3, 7, 10]),
    ("Dominant 7", &[0, 4, 7, 10]), ("Half-diminished", &[0, 3, 6, 10]),
    ("Diminished 7", &[0, 3, 6, 9]), ("Minor-major 7", &[0, 3, 7, 11]),
    ("Major 6", &[0, 4, 7, 9]), ("Minor 6", &[0, 3, 7, 9]),
    ("Add9", &[0, 4, 7, 14]), ("Minor add9", &[0, 3, 7, 14]),
    ("Quartal", &[0, 5, 10, 15]), ("Power fifth", &[0, 7]),
];

// Pitch-class equality keeps the same name when voices are doubled at octaves.
// Search qualities before roots so, e.g., Dm7/F has the same label as Dm7.
pub(super) fn identify(notes: [u8; 4]) -> Option<(u8, usize)> {
    let mask = notes.iter().filter(|&&n| n != 0).fold(0u16, |m, n| m | 1 << (n % 12));
    if mask.count_ones() < 2 { return None; }
    for (quality, &(_, intervals)) in CHORDS.iter().enumerate() {
        if mask.count_ones() as usize != intervals.len() { continue; }
        for root in notes.into_iter().filter(|&n| n != 0) {
            let pcs = intervals.iter().fold(0u16, |m, i| m | 1 << ((i16::from(root) + i) % 12));
            if mask == pcs { return Some((root, quality)); }
        }
    }
    None
}

#[derive(Clone, Copy, Default)]
enum Spread { #[default] Close, Open, Drop2 }

const SPREADS: [(&str, Spread); 3] = [
    ("Close", Spread::Close), ("Open", Spread::Open), ("Drop 2", Spread::Drop2),
];

#[derive(Clone, Copy)]
struct Builder { root: u8, quality: usize, inversion: usize, spread: usize, octave: u8 }

impl Default for Builder {
    fn default() -> Self { Self { root: 48, quality: 1, inversion: 0, spread: 0, octave: 4 } }
}

impl Builder {
    /// Follow the selected step without rewriting it, including custom octave doublings.
    fn follow(&mut self, notes: [u8; 4]) {
        let Some(first) = notes.into_iter().find(|&n| n != 0) else { return };
        self.octave = (first / 12).min(9);
        let Some((root, quality)) = identify(notes) else {
            self.root = first;
            return;
        };
        let intervals = CHORDS[quality].1;
        self.quality = quality;
        self.root = root;
        self.inversion = 0;
        self.spread = 0;
        for shift in [0, -12, 12, -24] {
            let key = i16::from(root) + shift;
            if !(1..=127).contains(&key) { continue; }
            for inversion in 0..intervals.len() {
                for (i, &(_, spread)) in SPREADS.iter().enumerate() {
                    if voicing(key as u8, intervals, inversion, spread) == Some(notes) {
                        self.root = key as u8;
                        self.inversion = inversion;
                        self.spread = i;
                        return;
                    }
                }
            }
        }
    }
}

fn voicing(root: u8, intervals: &[i16], inversion: usize, spread: Spread) -> Option<[u8; 4]> {
    let mut notes = [0i16; 4];
    let count = intervals.len();
    for (note, interval) in notes.iter_mut().zip(intervals) { *note = i16::from(root) + interval; }
    for _ in 0..inversion.min(count - 1) {
        while notes[0] <= notes[count - 1] { notes[0] += 12; }
        notes[..count].rotate_left(1);
    }
    match spread {
        Spread::Close => {}
        Spread::Open => notes[1] += 12,
        Spread::Drop2 => notes[count - 2] -= 12,
    }
    notes[..count].sort_unstable();
    if notes[..count].iter().any(|n| !(1..=127).contains(n)) { return None; }
    Some(notes.map(|n| n as u8))
}

fn toggle_note(notes: &mut [u8; 4], pitch: u8) -> bool {
    if pitch == 0 || pitch > 127 { return false; }
    if notes.contains(&pitch) {
        for note in notes.iter_mut().filter(|n| **n == pitch) { *note = 0; }
    } else if let Some(space) = notes.iter_mut().find(|n| **n == 0) {
        *space = pitch;
    } else {
        return false;
    }
    notes.sort_by_key(|n| if *n == 0 { u8::MAX } else { *n });
    true
}

fn pitches(notes: &[u8; 4]) -> String {
    let names = notes.iter().copied().filter(|n| *n != 0).map(pitch_name).collect::<Vec<_>>();
    if names.is_empty() { "Rest".to_owned() } else { names.join("  ") }
}

fn combo(ui: &mut Ui, id: &str, selected: &mut usize, labels: impl Iterator<Item = &'static str> + Clone) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(labels.clone().nth(*selected).unwrap_or_default())
        .show_ui(ui, |ui| {
            for (index, label) in labels.enumerate() { ui.selectable_value(selected, index, label); }
        });
}

/// White keys receive the full height, with shorter black keys above them.
fn keyboard(ui: &mut Ui, octave: u8, notes: &mut [u8; 4], accent: egui::Color32) -> bool {
    let (area, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 74.0), egui::Sense::click());
    let key_width = area.width() / 14.0;
    let pointer = response.interact_pointer_pos();
    let mut hit = None;
    for black in [false, true] {
        let mut whites = 0;
        for semitone in 0..24 {
            let pitch = octave * 12 + semitone;
            let is_black = matches!(semitone % 12, 1 | 3 | 6 | 8 | 10);
            let x = whites as f32;
            if !is_black { whites += 1; }
            if black != is_black { continue; }
            let (left, width, height) = if black { (x - 0.31, 0.62, 0.62) } else { (x, 1.0, 1.0) };
            let key = egui::Rect::from_min_size(
                area.min + egui::vec2(left * key_width, 0.0),
                egui::vec2((width * key_width - 1.0).max(1.0), area.height() * height),
            );
            let available = (1..=127).contains(&pitch);
            let active = available && notes.contains(&pitch);
            let fill = if !available { egui::Color32::from_gray(62) } else if active { accent } else if black { egui::Color32::from_gray(46) } else { egui::Color32::from_gray(194) };
            ui.painter().rect_filled(key, 2.0, fill);
            if available && (pitch % 12 == 0 || active) {
                let ink = if black && !active { egui::Color32::WHITE } else { egui::Color32::BLACK };
                ui.painter().text(key.center_bottom() - egui::vec2(0.0, 3.0), egui::Align2::CENTER_BOTTOM,
                    pitch_name(pitch), egui::FontId::monospace(10.0), ink);
            }
            if pointer.is_some_and(|p| key.contains(p)) { hit = available.then_some(pitch); }
        }
    }
    response.clicked() && hit.is_some_and(|pitch| toggle_note(notes, pitch))
}

impl App {
    pub(super) fn acid_chord_editor(&mut self, ui: &mut Ui, row: usize, id: egui::Id) {
        let slot = &mut self.studio.settings.synth_slots[row];
        let selected_id = egui::Id::unique(("acid-selected-step", row));
        let page_id = egui::Id::unique(("acid-page", row));
        let builder_id = egui::Id::unique(("acid-chord-builder", row));
        let mut index = ui.ctx().data(|d| d.get_temp::<usize>(selected_id)).unwrap_or(0);
        let mut builder = ui.ctx().data(|d| d.get_temp::<Builder>(builder_id)).unwrap_or_default();
        let mut changed = false;
        let mut audition = None;
        let mut open = true;
        let mut generate_chords = false;
        let mut generate_tbs = false;
        let mut generate_pad = false;
        let notice = id.with(("sustained-pad", row));
        egui::Window::new(format!("ACID SYNTH {}    /    CHORD LAB", ["A", "B"][row]))
            .id(egui::Id::unique(("chord-window", row))).open(&mut open).vscroll(true)
            .default_size(egui::vec2(566.0, 508.0)).min_width(350.0)
            .default_pos(ui.ctx().content_rect().center() - egui::vec2(283., 254.)).show(ui.ctx(), |ui| {
                let ink = super::SYN[row];
                ui.visuals_mut().selection.bg_fill = ink.gamma_multiply(0.35);
                ui.visuals_mut().override_text_color = Some(super::INK);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("VOICE").monospace().strong().color(ink));
                    changed |= ui.selectable_value(&mut slot.patch.mono, false, "POLY")
                        .on_hover_text("Play up to four notes per step. Held steps can overlap.").changed();
                    changed |= ui.selectable_value(&mut slot.patch.mono, true, "MONO")
                        .on_hover_text("Keep all notes in the step, play the first one only.").changed();
                    if !slot.enabled {
                        if ui.button("Enable synth").clicked() {
                            slot.set_synth_active(true);
                            changed = true;
                        }
                    } else if !slot.sequence_enabled && ui.button("Keys only · Enable sequence").clicked() {
                        slot.sequence_enabled = true;
                        changed = true;
                    }
                    if slot.patch.mono {
                        ui.colored_label(super::TR_808, "Only the first note plays");
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("HELD ").monospace().strong().color(ink));
                    let mut held = self.panel.synth_notes[row];
                    held.sort_unstable();
                    if !slot.enabled {
                        ui.weak("Synth off");
                    } else if held.iter().all(|&n| n == 0) {
                        ui.weak("No keys held");
                    } else {
                        for note in held.into_iter().filter(|&n| n != 0) {
                            ui.label(egui::RichText::new(pitch_name(note)).monospace().strong().color(ink));
                        }
                    }
                }).response.on_hover_text("Held MIDI notes from the synth engine, before the mixer.");
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label("Phrase");
                    changed |= phrase_length_picker(ui, slot, 76.0);
                    ui.label("Step rate");
                    let current = slot.ticks_per_step();
                    let rate = RATES.iter().find(|(ticks,_)| *ticks == current)
                        .map(|&(_, label)| label.to_owned()).unwrap_or_else(|| format!("{current} ticks"));
                    egui::ComboBox::from_id_salt("chord-step-rate").selected_text(rate).width(54.0)
                        .show_ui(ui, |ui| {
                            for (ticks, label) in RATES {
                                if ui.selectable_label(current == ticks, label).clicked() && ticks != current {
                                    slot.set_step_rate(ticks);
                                    changed = true;
                                }
                            }
                        });
                });
                ui.horizontal_wrapped(|ui| {
                    generate_chords = ui.button("Chords from TBs")
                        .on_hover_text("Generate chords for this AcidSynth from both TB patterns. Hidden TB lines adapt to the result.").clicked();
                    generate_pad = ui.button("4-bar pad from TBs")
                        .on_hover_text("Replace this synth phrase with two sustained chords matched to active TB notes and tuning. Try an Atmos preset. Undo with Undo Random.").clicked();
                    generate_tbs = ui.button("TBs from chords")
                        .on_hover_text("Generate TB A and B from this chord phrase, including any TB hidden behind AcidSynth.").clicked();
                });
                if let Some(msg) = ui.ctx().data(|d| d.get_temp::<&'static str>(notice)) {
                    ui.small(msg);
                }
                let total = slot.step_count();
                index = index.min(total - 1);
                let pages = total.div_ceil(16);
                let mut page = index / 16;
                ui.horizontal(|ui| {
                    if ui.add_enabled(page > 0, egui::Button::new("‹")).clicked() { page -= 1; }
                    ui.label("Page");
                    let mut page_number = page + 1;
                    if ui.add(egui::DragValue::new(&mut page_number).range(1..=pages)).changed() { page = page_number - 1; }
                    ui.label(format!("/ {pages}"));
                    if ui.add_enabled(page + 1 < pages, egui::Button::new("›")).clicked() { page += 1; }
                    ui.separator();
                    ui.label(format!("Step {} / {}", index + 1, total));
                });
                index = (page * 16 + index % 16).min(total - 1);
                let playhead = (slot.enabled && slot.sequence_enabled && self.panel.transport.playing).then(|| {
                    self.panel.transport.position.max(0) as usize / usize::from(slot.ticks_per_step()) % total
                });
                let size = egui::vec2(((ui.available_width() - 24.) / 8.).floor(), 36.);
                egui::Grid::new(("chord-grid", row)).num_columns(8).spacing([3.0, 3.0]).show(ui, |ui| {
                    for i in page * 16..((page + 1) * 16).min(total) {
                        let notes = slot.step(i).notes;
                        let label = format!("{:02}\n{}", i + 1, symbol(notes));
                        let color = if i == index { egui::Color32::BLACK }
                            else if notes == [0; 4] { super::DIM } else { ink };
                        let fill = if i == index { ink } else { egui::Color32::from_gray(38) };
                        let button = egui::Button::new(egui::RichText::new(label).color(color))
                            .fill(fill).stroke(if playhead == Some(i) {
                                egui::Stroke::new(2., ACID)
                            } else { egui::Stroke::NONE });
                        if ui.add_sized(size, button).on_hover_text(pitches(&notes)).clicked() { index = i; }
                        if i % 8 == 7 { ui.end_row(); }
                    }
                });
                let original = slot.step(index);
                let mut step = original;
                let follow_id = builder_id.with("selection");
                let selection = (index, original.notes);
                if ui.data(|d| d.get_temp::<(usize, [u8; 4])>(follow_id)) != Some(selection) {
                    builder.follow(original.notes);
                    ui.data_mut(|d| d.insert_temp(follow_id, selection));
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("BUILD").monospace().strong().color(ink));
                    ui.label("Root");
                    ui.add(egui::DragValue::new(&mut builder.root).range(1..=127)
                        .custom_formatter(|v, _| pitch_name(v as u8)).custom_parser(super::acid_synth::parse_pitch));
                    combo(ui, "quality", &mut builder.quality, CHORDS.iter().map(|x| x.0));
                    let intervals = CHORDS[builder.quality].1;
                    builder.inversion = builder.inversion.min(intervals.len() - 1);
                    combo(ui, "inversion", &mut builder.inversion, ["Root position", "1st inversion", "2nd inversion", "3rd inversion"].into_iter().take(intervals.len()));
                    combo(ui, "spread", &mut builder.spread, SPREADS.iter().map(|x| x.0));
                });
                let chord = voicing(builder.root, CHORDS[builder.quality].1, builder.inversion, SPREADS[builder.spread].1);
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(chord.is_some(), egui::Button::new("Apply chord")).clicked() && let Some(notes) = chord {
                        step.notes = notes;
                        audition = Some(notes);
                        builder.octave = (notes[0] / 12).min(9);
                    }
                    if ui.add_enabled(slot.enabled && chord.is_some(), egui::Button::new("Preview")).clicked() { audition = chord; }
                    ui.label(chord.as_ref().map(pitches).unwrap_or_else(|| "Outside MIDI range".into()));
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("STEP {:02}", index + 1)).monospace().strong().color(ink));
                    ui.strong(format!("{}    {}", symbol(step.notes), pitches(&step.notes)));
                    if ui.add_enabled(slot.enabled && step.notes.iter().any(|n| *n != 0), egui::Button::new("Play")).clicked() { audition = Some(step.notes); }
                    if ui.button("Clear notes").clicked() { step.notes = [0; 4]; }
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(builder.octave > 0, egui::Button::new("−")).clicked() { builder.octave -= 1; }
                    ui.label(format!("Keyboard octave {}", i16::from(builder.octave) - 1));
                    if ui.add_enabled(builder.octave < 9, egui::Button::new("+")).clicked() { builder.octave += 1; }
                });
                if keyboard(ui, builder.octave, &mut step.notes, ink) { audition = Some(step.notes); }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Gate");
                    ui.add(egui::DragValue::new(&mut step.gate_steps).range(1..=2048).suffix(" steps"));
                    if usize::from(step.gate_steps) > total { ui.label(format!("Plays for {total} steps in this phrase")); }
                    for length in [1, 2, 4, 8, 16] {
                        if ui.small_button(length.to_string()).clicked() { step.gate_steps = length; }
                    }
                });
                if original != step { *slot.step_mut(index) = step; changed = true; }
            });
        ui.ctx().data_mut(|d| {
            d.insert_temp(builder_id, builder);
            d.insert_temp(selected_id, index);
            d.insert_temp(page_id, index / 16);
            if !open { d.insert_temp(id, None::<usize>); }
        });
        if changed { self.studio.changed(); self.doc.modified = true; }
        if generate_pad {
            let msg = self.sustained_pad_from_tbs(row);
            ui.ctx().data_mut(|d| d.insert_temp(notice, msg));
        } else if !open || generate_chords || generate_tbs || changed {
            ui.ctx().data_mut(|d| d.remove::<&'static str>(notice));
        }
        if generate_chords { self.linked_chords_from_tbs(row); }
        if generate_tbs { self.linked_tbs_from_chords(row); }
        if let (Some(notes), Some(link)) = (audition, &mut self.link) {
            link.effect_command(orb_player::Command::AcidLive {
                slot: row, event: orb_engine::studio::acid_live::Event::Audition { notes, frames: 2 * 44_100 },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_lab_generation_preserves_the_shared_steps_or_bars_and_rate() {
        use crate::model::Panel;
        use orb_engine::studio::acid_synth::PhraseLength;

        fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
            fn collect(shape: &egui::Shape, found: &mut Vec<(String, egui::Pos2)>) {
                match shape {
                    egui::Shape::Text(t) => found.push((t.galley.text().into(), t.galley.rect.translate(t.pos.to_vec2()).center())),
                    egui::Shape::Vec(v) => { for s in v { collect(s, found); } }
                    _ => {}
                }
            }
            let mut out = ctx.run_ui(egui::RawInput {
                events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 850.0))),
                ..Default::default()
            }, |ui| app.acid_chord_editor(ui, 1, egui::Id::unique("acid-chord-editor")));
            let mut found = Vec::new();
            for clipped in &out.shapes { collect(&clipped.shape, &mut found); }
            out.textures_delta.clear();
            found
        }
        for (length, display) in [(PhraseLength::Steps(32), "32 steps"), (PhraseLength::Bars(4), "4 bars")] {
            let ctx = egui::Context::default();
            let mut app = App::new(Panel::new(), None);
            app.random_pattern_with_seed(0, 31);
            app.generator.clear_undo();
            let slot = &mut app.studio.settings.synth_slots[1];
            slot.enabled = true;
            slot.set_length(length);
            slot.set_step_rate(96);
            app.generator.options.link_tb = false;
            frame(&ctx, &mut app, vec![]);
            for action in ["Chords from TBs", "TBs from chords"] {
                let labels = frame(&ctx, &mut app, vec![]);
                assert!(labels.iter().any(|(s,_)| s == display));
                assert!(labels.iter().any(|(s,_)| s == "1/8"));
                let pos = labels.iter().find(|(s,_)| s == action).unwrap().1;
                frame(&ctx, &mut app, vec![egui::Event::PointerMoved(pos)]);
                for pressed in [true,false] {
                    frame(&ctx, &mut app, vec![egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default(),
                    }]);
                }
                let slot = &app.studio.settings.synth_slots[1];
                assert_eq!((slot.length, slot.ticks_per_step()), (length, 96));
                assert!(app.undo_random(), "{action} must work with LINK off");
            }
        }
    }

    #[test]
    fn inversions_preserve_pitch_classes_and_ascending_order() {
        assert_eq!(voicing(48, CHORDS[7].1, 1, Spread::Close), Some([51,55,58,60]));
        assert_eq!(voicing(48, &[0,4,7,14], 1, Spread::Close), Some([52,55,62,72]));
        assert_eq!(voicing(48, &[0,4,7,11], 0, Spread::Drop2), Some([43,48,52,59]));
        assert_eq!(voicing(124, &[0,3,7], 0, Spread::Close), None);
    }

    #[test]
    fn builder_follows_a_selected_inversion_without_touching_the_notes() {
        let mut builder = Builder::default();
        for notes in [[50,53,57,60], [53,57,60,62], [43,48,52,59]] {
            builder.follow(notes);
            assert_eq!(voicing(builder.root, CHORDS[builder.quality].1,
                builder.inversion, SPREADS[builder.spread].1), Some(notes));
        }
        builder.follow([50,57,62,69]);
        assert_eq!((builder.root, CHORDS[builder.quality].0), (50, "Power fifth"));
    }

    #[test]
    fn manual_edit_supports_removal_and_enforces_four_voices() {
        let mut notes = [60,64,67,71];
        assert!(!toggle_note(&mut notes, 74));
        assert!(toggle_note(&mut notes, 64));
        assert!(toggle_note(&mut notes, 74));
        assert_eq!(notes, [60,67,71,74]);
        assert!(!toggle_note(&mut notes, 0));
    }
}
