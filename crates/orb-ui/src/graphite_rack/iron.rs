//! Studio drum sound controls. Pattern columns stay stable when switching kits.
use super::{App, DRUM_NAMES, MidiMenu, Rack, Rect, Ui, accent_button, mix_knob};

pub(super) const TAIL: [&str; 2] = ["studio.ch808", "studio.ride909"];

impl App {
    pub(super) fn iron_active(&self, row: usize) -> bool {
        !self.panel.vintage && self.studio.settings.iron[row - 2]
    }

    pub(super) fn drum_labels(&self, row: usize, column: usize) -> (&'static str, &'static str) {
        let native = DRUM_NAMES[row - 2][column];
        let maraca =
            row == 2 && column == 7 && self.panel.switch_position("tr808.slot7_switch") == 0;
        if self.iron_active(row)
            && (row != 2 || column != 7 || maraca)
            && let Some(name) = orb_engine::studio::iron::name(row - 2, column)
        {
            return (name, if maraca { "MAR" } else { native });
        }
        if maraca {
            return ("MAR", "MAR");
        }
        (native, native)
    }

    pub(super) fn drum_kit_switch(&mut self, ui: &mut Ui, rack: Rack, row: usize, rect: Rect) {
        let id = ["studio.iron808", "studio.iron909"][row - 2];
        let active = self.iron_active(row);
        let vintage = self.panel.vintage;
        let label = if vintage {
            "VINTAGE"
        } else if active {
            "IRON"
        } else {
            "CLASSIC"
        };
        let response = accent_button(
            ui, rack, rect, (row, "iron-kit"), label, active, self.machine_colors(row).0,
        )
        .midi_menu(ui, id)
        .on_hover_text(if vintage {
            "Leave Vintage sound mode to use the IRON kit."
        } else if row == 2 {
            "Switch LT, MT, HT, MAR, CB and CY between Classic and Iron. Clap stays available."
        } else {
            "Switch LT, MT, HT and CC between Classic and Iron. Kick, clap, hats and ride stay native."
        });
        if !vintage && response.clicked() {
            self.studio.settings.iron[row - 2] = !active;
            self.studio.changed();
            self.doc.modified = true;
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

    // A selected hat or ride exposes its level and decay. The percussion
    // tracks expose pitch, and selecting AC returns to the kick controls.
    pub(super) fn quick_drum_pair(&self, row: usize) -> [(&'static str, &'static str); 2] {
        let inst = if row == 2 {
            self.panel.inst808
        } else {
            self.panel.inst909
        };
        match (row, inst) {
            (2, 2) => [("tr808.sd_level", "SD"), ("tr808.sd_tone", "TONE")],
            (2, 3) => [("tr808.lt_level", "LT"), ("tr808.lt_tuning", "TUNE")],
            (2, 4) => [("tr808.mt_level", "MT"), ("tr808.mt_tuning", "TUNE")],
            (2, 5) => [("tr808.ht_level", "HT"), ("tr808.ht_tuning", "TUNE")],
            (2, 9) => [("tr808.cy_level", "CY"), ("tr808.cy_decay", "DEC")],
            (2, 10) => [("tr808.oh_level", "OH"), ("tr808.oh_decay", "DEC")],
            (2, 11) => [("tr808.ch_level", "CH"), (TAIL[0], "DEC")],
            (3, 2) => [("tr909.sd_level", "SD"), ("tr909.sd_tune", "TUNE")],
            (3, 3) => [("tr909.lt_level", "LT"), ("tr909.lt_tune", "TUNE")],
            (3, 4) => [("tr909.mt_level", "MT"), ("tr909.mt_tune", "TUNE")],
            (3, 5) => [("tr909.ht_level", "HT"), ("tr909.ht_tune", "TUNE")],
            (3, 10) => [("tr909.cc_level", "CC"), ("tr909.cc_tune", "TUNE")],
            (3, 8) => [("tr909.ch_level", "CH"), ("tr909.ch_decay", "DEC")],
            (3, 9) => [("tr909.hh_level", "OH"), ("tr909.oh_decay", "DEC")],
            (3, 11) => [("tr909.rc_level", "RC"), (TAIL[1], "DEC")],
            (2, _) => [("tr808.bd_level", "BD"), ("tr808.bd_decay", "DEC")],
            _ => [("tr909.bd_level", "BD"), ("tr909.bd_decay", "DEC")],
        }
    }
}

#[test]
fn studio_new_set_selects_iron_and_binds_valid_controls_for_every_drum() {
    let mut app = App::new(crate::model::Panel::new(), None);
    app.studio.modern = true;
    app.new_now();
    assert!(app.studio.content);
    assert_eq!(app.studio.settings.iron, [true; 2]);
    assert_eq!(app.studio.settings.drive_model, 2);
    for column in 0..12 {
        app.panel.inst808 = column;
        app.panel.inst909 = column;
        for row in 2..=3 {
            for (id, _) in app.quick_drum_pair(row) {
                assert!(TAIL.contains(&id) || app.panel.value(id).is_some(), "{id}");
            }
        }
    }
    assert_eq!(app.quick_drum_pair(2)[1], (TAIL[0], "DEC"));
    assert_eq!(app.quick_drum_pair(3)[1], (TAIL[1], "DEC"));
}
