//! Step keys show the stored voicing. The header instead follows the actual gated notes.
use super::super::{SYN, accent_button};
use super::{NOTES, Rack, Slot, Ui, egui, pitch_name};

fn note_list(notes: &[u8]) -> String {
    notes
        .iter()
        .copied()
        .filter(|&n| n != 0)
        .map(pitch_name)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Keep the strip compact. Chord Lab shows every held note, including overlapping gates.
pub(in crate::graphite_rack) fn chord_label(slot: &Slot, notes: &[u8; 12]) -> String {
    if !slot.enabled {
        return String::new();
    }
    let mut pitches = *notes;
    pitches.sort_unstable();
    let held = &pitches[pitches.partition_point(|&n| n == 0)..];
    if held.is_empty() {
        return String::new();
    }
    let mut label = note_list(&held[..4.min(held.len())]);
    if held.len() > 4 {
        label.push_str(&format!(" +{}", held.len() - 4));
    }
    if slot.patch.mono {
        label.insert_str(0, "MONO ");
    }
    label
}

/// Recognise complete pitch-class sets, including inversions. Double octaves add dots
/// but do not imply a third or seventh. Leave ambiguous voicings as their first pitch.
pub(in crate::graphite_rack) fn symbol(notes: [u8; 4]) -> String {
    let Some(first) = notes.into_iter().find(|&n| n != 0) else {
        return "–".to_owned();
    };
    if let Some((root, quality)) = super::super::chord_lab::identify(notes) {
        let name = NOTES[usize::from(root % 12)];
        let suffixes = [
            "", "m", "sus2", "sus4", "dim", "+", "M7", "m7", "7", "ø7", "°7", "mM7", "6", "m6",
            "add9", "madd9", "qrt",
        ];
        if let Some(suffix) = suffixes.get(quality) {
            return format!("{name}{suffix}");
        }
        return format!("{name}·{}", NOTES[usize::from((root + 7) % 12)]);
    }
    pitch_name(first)
}

pub(in crate::graphite_rack) fn step_key(
    ui: &mut Ui,
    rack: Rack,
    rect: egui::Rect,
    row: usize,
    index: usize,
    slot: &Slot,
) -> egui::Response {
    let step = slot.step(index);
    let notes = step.notes;
    let count = (0..4)
        .filter(|&i| notes[i] != 0 && !notes[..i].contains(&notes[i]))
        .count();
    let label = symbol(notes);
    let response = accent_button(
        ui,
        rack,
        rect,
        (row, "acid-step", index),
        &label,
        count > 0,
        SYN[row],
    );
    if count > 1 && rect.height() >= 16.0 {
        let dx = (rect.width() / (count + 1) as f32).min(5.5);
        let y = rect.bottom() - (rect.height() * 0.14).clamp(2.5, 5.0);
        for i in 0..count {
            let x = rect.center().x + dx * (i as f32 - (count - 1) as f32 * 0.5);
            let ink = if slot.patch.mono && i != 0 {
                egui::Color32::from_black_alpha(65)
            } else {
                egui::Color32::from_gray(21)
            };
            ui.painter()
                .circle_filled(egui::pos2(x, y), (dx * 0.28).min(1.45), ink);
        }
    }
    response.on_hover_ui(|ui| {
        ui.strong(format!("Step {}   {}", index + 1, note_list(&notes)));
        if count > 0 {
            ui.label(format!(
                "Gate   {} steps",
                usize::from(step.gate_steps).min(slot.step_count())
            ));
        }
        if slot.patch.mono && count > 1 {
            ui.label("MONO plays the first note. Select POLY in Chord Lab to hear the chord.");
        }
        ui.small("Click to edit in Chord Lab");
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_distinguish_inversions_octaves_and_minor_sevenths() {
        assert_eq!(symbol([50, 53, 57, 60]), "Dm7");
        assert_eq!(symbol([53, 57, 60, 62]), "Dm7");
        assert_eq!(symbol([50, 57, 62, 69]), "D·A");
        assert_eq!(symbol([50, 57, 62, 65]), "Dm");
        assert_eq!(symbol([50, 0, 62, 0]), "D3");
        assert_eq!(symbol([0; 4]), "–");
    }

    #[test]
    fn strip_shows_held_gates_not_the_pattern_under_the_cursor() {
        let mut slot = Slot::default();
        slot.enabled = true;
        let mut voices = [0; 12];
        assert_eq!(chord_label(&slot, &voices), "");
        voices[8..].copy_from_slice(&[50, 60, 53, 57]);
        assert_eq!(chord_label(&slot, &voices), "D3 F3 A3 C4");
        voices[0] = 62;
        assert_eq!(chord_label(&slot, &voices), "D3 F3 A3 C4 +1");
        slot.enabled = false;
        assert_eq!(chord_label(&slot, &voices), "");
    }
}
