//! Native, spacious Graphite rack. Controls retain the existing Panel event routes.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::app::App;
use crate::layout;
use crate::midi::MidiMenu;

mod acid_synth;
mod drum_brush;
#[cfg(test)]
mod drop_tests;
mod polymeter;
mod iron;
mod sends;
mod stage;
pub(crate) use stage::Stage;
mod chord_lab;
mod sound_editor;

pub const WIDTH: f32 = 1760.0;
#[cfg(test)]
pub const HEIGHT: f32 = 1300.0;
const ACID: Color32 = Color32::from_rgb(199, 236, 119);
const INK: Color32 = Color32::from_rgb(239, 242, 242);
const DIM: Color32 = Color32::from_rgb(169, 178, 181);
const FACE: Color32 = Color32::from_rgb(26, 29, 32);
const BORDER: Color32 = Color32::from_rgb(65, 72, 76);
// The identity strip follows the audible layer(s), independently of the editor in front.
// Mute, solo, step accents and transport keep their existing status colors.
const TB: [Color32; 2] = [ACID, Color32::from_rgb(78, 219, 193)];
const SYN: [Color32; 2] = [
    Color32::from_rgb(112, 189, 252),
    Color32::from_rgb(185, 162, 255),
];
const TR_808: Color32 = Color32::from_rgb(255, 180, 71);
const TR_909: Color32 = Color32::from_rgb(255, 115, 93);
pub(crate) const SAMPLER: Color32 = Color32::from_rgb(241, 145, 201);

impl App {
    fn machine_colors(&self, row: usize) -> (Color32, Option<Color32>) {
        match row {
            0 | 1 => {
                let slot = &self.studio.settings.synth_slots[row];
                match (slot.tb_active(), slot.enabled) {
                    (true, true) => (TB[row], Some(SYN[row])),
                    (false, true) => (SYN[row], None),
                    (false, false) if slot.editing_synth() => (SYN[row], None),
                    _ => (TB[row], None),
                }
            }
            2 => (TR_808, None),
            3 => (TR_909, None),
            _ => (SAMPLER, None),
        }
    }
}

fn color_rail(ui: &Ui, mut rect: Rect, (primary, secondary): (Color32, Option<Color32>)) {
    if let Some(color) = secondary {
        let middle = rect.center().y;
        let mut bottom = rect;
        bottom.min.y = middle + 0.5;
        rect.max.y = middle - 0.5;
        ui.painter().rect_filled(bottom, 1.0, color);
    }
    ui.painter().rect_filled(rect, 1.0, primary);
}

/// Audio strips use the instrument's colour. Shared processors use a cool
/// blue-grey panel and blue lamps, distinct from the lime transport.
pub(crate) const FX: Color32 = Color32::from_rgb(121, 215, 246);
const CHASSIS: Color32 = Color32::from_rgb(12, 14, 17);

fn instrument_panel(ui: &Ui, rect: Rect, accent: Color32) {
    let p = ui.painter();
    p.rect_filled(rect, 4., FACE);
    p.rect_stroke(rect, 4., Stroke::new(1., accent.gamma_multiply(0.44)), egui::StrokeKind::Inside);
    let mut edge = rect.shrink(1.);
    edge.set_width(3.);
    p.rect_filled(edge, 1., accent);
}

const ROWS: [(f32, f32); 4] = [
    (84.0, 168.0),
    (262.0, 168.0),
    (440.0, 250.0),
    (700.0, 250.0),
];
const MACHINES: [&str; 4] = ["TB-303 A", "TB-303 B", "TR-808", "TR-909"];
const DRUM_NAMES: [[&str; 12]; 2] = [
    ["AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CB", "CY", "OH", "CH"],
    ["AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CC", "RC"],
];
const NOTES: [&str; 13] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B", "C+",
];

type DrumParameter = (&'static str, &'static str);

// These are the actual controls of each engine voice, not a common synthetic channel strip.
// Hats use the separate closed-hat level supported by the controller router.
const VOICES_808: [&[DrumParameter]; 12] = [
    &[("ac_level", "LEVEL")],
    &[
        ("bd_level", "LEVEL"),
        ("bd_tone", "TONE"),
        ("bd_decay", "DECAY"),
    ],
    &[
        ("sd_level", "LEVEL"),
        ("sd_tone", "TONE"),
        ("sd_snappy", "SNAPPY"),
    ],
    &[("lt_level", "LEVEL"), ("lt_tuning", "TUNE")],
    &[("mt_level", "LEVEL"), ("mt_tuning", "TUNE")],
    &[("ht_level", "LEVEL"), ("ht_tuning", "TUNE")],
    &[("rs_level", "LEVEL")],
    &[("cp_level", "LEVEL")],
    &[("cb_level", "LEVEL")],
    &[
        ("cy_level", "LEVEL"),
        ("cy_tone", "TONE"),
        ("cy_decay", "DECAY"),
    ],
    &[("oh_level", "LEVEL"), ("oh_decay", "DECAY")],
    &[("ch_level", "LEVEL")],
];

const VOICES_909: [&[DrumParameter]; 12] = [
    &[("ac_level", "LEVEL"), ("flam", "FLAM")],
    &[
        ("bd_level", "LEVEL"),
        ("bd_tune", "TUNE"),
        ("bd_attack", "ATTACK"),
        ("bd_decay", "DECAY"),
    ],
    &[
        ("sd_level", "LEVEL"),
        ("sd_tune", "TUNE"),
        ("sd_tone", "TONE"),
        ("sd_snappy", "SNAPPY"),
    ],
    &[
        ("lt_level", "LEVEL"),
        ("lt_tune", "TUNE"),
        ("lt_decay", "DECAY"),
    ],
    &[
        ("mt_level", "LEVEL"),
        ("mt_tune", "TUNE"),
        ("mt_decay", "DECAY"),
    ],
    &[
        ("ht_level", "LEVEL"),
        ("ht_tune", "TUNE"),
        ("ht_decay", "DECAY"),
    ],
    &[("rs_level", "LEVEL")],
    &[("cp_level", "LEVEL")],
    &[("ch_level", "LEVEL"), ("ch_decay", "DECAY")],
    &[("hh_level", "LEVEL"), ("oh_decay", "DECAY")],
    &[("cc_level", "LEVEL"), ("cc_tune", "TUNE")],
    &[("rc_level", "LEVEL"), ("rc_tune", "TUNE")],
];

#[derive(Clone, Copy)]
struct Rack {
    origin: Pos2,
    scale: f32,
}

impl Rack {
    #[cfg(test)]
    fn fit(avail: Rect) -> Self {
        Self::fit_height(avail, HEIGHT)
    }

    #[cfg(test)]
    fn fit_height(avail: Rect, height: f32) -> Self {
        let scale = (avail.width() / WIDTH)
            .min(avail.height() / height)
            .max(0.1);
        Self {
            origin: avail.center() - Vec2::new(WIDTH, height) * scale * 0.5,
            scale,
        }
    }

    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(
            self.origin + Vec2::new(x * WIDTH / 1280.0, y) * self.scale,
            Vec2::new(w * WIDTH / 1280.0, h) * self.scale,
        )
    }

    fn text(self, ui: &Ui, x: f32, y: f32, size: f32, text: &str, color: Color32) {
        ui.painter().text(
            self.origin + Vec2::new(x * WIDTH / 1280.0, y) * self.scale,
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(size * self.scale * 1.2),
            color,
        );
    }

    fn card(self, ui: &Ui, rect: Rect) {
        ui.painter().rect_filled(rect, 6.0 * self.scale, FACE);
        ui.painter().rect_stroke(
            rect,
            6.0 * self.scale,
            Stroke::new(self.scale, BORDER),
            egui::StrokeKind::Inside,
        );
    }
}

fn button(
    ui: &mut Ui,
    rack: Rack,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    selected: bool,
) -> egui::Response {
    accent_button(ui, rack, rect, id, text, selected, ACID)
}

fn accent_button(
    ui: &mut Ui,
    rack: Rack,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    selected: bool,
    accent: Color32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        egui::Id::unique(("graphite-button", id)),
        Sense::click(),
    );
    paint_button(ui, rack, &response, text, selected, accent);
    response
}

fn paint_button(
    ui: &Ui,
    rack: Rack,
    response: &egui::Response,
    text: &str,
    selected: bool,
    accent: Color32,
) {
    let rect = response.rect;
    let fill = if selected {
        accent
    } else if response.hovered() {
        Color32::from_rgb(76, 84, 89)
    } else {
        Color32::from_rgb(43, 48, 52)
    };
    ui.painter().rect_filled(rect, 3.0 * rack.scale, fill);
    ui.painter().rect_stroke(
        rect,
        3.0 * rack.scale,
        Stroke::new(rack.scale, if selected { accent } else { BORDER }),
        egui::StrokeKind::Inside,
    );
    let compact = matches!(
        text,
        "COMP"
            | "LIMIT"
            | "PCF"
            | "DIST"
            | "REV"
            | "CONGA"
            | "CLAVE"
            | "MARACA"
            | "CON"
            | "CLA"
            | "MAR"
            | "TOM"
            | "RIM"
            | "CLAP"
    );
    let preferred = (if compact { 11.0 } else { 12.0 } * rack.scale).clamp(10.5, 16.0);
    let font = fitted_button_font(ui, rect, text, preferred, rack.scale);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        if selected { Color32::BLACK } else { INK },
    );
}

fn fitted_button_font(ui: &Ui, rect: Rect, text: &str, preferred: f32, scale: f32) -> FontId {
    let font = FontId::proportional(preferred);
    let measured = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), INK);
    let available = (rect.size() - Vec2::new(5.0, 3.0) * scale).max(Vec2::splat(1.0));
    let fit = (available.x / measured.size().x.max(1.0))
        .min(available.y / measured.size().y.max(1.0))
        .min(1.0);
    FontId::proportional(preferred * fit)
}

/// Slots under each TB's routing buttons, reserved for its independent sidechain controls.
#[cfg(test)]
pub(crate) fn sidechain_areas(avail: Rect) -> [Rect; 2] {
    let rack = Rack::fit(avail);
    [0, 1].map(|row| rack.rect(858.0, ROWS[row].0 + 119.0, 176.0, 39.0))
}

pub(crate) fn machine_power_button(
    ui: &mut Ui,
    rect: Rect,
    scale: f32,
    id: &str,
    enabled: bool,
) -> egui::Response {
    button(
        ui,
        Rack {
            origin: Pos2::ZERO,
            scale,
        },
        rect,
        id,
        "ON",
        enabled,
    )
    .midi_menu(ui, id)
}

pub(crate) fn paint_mix_knob(ui: &Ui, scale: f32, rect: Rect, position: f32) {
    let r = rect.width() * 0.43;
    let center = Pos2::new(rect.center().x, rect.top() + rect.width() * 0.5);
    ui.painter()
        .circle_filled(center, r * 0.72, Color32::from_rgb(49, 56, 61));
    ui.painter()
        .circle_stroke(center, r * 0.72, Stroke::new(scale, BORDER));
    let point = |a: f32, radius: f32| center + Vec2::new(a.sin(), -a.cos()) * radius;
    let start = -std::f32::consts::PI * 0.75;
    let sweep = std::f32::consts::PI * 1.5;
    let arc = |fraction: f32| {
        (0..=36)
            .map(|n| point(start + sweep * fraction * n as f32 / 36.0, r))
            .collect()
    };
    ui.painter().add(egui::Shape::line(
        arc(1.0),
        Stroke::new(2.0 * scale, Color32::from_gray(88)),
    ));
    // A polyline of identical points creates non-finite vertices in egui.
    if position > 0.0001 {
        ui.painter().add(egui::Shape::line(
            arc(position),
            Stroke::new(2.15 * scale, ACID),
        ));
    }
    let angle = start + sweep * position;
    ui.painter().line_segment(
        [point(angle, r * 0.25), point(angle, r * 0.60)],
        Stroke::new(2.0 * scale, INK),
    );
}

pub(crate) fn mix_knob(
    ui: &mut Ui,
    scale: f32,
    id: &str,
    label: &str,
    rect: Rect,
    position: &mut i32,
) -> egui::Response {
    let mut response = ui
        .interact(rect, egui::Id::unique(("graphite-knob", id)), Sense::drag())
        .midi_menu(ui, id);
    let mut value = *position;
    if response.dragged_by(egui::PointerButton::Primary) {
        let delta = ui.input(|i| -i.pointer.delta().y * if i.modifiers.shift { 1.0 } else { 5.0 });
        value = (value + delta.round() as i32).clamp(0, 1000);
    }
    let mut dial = rect;
    if !label.is_empty() {
        let size = (10.8 * scale).clamp(8.5, 14.);
        let width = rect.width().min((rect.height() - size - 1.).max(5.));
        dial = Rect::from_center_size(rect.center_top() + egui::vec2(0.,width * 0.5), Vec2::splat(width));
        ui.painter().text(
            rect.center_bottom(),
            Align2::CENTER_BOTTOM,
            label,
            FontId::proportional(size),
            INK,
        );
    }
    paint_mix_knob(ui, scale, dial, value as f32 / 1000.0);
    if value != *position {
        *position = value;
        response.mark_changed();
    }
    response.on_hover_text(format!(
        "{id}: {value} / 1000\nDrag vertically; Shift for fine control."
    ))
}

pub(crate) fn mix_fader(
    ui: &mut Ui,
    scale: f32,
    id: &str,
    rect: Rect,
    vertical: bool,
    position: &mut i32,
) -> egui::Response {
    let mut response = ui
        .interact(
            rect.expand(5.0 * scale),
            egui::Id::unique(("graphite-fader", id)),
            Sense::click_and_drag(),
        )
        .midi_menu(ui, id);
    if (response.dragged_by(egui::PointerButton::Primary) || response.clicked())
        && let Some(pos) = response.interact_pointer_pos()
    {
        let fraction = if vertical {
            (rect.bottom() - pos.y) / rect.height()
        } else {
            (pos.x - rect.left()) / rect.width()
        };
        let value = (fraction.clamp(0.0, 1.0) * 999.0).round() as i32;
        if *position != value {
            *position = value;
            response.mark_changed();
        }
    }
    ui.painter()
        .rect_filled(rect, 3.0 * scale, Color32::from_rgb(13, 16, 15));
    let fraction = *position as f32 / 999.0;
    let handle = if vertical {
        egui::pos2(rect.center().x, rect.bottom() - rect.height() * fraction)
    } else {
        egui::pos2(rect.left() + rect.width() * fraction, rect.center().y)
    };
    let hot = if vertical {
        Rect::from_min_max(egui::pos2(rect.left(), handle.y), rect.max)
    } else {
        Rect::from_min_max(rect.min, egui::pos2(handle.x, rect.bottom()))
    };
    ui.painter().rect_filled(hot, 1., Color32::from_rgb(93, 110, 117));
    let size = if vertical {
        Vec2::new(22.0, 7.0)
    } else {
        Vec2::new(9.0, 20.0)
    } * scale;
    ui.painter()
        .rect_filled(Rect::from_center_size(handle, size), scale, INK);
    response.on_hover_text(format!("{id}: {:.0}%", fraction * 100.0))
}

pub(crate) fn meter_db(value: f32) -> f32 {
    if value > 0.0 {
        20.0 * value.log10()
    } else {
        -90.0
    }
}

pub(crate) fn meter_color(db: f32) -> Color32 {
    if db >= 0.0 {
        Color32::from_rgb(248, 67, 60)
    } else if db >= -6.0 {
        Color32::from_rgb(255, 174, 52)
    } else {
        ACID
    }
}

const METER_DB: [f32; 10] = [
    -60.0, -48.0, -36.0, -24.0, -18.0, -12.0, -9.0, -6.0, -3.0, 0.0,
];

fn meter_position(db: f32) -> f32 {
    if db < METER_DB[0] {
        return 0.0;
    }
    for (i, pair) in METER_DB.windows(2).enumerate() {
        if db < pair[1] {
            return (i as f32 + 1.0 + (db - pair[0]) / (pair[1] - pair[0])) / 10.0;
        }
    }
    1.0
}

pub(crate) fn mix_meter(ui: &Ui, rect: Rect, reading: orb_engine::studio::meter::Reading) {
    if reading.hold > 0.0001 || reading.clip {
        ui.ctx().request_repaint_after(crate::app::METER_FRAME);
    }
    let db = meter_db(reading.peak);
    for (level, &threshold) in METER_DB.iter().enumerate() {
        let led = Rect::from_min_size(
            egui::pos2(
                rect.left(),
                rect.bottom() - (level + 1) as f32 * rect.height() / 10.0,
            ),
            egui::vec2(rect.width(), rect.height() / 20.0),
        );
        let lit = db >= threshold || (level == 9 && reading.clip);
        ui.painter()
            .rect_filled(led, 0.0, if lit { meter_color(threshold) } else { BORDER });
    }
    let hold = meter_position(meter_db(reading.hold));
    if hold > 0.0 {
        let y = rect.bottom() - hold * rect.height();
        ui.painter().line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            egui::Stroke::new(1.0, INK),
        );
    }
    ui.interact(
        rect.expand(3.0),
        ui.scope_id()
            .with((rect.min.x.to_bits(), rect.min.y.to_bits())),
        egui::Sense::hover(),
    )
    .on_hover_text(format!(
        "{db:.1} dBFS | peak {:.1} dBFS{}",
        meter_db(reading.hold),
        if reading.clip { " | CLIP" } else { "" }
    ));
}

/// Strip sends keep their settings when the return is bypassed.
pub(crate) fn toggle_reverb(enabled: &mut bool, send: &mut f64) {
    if *enabled && *send > 0.0 {
        *send = 0.0;
    } else {
        *enabled = true;
        if *send == 0.0 {
            *send = 0.3;
        }
    }
}

fn insert_hint(key: &str) -> &'static str {
    match key {
        "dist" => "Shared drive. Route any number of machines. Adjust AMOUNT in DIST.",
        "pcf" => "Pattern Controlled Filter. Selecting this strip moves PCF from its previous strip.",
        "comp" => "Selecting this strip moves the compressor off the master or its previous strip.",
        _ => "Send to SPACE. Click to restore a bypassed return.",
    }
}

pub(crate) fn mixer_button(
    ui: &mut Ui,
    rect: Rect,
    scale: f32,
    id: &str,
    text: &str,
    selected: bool,
) -> egui::Response {
    accent_button(ui, Rack { origin: Pos2::ZERO, scale }, rect, id, text, selected,
        if matches!(text, "DIST" | "PCF" | "REV" | "COMP" | "DLY") { FX } else { ACID })
    .midi_menu(ui, id)
}

impl App {
    /// Full-size component fixture for the existing control-coordinate tests.
    #[cfg(test)]
    fn graphite_rack(&mut self, ui: &mut Ui, avail: Rect) -> (Rect, Rect) {
        let rack = Rack::fit(avail);
        self.rack_transport(ui, rack);
        for (row, &(y, h)) in ROWS.iter().enumerate() {
            self.full_instrument(ui, rack, row, y, h);
        }
        self.rack_editors(ui);
        (
            rack.rect(14.0, 962.0, 1030.0, 320.0),
            rack.rect(1058.0, 84.0, 208.0, 1202.0),
        )
    }

    fn full_instrument(&mut self, ui: &mut Ui, rack: Rack, row: usize, y: f32, h: f32) {
        let colors = self.machine_colors(row);
        let card = rack.rect(14.0, y, 1030.0, h);
        instrument_panel(ui, card, colors.0);
        ui.painter().rect_filled(
            rack.rect(15., y + 1., 1028., 33.), 2., colors.0.gamma_multiply(0.115));
        let width = if self.panel.focus == row { 4.0 } else { 1.5 };
        color_rail(ui, rack.rect(14.0, y + 10.0, width, h - 20.0), colors);
        if row < 2 {
            let slot = &mut self.studio.settings.synth_slots[row];
            let letter = ["A", "B"][row];
            let mut changed = false;
            let tb = slot.tb_active();
            let tb_label = format!("TB {letter} {}", if tb { "ON" } else { "OFF" });
            if accent_button(
                ui,
                rack,
                rack.rect(26.0, y + 8.0, 55.0, 22.0),
                (row, "activate-tb"),
                &tb_label,
                tb,
                TB[row],
            )
            .on_hover_text("Activate or mute this TB-303 layer")
            .clicked()
            {
                slot.tb_enabled = Some(!tb);
                changed = true;
            }
            let syn_label = format!("SYN {letter} {}", if slot.enabled { "ON" } else { "OFF" });
            if accent_button(
                ui,
                rack,
                rack.rect(84.0, y + 8.0, 63.0, 22.0),
                (row, "activate-synth"),
                &syn_label,
                slot.enabled,
                SYN[row],
            )
            .on_hover_text("Activate or mute this AcidSynth layer")
            .clicked()
            {
                slot.set_synth_active(!slot.enabled);
                changed = true;
            }
            let showing_synth = slot.editing_synth();
            if button(ui, rack, rack.rect(150.0, y + 8.0, 66.0, 22.0),
                (row, "instrument"), if showing_synth { "VIEW: SYN" } else { "VIEW: TB" }, false)
                .on_hover_text("Switch the editing panel between TB-303 and AcidSynth. Both layers keep their playback state.").clicked() {
                slot.edit_synth = Some(!showing_synth);
                changed = true;
            }
            if changed {
                self.panel.focus = row;
                self.studio.changed();
                self.doc.modified = true;
            }
        } else {
            rack.text(ui, 30.0, y + 19.0, 16.0, MACHINES[row], colors.0);
            self.rack_drum_controls(ui, rack, row, y);
        }
        self.rack_mixer(ui, rack, row, y);
        if row < 2 && self.studio.settings.synth_slots[row].editing_synth() {
            self.rack_acid_synth(ui, rack, row, y);
            return;
        }
        self.rack_patterns(ui, rack, row, y);
        if row < 2 {
            self.rack_tb(ui, rack, row, y);
        } else {
            self.rack_tr(ui, rack, row, y);
        }
        self.rack_random_button(ui, rack, row, rack.rect(740.0, y + 9.0, 43.0, 19.0));
        if button(
            ui,
            rack,
            rack.rect(789.0, y + 9.0, 43.0, 19.0),
            (row, "edit"),
            "EDIT",
            false,
        )
        .clicked()
        {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::unique("graphite-edit"), Some(row)));
        }
        if row < 2 {
            if button(
                ui,
                rack,
                rack.rect(685.0, y + 9.0, 49.0, 19.0),
                (row, "arp"),
                "ARP",
                false,
            )
            .on_hover_text("Apply arpeggio now. Configure it in Options > Arpeggiator.")
            .clicked()
            {
                self.apply_arpeggiator_from_rack(row);
            }
            if button(
                ui,
                rack,
                rack.rect(617.0, y + 9.0, 62.0, 19.0),
                (row, "link"),
                "LINK A/B",
                self.generator.options.link_tb,
            )
            .on_hover_text("Generate both TB lines and the active AcidSynth parts together.")
            .clicked()
            {
                self.generator.options.link_tb = !self.generator.options.link_tb;
            }
        }
    }

    fn rack_editors(&mut self, ui: &mut Ui) {
        self.rack_advanced(ui);
        let chord_id = egui::Id::unique("acid-chord-editor");
        let chord_row = ui.ctx().data(|d| d.get_temp::<Option<usize>>(chord_id)).flatten();
        if let Some(row) = chord_row {
            if row < 2 && self.studio.settings.synth_slots[row].editing_synth() {
                self.acid_chord_editor(ui, row, chord_id);
            } else {
                ui.ctx().data_mut(|d| d.insert_temp(chord_id, None::<usize>));
            }
        }
    }

    fn rack_random_button(&mut self, ui: &mut Ui, rack: Rack, row: usize, rect: Rect) {
        let slots = &self.studio.settings.synth_slots;
        let linked = row < 2 && self.generator.options.link_tb;
        let (label, tip) = if row >= 2 {
            ("RND", "Generate a drum pattern.")
        } else if linked && (slots[row].editing_synth() || slots.iter().any(|s| s.enabled)) {
            ("RND LINK", "Generate both TB patterns and the active AcidSynth chords together.")
        } else if linked {
            ("RND TBs", "Generate a linked pair of TB patterns.")
        } else if slots[row].editing_synth() {
            ("RND CHORDS", "Generate chords for the AcidSynth shown here.")
        } else {
            ("RND", "Generate a pattern for this TB. Enable LINK A/B for linked generation.")
        };
        let response = button(ui, rack, rect, (row, "random"), label, false)
            .on_hover_text(format!("{tip} Right-click for generator settings and undo."));
        if response.clicked() {
            self.random_pattern(row);
        }
        response.context_menu(|ui| {
            if ui.button("Generator settings…").clicked() {
                self.generator.open = true;
                ui.close();
            }
            if ui.add_enabled(self.can_undo_random(), egui::Button::new("Undo Random")).clicked() {
                self.undo_random();
                ui.close();
            }
        });
    }

    fn rack_transport(&mut self, ui: &mut Ui, rack: Rack) {
        rack.card(ui, rack.rect(14.0, 10.0, 1252.0, 60.0));
        rack.text(ui, 24.0, 32.0, 18.0, "ACID RECALL", INK);
        self.stage_buttons(ui, rack);
        for (i, (id, label, on)) in [
            ("transport.play", "PLAY", self.panel.transport.playing),
            ("transport.stop", "STOP", false),
            ("transport.record", "REC", self.panel.transport.recording),
            ("transport.loop", "LOOP", self.panel.transport.looping),
        ]
        .into_iter()
        .enumerate()
        {
            if button(
                ui,
                rack,
                rack.rect(231.0 + i as f32 * 56.0, 25.0, 50.0, 29.0),
                id,
                label,
                on,
            )
            .midi_menu(ui, id)
            .clicked()
            {
                self.panel.press(id, 0.0);
            }
        }
        let tempo = self.panel.transport.tempo_display();
        rack.text(ui, 477.0, 28.0, 9.0, "TEMPO", DIM);
        rack.text(ui, 477.0, 47.0, 18.0, &format!("{tempo} BPM"), ACID);
        for (up, x, label) in [(false, 566.0, "-"), (true, 591.0, "+")] {
            if button(
                ui,
                rack,
                rack.rect(x, 28.0, 21.0, 24.0),
                ("tempo", up),
                label,
                false,
            )
            .clicked()
            {
                self.panel.arrow(if up {
                    "transport.tempo_up"
                } else {
                    "transport.tempo_down"
                });
            }
        }
        let song = self.panel.transport.song_mode;
        if button(
            ui,
            rack,
            rack.rect(637.0, 25.0, 70.0, 29.0),
            "song-mode",
            if song { "SONG" } else { "PATTERN" },
            song,
        )
        .midi_menu(ui, "song-mode")
        .clicked()
        {
            self.panel.set_switch("transport.mode", u8::from(!song));
        }
        for (i, label) in ["MIDI", "TOOLS", "MORE"].into_iter().enumerate() {
            if button(
                ui,
                rack,
                rack.rect(724.0 + i as f32 * 63.0, 25.0, 57.0, 29.0),
                ("transport-tool", i),
                label,
                false,
            )
            .clicked()
            {
                match i {
                    0 => self.midi.open = true,
                    1 => self.generator.open = true,
                    _ => {
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::unique("graphite-edit"), Some(4usize));
                        });
                    }
                }
            }
        }
        rack.text(ui, 934.0, 29.0, 9.0, "MASTER", DIM);
        let transport = &self.panel.transport;
        let beat = 1 + transport.position.rem_euclid(crate::model::BAR) * 4 / crate::model::BAR;
        rack.text(
            ui, 1026.0, 26.0, 11.0,
            &format!("BAR {:03} · {beat}", transport.bar_display()),
            ACID,
        );
        self.rack_fader(
            ui,
            rack,
            "master.fader",
            rack.rect(935.0, 40.0, 165.0, 12.0),
            false,
        );
        let comp = button(
            ui,
            rack,
            rack.rect(1111.0, 25.0, 52.0, 29.0),
            "master.comp",
            "COMP",
            self.panel.toggle_on("master.comp"),
        );
        self.master_comp_action(ui, comp);
        let limit = button(
            ui,
            rack,
            rack.rect(1169.0, 25.0, 52.0, 29.0),
            "master.limiter",
            "LIMIT",
            self.master_limiter_enabled(),
        );
        self.master_limiter_action(limit);
        if self.master_limiter_enabled() {
            let reduction = self.limiter_reduction_db();
            let mut strip = rack.rect(1169.0, 58.0, 52.0, 4.0);
            ui.painter().rect_filled(strip, 1.0, BORDER);
            if reduction > 0.05 {
                strip.set_width(strip.width() * (reduction / 12.0).min(1.0));
                ui.painter().rect_filled(strip, 1.0, meter_color(-4.0));
                ui.ctx().request_repaint_after(crate::app::METER_FRAME);
            }
        }
    }

    pub(crate) fn master_comp_action(&mut self, ui: &mut Ui, response: egui::Response) {
        if response
            .midi_menu(ui, "master.comp")
            .on_hover_text(
                "Route the compressor to the master bus or bypass it. Recall keeps this setting.",
            )
            .clicked()
        {
            self.panel.press("master.comp", 0.0);
        }
    }

    pub(crate) fn master_limiter_action(&mut self, response: egui::Response) {
        if response
            .on_hover_ui(|ui| {
                ui.label("Stereo limiter · −1 dBFS sample peak · after rolls");
                ui.label("No added latency. Recall keeps this setting.");
                if self.master_limiter_enabled() {
                    ui.label(format!(
                        "Gain reduction {:.1} dB · strip range 0–12 dB",
                        self.limiter_reduction_db()
                    ));
                }
            })
            .clicked()
        {
            self.set_master_limiter(!self.master_limiter_enabled());
        }
    }

    fn rack_patterns(&mut self, ui: &mut Ui, rack: Rack, row: usize, y: f32) {
        let accent = if row < 2 {
            TB[row]
        } else {
            self.machine_colors(row).0
        };
        let section = format!("pattern{}", row + 1);
        for i in 0..8u8 {
            let id = format!("{section}.pattern{}", i + 1);
            if accent_button(
                ui,
                rack,
                rack.rect(28.0 + i as f32 * 22.5, y + 39.0, 20.0, 22.0),
                &id,
                &(i + 1).to_string(),
                self.panel.rows[row].lit_button() == Some(i),
                accent,
            )
            .midi_menu(ui, &id)
            .clicked()
            {
                self.panel.press(&id, 0.0);
            }
        }
        for (i, name) in ["A", "B", "C", "D"].into_iter().enumerate() {
            let id = format!("{section}.bank{name}");
            if accent_button(
                ui,
                rack,
                rack.rect(28.0 + i as f32 * 45.0, y + 67.0, 42.0, 20.0),
                &id,
                name,
                self.panel.rows[row].bank as usize == i,
                accent,
            )
            .midi_menu(ui, &id)
            .clicked()
            {
                self.panel.press(&id, 0.0);
            }
        }
        let p = self.panel.rows[row].pattern as usize;
        if row >= 2 {
            let length = self.drum_length(row);
            let response = polymeter::length_button(
                ui,
                rack,
                rack.rect(28.0, y + 94.0, 60.0, 19.0),
                (row, "drum-length"),
                length,
            )
            .on_hover_text("Polymeter · select 1–16, 32 or 64 steps for this pattern");
            egui::Popup::menu(&response).show(|ui| {
                self.step_length_menu(ui, row, length, false);
            });
            for (i, length_option) in [16, 32, 64].into_iter().enumerate() {
                if button(
                    ui,
                    rack,
                    rack.rect(92.0 + i as f32 * 37.0, y + 94.0, 33.0, 19.0),
                    (row, "extended-length", length_option),
                    &length_option.to_string(),
                    length == length_option,
                )
                .clicked()
                {
                    self.drum_set_length(row, length_option);
                }
            }
        } else {
            rack.text(
                ui,
                30.0,
                y + 103.0,
                9.0,
                &format!("LENGTH {:02}", self.panel.rows[row].len[p]),
                DIM,
            );
            for (up, x, label) in [(false, 102.0, "-"), (true, 125.0, "+")] {
                if button(
                    ui,
                    rack,
                    rack.rect(x, y + 94.0, 20.0, 19.0),
                    (row, "length", up),
                    label,
                    false,
                )
                .clicked()
                {
                    let len = i32::from(self.panel.rows[row].len[p]) + if up { 1 } else { -1 };
                    self.panel.set_pattern_length(row, len.clamp(1, 16) as u8);
                }
            }
        }
        let id = format!("{section}.shuffle");
        if button(
            ui,
            rack,
            rack.rect(152.0, y + if row >= 2 { 123.0 } else { 94.0 }, 54.0, 19.0),
            &id,
            "SWING",
            self.panel.toggle_on(&id),
        )
        .midi_menu(ui, &id)
        .clicked()
        {
            self.panel.press(&id, 0.0);
        }
        if row >= 2 {
            if button(
                ui,
                rack,
                rack.rect(28.0, y + 123.0, 118.0, 19.0),
                (row, "groove"),
                "GROOVE GENERATOR",
                false,
            )
            .clicked()
            {
                self.generator.open = true;
            }
        } else {
            let id = format!("tb303_{}.wave", row + 1);
            let wave = self.panel.switch(&id);
            if button(
                ui,
                rack,
                rack.rect(28.0, y + 123.0, 82.0, 21.0),
                &id,
                if wave == 0 { "SAW" } else { "SQUARE" },
                false,
            )
            .midi_menu(ui, &id)
            .clicked()
            {
                self.panel.set_switch(&id, u8::from(wave == 0));
            }
            if button(
                ui,
                rack,
                rack.rect(117.0, y + 123.0, 89.0, 21.0),
                (row, "enable"),
                "TB SEQ",
                self.panel.rows[row].enabled,
            )
            .on_hover_text("Native TB pattern playback switch")
            .clicked()
            {
                self.panel.press(&format!("{section}.on"), 0.0);
            }
        }
    }

    fn rack_tb(&mut self, ui: &mut Ui, rack: Rack, row: usize, y: f32) {
        for (i, (id, name)) in [
            ("tune", "TUNE"),
            ("cutoff", "CUTOFF"),
            ("reso", "RESONANCE"),
            ("envmod", "ENV MOD"),
            ("decay", "DECAY"),
            ("accent", "ACCENT"),
        ]
        .into_iter()
        .enumerate()
        {
            self.rack_knob(
                ui,
                rack,
                &format!("tb303_{}.{id}", row + 1),
                name,
                rack.rect(241.0 + i as f32 * 96.0, y + 40.0, 55.0, 64.0),
            );
        }
        self.tb_steps(ui, rack, row, false, |step| {
            rack.rect(224.0 + step as f32 * 38.0, y + 126.0, 34.0, 27.0)
        });
    }

    fn tb_steps(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        show_hits: bool,
        step_rect: impl Fn(usize) -> Rect,
    ) {
        let pattern = self.panel.rows[row].pattern;
        let length = usize::from(self.panel.rows[row].len[pattern as usize]);
        for step in 0..16 {
            let note = self.panel.synth[row].patterns[pattern as usize][step];
            let selected = self.panel.synth[row].edit as usize == step;
            let label = if note.rest {
                "-"
            } else {
                NOTES[usize::from(note.note.min(12))]
            };
            let rect = step_rect(step);
            let lit = if show_hits { !note.rest } else { selected };
            let response = accent_button(ui, rack, rect, (row, "tb-step", step), label, lit, TB[row])
                .on_hover_text(format!(
                    "Step {:02}: {label}\nAccent: {} / Slide: {}\n\
                     Double-click for rest · Right-click to edit",
                    step + 1,
                    if note.accent { "on" } else { "off" },
                    if note.slide { "on" } else { "off" },
                ));
            if show_hits && selected {
                ui.painter().rect_stroke(
                    rect,
                    3.0,
                    Stroke::new(1.5, INK),
                    egui::StrokeKind::Inside,
                );
            }
            if step >= length {
                ui.painter()
                    .rect_filled(rect, 3.0 * rack.scale, Color32::from_black_alpha(155));
            }
            if self.panel.playing_step303[row] == Some(step) {
                let offset = if show_hits { 2.0 } else { 5.0 * rack.scale };
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        rect.center_top() - Vec2::new(0.0, offset),
                        Vec2::new(rect.width() * 32.0 / 34.0, 2.0 * rack.scale),
                    ),
                    0.0,
                    if show_hits { INK } else { ACID },
                );
            }
            if note.accent {
                ui.painter().text(
                    rect.left_bottom() + Vec2::new(3.0, -1.0) * rack.scale,
                    Align2::LEFT_BOTTOM,
                    "A",
                    FontId::proportional(8.0 * rack.scale),
                    if lit { Color32::BLACK } else { ACID },
                );
            }
            if note.slide {
                ui.painter().text(
                    rect.right_bottom() + Vec2::new(-3.0, -1.0) * rack.scale,
                    Align2::RIGHT_BOTTOM,
                    "S",
                    FontId::proportional(8.0 * rack.scale),
                    if lit { Color32::BLACK } else { ACID },
                );
            }
            if response.clicked() || response.secondary_clicked() {
                self.panel.synth[row].edit = step as u8;
                self.panel.focus = row;
            }
            if response.double_clicked() {
                self.panel
                    .press(&format!("tb303_{}.note_pause", row + 1), 0.0);
            }
            response.context_menu(|ui| {
                ui.label(format!("STEP {:02}", step + 1));
                let mut pitch = note.note.min(12);
                ui.horizontal(|ui| {
                    ui.label("Note");
                    ui.label(NOTES[usize::from(pitch)]);
                });
                // Memory-backed popups in egui share one slot per viewport. A nested
                // ComboBox replaces this context menu, so keep all note choices inside it.
                egui::Grid::new(("tb-step-note", row, step))
                    .num_columns(7)
                    .spacing(Vec2::new(3.0, 3.0))
                    .show(ui, |ui| {
                        for (value, label) in NOTES.iter().enumerate() {
                            ui.selectable_value(&mut pitch, value as u8, *label);
                            if value % 7 == 6 {
                                ui.end_row();
                            }
                        }
                    });
                if pitch != note.note.min(12) {
                    self.panel.synth[row].edit = step as u8;
                    self.panel
                        .press(&format!("tb303_{}.key{pitch}", row + 1), 0.0);
                }
                for (name, label, on) in [
                    ("note_pause", "Rest", note.rest),
                    ("accent", "Accent", note.accent),
                    ("slide", "Slide", note.slide),
                    ("up", "Octave up", note.up),
                    ("down", "Octave down", note.down),
                ] {
                    let mut value = on;
                    if ui.checkbox(&mut value, label).changed() {
                        self.panel.synth[row].edit = step as u8;
                        self.panel.press(&format!("tb303_{}.{name}", row + 1), 0.0);
                    }
                }
            });
        }
    }

    fn rack_tr(&mut self, ui: &mut Ui, rack: Rack, row: usize, y: f32) {
        for i in 0..12 {
            let sample = self.is_sample(row, i);
            let section = if row == 2 { "tr808" } else { "tr909" };
            let voices = if row == 2 { &VOICES_808 } else { &VOICES_909 };
            let x = 224.0 + i as f32 * 50.0;
            // Subtle vertical voice groups make unequal parameter counts intentional and
            // leave nonexistent controls blank rather than inventing silent knobs.
            ui.painter().rect_filled(
                rack.rect(x, y + 33.0, 46.0, 165.0),
                3.0 * rack.scale,
                Color32::from_rgb(25, 28, 28),
            );
            let knobs = if sample { &voices[i][..1] } else { voices[i] };
            let pitch = if !self.panel.vintage && knobs.len() == 4 { 30.0 } else { 40.0 };
            for (parameter, &(id, label)) in knobs.iter().enumerate() {
                self.rack_knob(
                    ui,
                    rack,
                    &format!("{section}.{id}"),
                    label,
                    rack.rect(x + 12.0, y + 35.0 + parameter as f32 * pitch, 22.0, pitch),
                );
            }
            if sample {
                self.rack_sample_knobs(ui, rack, row, i, x, y);
            } else if i == 11 {
                let tail_y = y + 35.0 + voices[i].len() as f32 * 40.0;
                self.tail_knob(ui, rack, row, rack.rect(x + 12.0, tail_y, 22.0, 40.0), "DECAY");
            }
            if i != 0 && !self.panel.vintage {
                self.rack_delay_knob(ui, rack, row, i, rack.rect(x+12., y+156., 22., 37.));
            }
            if i == 1 {
                let r = &mut self.studio.settings.rumble;
                let tr = (row - 2) as u8;
                let active = r.enabled && (r.source == tr || r.source == 2);
                if button(ui, rack, rack.rect(x+2.0, y+8.0, 42.0, 19.0),
                    ("bd-rumble", row), "RMB", active)
                    .on_hover_text("Send this bass drum to Kick Rumble").clicked()
                {
                    if r.enabled && r.source == 2 {
                        r.source = 1-tr;
                    } else if active {
                        r.enabled = false;
                    } else {
                        r.source = if r.enabled && r.source < 2 { 2 } else { tr };
                        r.enabled = true;
                    }
                    self.studio.changed();
                    self.doc.modified = true;
                }
            }
            if row == 2 && !sample && (3..=7).contains(&i) {
                let id = format!("tr808.slot{i}_switch");
                let iron = self.matched_iron(row, i);
                let original = self.panel.switch_position(&id) != 0 && !(iron && i == 7);
                let label = match (i, original) {
                    (3..=5, true) if iron => "TIGHT",
                    (3..=5, false) if iron => "FULL",
                    (7, false) if iron => "LINK",
                    (3..=5, true) => "TOM",
                    (3..=5, false) => "CON",
                    (6, true) => "RIM",
                    (6, false) => "CLA",
                    (_, true) => "CLAP",
                    (_, false) => "MAR",
                };
                if button(
                    ui,
                    rack,
                    rack.rect(x + 2.0, y + 129.0, 42.0, 18.0),
                    &id,
                    label,
                    original,
                )
                .on_hover_text(match label {
                    "FULL" => "Full IRON tail. Click for a tighter hit.",
                    "TIGHT" => "Short IRON hit. Click for the full tail.",
                    "LINK" => "Metal chain in the maraca slot. Click for the original clap.",
                    "CON" => "Conga",
                    "CLA" => "Clave",
                    "MAR" => "Maraca",
                    "TOM" => "Tom",
                    "RIM" => "Rimshot",
                    _ => "Clap",
                })
                .midi_menu(ui, &id)
                .clicked()
                {
                    self.toggle_808_variant(i, original);
                }
            }
            if row == 3 && i == 0 {
                let on = self.panel.toggle_on("tr909.flam_button");
                if button(
                    ui,
                    rack,
                    rack.rect(x + 2.0, y + 174.0, 42.0, 18.0),
                    "tr909.flam_button",
                    "FLAM",
                    on,
                )
                .midi_menu(ui, "tr909.flam_button")
                .clicked()
                {
                    self.panel.press("tr909.flam_button", 0.0);
                }
            }
            self.drum_selector(ui, rack, row, i, rack.rect(x, y + 202.0, 46.0, 18.0), false);
        }
        let length = self.drum_length(row);
        let page = self.rack_drum_pages(ui, rack, row, y, length);
        self.drum_steps(ui, rack, row, page, |step| {
            rack.rect(224.0 + step as f32 * 38.0, y + 226.0, 34.0, 19.0)
        });
    }

    fn drum_steps(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        page: usize,
        step_rect: impl Fn(usize) -> Rect,
    ) {
        let length = self.drum_length(row);
        let (instrument, head) = if row == 2 {
            (self.panel.inst808, self.panel.playing_step808)
        } else {
            (self.panel.inst909, self.panel.playing_step909)
        };
        let buttons = std::array::from_fn(|step| {
            ui.interact(
                step_rect(step),
                egui::Id::unique(("graphite-button", (row, "drum-step", step))),
                Sense::click_and_drag(),
            )
        });
        self.drum_brush(ui, row, instrument, page, length, &buttons);
        for (step, response) in buttons.into_iter().enumerate() {
            let global_step = page * 16 + step;
            let value = self.drum_step(row, instrument, global_step);
            let rect = response.rect;
            let soft = row == 3 && instrument != 0 && matches!(value, 1 | 3);
            let tint = if soft { Color32::from_rgb(192, 113, 108) }
                else if row == 2 { TR_808 } else { TR_909 };
            paint_button(ui, rack, &response, &(global_step + 1).to_string(), value > 0, tint);
            if row == 3 && value >= 3 {
                ui.painter().circle_filled(
                    rect.right_top() + egui::vec2(-4.0, 4.0),
                    1.8,
                    Color32::BLACK,
                );
            }
            if head == Some(global_step) {
                ui.painter().rect_stroke(
                    rect.expand(2.0 * rack.scale),
                    3.0 * rack.scale,
                    Stroke::new(2.0 * rack.scale, INK),
                    egui::StrokeKind::Inside,
                );
            }
            if global_step >= length {
                ui.painter()
                    .rect_filled(rect, 3.0 * rack.scale, Color32::from_black_alpha(155));
            }
            if global_step < length && response.hovered() {
                response.on_hover_text(drum_brush::hint(row, instrument, value));
            }
        }
    }

    fn rack_drum_pages(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        y: f32,
        length: usize,
    ) -> usize {
        if length <= 16 {
            self.rack_short_lengths(ui, rack, row, y, length);
            return 0;
        }
        let pattern = self.panel.rows[row].pattern;
        let page_id = egui::Id::unique(("drum-page", row, pattern));
        let follow_id = egui::Id::unique(("drum-follow", row));
        let mut page = ui
            .data(|d| d.get_temp::<usize>(page_id))
            .unwrap_or(0)
            .min(length / 16 - 1);
        let mut follow = ui.data(|d| d.get_temp::<bool>(follow_id)).unwrap_or(false);
        let head = if row == 2 {
            self.panel.playing_step808
        } else {
            self.panel.playing_step909
        };
        if follow && let Some(head) = head {
            page = (head / 16).min(length / 16 - 1);
        }
        let instrument = if row == 2 {
            self.panel.inst808
        } else {
            self.panel.inst909
        };
        // Extended phrases use the free space under the pattern controls, so changing
        // length never resizes the rack or moves its knobs, steps, sampler or effects.
        let width = 90.0;
        for p in 0..length / 16 {
            let x = 28.0 + (p % 2) as f32 * width;
            let page_y = y + 150.0 + (p / 2) as f32 * 27.0;
            let rect = rack.rect(x, page_y, width - 5.0, 24.0);
            if button(
                ui,
                rack,
                rect,
                (row, "page", p),
                &format!("{} · {}–{}", p + 1, p * 16 + 1, p * 16 + 16),
                page == p,
            )
            .clicked()
            {
                page = p;
                follow = false;
            }
            for s in 0..16 {
                let step_x = x + 4.0 + s as f32 * (width - 13.0) / 16.0;
                let color = if self.drum_step(row, instrument, p * 16 + s) > 0 {
                    ACID
                } else {
                    BORDER
                };
                ui.painter().rect_filled(
                    rack.rect(step_x, page_y + 19.0, (width - 22.0) / 16.0, 3.0),
                    0.0,
                    color,
                );
            }
        }
        let clipboard = egui::Id::unique("drum-page-clipboard");
        for (i, label) in ["COPY", "PASTE", "DUP"].into_iter().enumerate() {
            if button(
                ui,
                rack,
                rack.rect(28.0 + i as f32 * 60.0, y + 207.0, 55.0, 18.0),
                (row, label),
                label,
                false,
            )
            .on_hover_text(["Copy page", "Paste page", "Duplicate to next page"][i])
            .clicked()
            {
                match i {
                    0 => {
                        let values = self.drum_page(row, page);
                        ui.data_mut(|d| d.insert_temp(clipboard, values));
                    }
                    1 => {
                        if let Some(values) = ui.data(|d| d.get_temp::<[[u8; 12]; 16]>(clipboard)) {
                            self.drum_paste_page(row, page, values);
                        }
                    }
                    _ if page + 1 < length / 16 => {
                        let values = self.drum_page(row, page);
                        self.drum_paste_page(row, page + 1, values);
                        page += 1;
                        follow = false;
                    }
                    _ => {}
                }
            }
        }
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rack.rect(28.0, y + 228.0, 176.0, 20.0))
                .id_salt(("drum-follow-control", row)),
            |ui| {
                ui.checkbox(&mut follow, "FOLLOW");
            },
        );
        ui.data_mut(|d| {
            d.insert_temp(page_id, page);
            d.insert_temp(follow_id, follow);
        });
        page
    }

    fn rack_mixer(&mut self, ui: &mut Ui, rack: Rack, row: usize, y: f32) {
        if row >= 2 {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(rack.rect(858.0, y + 129.0, 176.0, 23.0))
                    .id_salt(("drum-trim", row)),
                |ui| {
                    ui.horizontal(|ui| {
                        let response = ui
                            .add(
                                crate::midi::drag_value(
                                    ui,
                                    &mut self.studio.settings.drum_gain_db[row - 2],
                                )
                                .range(-12.0..=12.0)
                                .speed(0.1)
                                .fixed_decimals(1)
                                .prefix("TRIM ")
                                .suffix(" dB"),
                            )
                            .midi_menu(
                                ui,
                                if row == 2 {
                                    "studio.trim808"
                                } else {
                                    "studio.trim909"
                                },
                            );
                        let reset = ui
                            .small_button("0 dB")
                            .on_hover_text("Reset drum output trim");
                        if reset.clicked() {
                            self.studio.settings.drum_gain_db[row - 2] = 0.0;
                        }
                        if response.changed() || reset.clicked() {
                            self.studio.changed();
                            self.doc.modified = true;
                        }
                    });
                },
            );
        }
        ui.painter().line_segment(
            [
                rack.rect(846.0, y + 10.0, 0.0, 0.0).min,
                rack.rect(
                    846.0,
                    y + ROWS[row].1 - 10.0,
                    0.0,
                    0.0,
                )
                .min,
            ],
            Stroke::new(rack.scale, BORDER),
        );
        let mixer = format!("mixer{}", row + 1);
        rack.text(ui, 859.0, y + 19.0, 10.0, "MIX", DIM);
        let mute = self.panel.toggle_on(&format!("{mixer}.mute"));
        if machine_power_button(
            ui,
            rack.rect(991.0, y + 9.0, 42.0, 19.0),
            rack.scale,
            &format!("{mixer}.mute"),
            mute,
        )
        .clicked()
        {
            self.panel.press(&format!("{mixer}.mute"), 0.0);
        }
        self.rack_fader(
            ui,
            rack,
            &format!("{mixer}.level"),
            rack.rect(862.0, y + 36.0, 12.0, 43.0),
            true,
        );
        self.rack_knob(
            ui,
            rack,
            &format!("{mixer}.pan"),
            "PAN",
            rack.rect(912.0, y + 33.0, 32.0, 47.0),
        );
        self.rack_knob(
            ui,
            rack,
            &format!("{mixer}.delay"),
            if row >= 2 { "KIT DLY" } else { "DELAY" },
            rack.rect(974.0, y + 33.0, 32.0, 47.0),
        );
        let meter = self.panel.studio_meters[row];
        mix_meter(ui, rack.rect(888.0, y + 38.0, 5.0, 40.0), meter);
        for (i, name) in ["DIST", "PCF", "COMP", "REV"].into_iter().enumerate() {
            let key = name.to_ascii_lowercase();
            let id = format!("{mixer}.{key}");
            let on = if i == 3 {
                self.studio.settings.enabled && self.studio.settings.sends[row] > 0.0
            } else {
                self.panel.insert_active(&id)
            };
            if accent_button(
                ui,
                rack,
                rack.rect(858.0 + i as f32 * 44.0, y + 89.0, 41.0, 21.0),
                (row, "route", i),
                name,
                on,
                FX,
            )
            .midi_menu(
                ui,
                &if i == 3 {
                    format!("studio.send{}", row + 1)
                } else {
                    id.clone()
                },
            )
            .on_hover_text(insert_hint(&key))
            .clicked()
            {
                if i == 3 {
                    let settings = &mut self.studio.settings;
                    toggle_reverb(&mut settings.enabled, &mut settings.sends[row]);
                    self.studio.changed();
                    self.doc.modified = true;
                } else {
                    self.panel.press(&id, 0.0);
                }
            }
        }
    }

    fn rack_knob(&mut self, ui: &mut Ui, rack: Rack, id: &str, label: &str, rect: Rect) {
        let mut value = self.panel.knob(id);
        let response = mix_knob(ui, rack.scale, id, label, rect, &mut value);
        if response.dragged_by(egui::PointerButton::Primary) {
            self.panel.held = Some(id.to_string());
        }
        if response.changed() {
            self.panel.set_knob(id, value);
        }
    }

    fn rack_fader(&mut self, ui: &mut Ui, rack: Rack, id: &str, rect: Rect, vertical: bool) {
        let mut value = self.panel.fader(id);
        let response = mix_fader(ui, rack.scale, id, rect, vertical, &mut value);
        if response.dragged_by(egui::PointerButton::Primary) || response.clicked() {
            self.panel.held = Some(id.to_string());
        }
        if response.changed() {
            self.panel.set_fader(id, value);
        }
    }

    fn rack_advanced(&mut self, ui: &mut Ui) {
        let id = egui::Id::unique("graphite-edit");
        let Some(row) = ui.ctx().data(|d| d.get_temp::<Option<usize>>(id)).flatten() else {
            return;
        };
        if row < 2 && self.studio.settings.synth_slots[row].editing_synth() {
            self.acid_editor(ui, row, id);
            return;
        }
        let title = if row < 4 {
            format!("{} / Detailed editor", MACHINES[row])
        } else {
            "Transport / Detailed editor".into()
        };
        let mut open = true;
        let section = if row < 2 {
            format!("tb303_{}", row + 1)
        } else if row == 2 {
            "tr808".into()
        } else if row == 3 {
            "tr909".into()
        } else {
            "transport".into()
        };
        egui::Window::new(title)
            .open(&mut open)
            .default_width(520.0)
            .vscroll(true)
            .show(ui.ctx(), |ui| {
                ui.label("All original controls, connected to the same MIDI assignments.");
                for c in layout::controls().into_iter().filter(|c| {
                    c.section == section
                        || (row < 4
                            && (c.section == format!("pattern{}", row + 1)
                                || c.section == format!("mixer{}", row + 1)))
                }) {
                    let label = c.name().replace('_', " ");
                    match c.kind.as_str() {
                        "knob" => {
                            let mut v = self.panel.knob(&c.id);
                            if ui
                                .add(crate::midi::slider(ui, &mut v, 0..=1000).text(label))
                                .midi_menu(ui, &c.id)
                                .changed()
                            {
                                self.panel.set_knob(&c.id, v);
                            }
                        }
                        "fader" => {
                            let mut v = self.panel.fader(&c.id);
                            if ui
                                .add(crate::midi::slider(ui, &mut v, 0..=999).text(label))
                                .midi_menu(ui, &c.id)
                                .changed()
                            {
                                self.panel.set_fader(&c.id, v);
                            }
                        }
                        "toggle" | "radio" => {
                            let mut on = self.panel.toggle_on(&c.id);
                            if ui.checkbox(&mut on, label).midi_menu(ui, &c.id).changed() {
                                self.panel.press(&c.id, 0.0);
                            }
                        }
                        "hswitch" | "vswitch" => {
                            let mut v = self.panel.switch_position(&c.id);
                            ui.horizontal(|ui| {
                                ui.label(label);
                                for value in 0..=1 {
                                    if ui
                                        .selectable_value(&mut v, value, value.to_string())
                                        .midi_menu(ui, &c.id)
                                        .changed()
                                    {
                                        self.panel.set_switch(&c.id, value);
                                    }
                                }
                            });
                        }
                        "trigger" => {
                            if ui.button(label).clicked() {
                                self.panel.press(&c.id, 0.0);
                            }
                        }
                        "repeat" => {
                            if ui.button(label).clicked() {
                                self.panel.arrow(&c.id);
                            }
                        }
                        "display" => {
                            ui.label(format!(
                                "{label}: {}",
                                self.panel.display(&c.id).unwrap_or(0)
                            ));
                        }
                        _ => {}
                    }
                }
            });
        if !open {
            ui.ctx().data_mut(|d| d.insert_temp(id, None::<usize>));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_button_labels_fit_their_original_click_areas() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for scale in [0.6, 0.9, 1.2] {
                let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(41.0, 18.0) * scale);
                for text in ["COMP", "PCF", "DIST", "REV", "CON", "CLA", "MAR"] {
                    let font = fitted_button_font(ui, rect, text, 9.5 * scale, scale);
                    let galley = ui.painter().layout_no_wrap(text.into(), font, INK);
                    assert!(galley.size().x <= rect.width() - 7.0 * scale, "{text}");
                    assert!(galley.size().y <= rect.height() - 3.0 * scale, "{text}");
                }
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn extended_phrases_keep_the_entire_rack_geometry_stable() {
        fn labels(shape: &egui::Shape, found: &mut Vec<(String, Rect)>) {
            match shape {
                egui::Shape::Text(text) => {
                    found.push((
                        text.galley.text().into(),
                        text.galley.rect.translate(text.pos.to_vec2()),
                    ));
                }
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        labels(shape, found);
                    }
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut app = App::new(crate::model::Panel::new(), None);
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT) * 0.9);
        let rack = Rack::fit(canvas);
        let mut baseline = None;
        for lengths in [[16, 16], [32, 16], [64, 32], [64, 64], [16, 64], [16, 16]] {
            for (i, length) in lengths.into_iter().enumerate() {
                app.drum_set_length(i + 2, length);
            }
            let mut panels = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(canvas),
                    ..Default::default()
                },
                |ui| {
                    panels = Some(app.graphite_rack(ui, canvas));
                },
            );
            let mut text = Vec::new();
            for shape in &output.shapes {
                labels(&shape.shape, &mut text);
            }
            let stable: Vec<_> = text
                .iter()
                .filter(|(label, _)| {
                    matches!(
                        label.as_str(),
                        "ACID RECALL"
                            | "TB-303 A"
                            | "TB-303 B"
                            | "TR-808"
                            | "TR-909"
                            | "TUNE"
                            | "MIX"
                            | "BD"
                            | "SWING"
                    )
                })
                .cloned()
                .collect();
            let geometry = (panels.unwrap(), stable, sidechain_areas(canvas));
            if let Some(ref expected) = baseline {
                assert_eq!(&geometry, expected, "lengths {lengths:?}");
            } else {
                baseline = Some(geometry);
            }
            for (row, area) in sidechain_areas(canvas).into_iter().enumerate() {
                assert_eq!(area, rack.rect(858.0, ROWS[row].0 + 119.0, 176.0, 39.0));
                assert!(canvas.contains_rect(area));
            }
            for (i, length) in lengths.into_iter().enumerate() {
                let controls = rack.rect(28.0, ROWS[i + 2].0 + 150.0, 176.0, 98.0);
                let pages: Vec<_> = text
                    .iter()
                    .filter(|(label, rect)| label.contains('·') && controls.contains_rect(*rect))
                    .collect();
                assert_eq!(pages.len(), if length > 16 { length / 16 } else { 0 });
            }
            output.textures_delta.clear();
        }
    }

    #[test]
    fn compact_drum_pages_remain_clickable_and_edit_the_selected_page() {
        fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) {
            let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT));
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(canvas),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.graphite_rack(ui, canvas);
                },
            );
            output.textures_delta.clear();
        }
        fn click(ctx: &egui::Context, app: &mut App, pos: Pos2) {
            frame(ctx, app, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    ctx,
                    app,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                );
            }
        }
        for row in [2, 3] {
            let ctx = egui::Context::default();
            let mut app = App::new(Panel::new(), None);
            let rack = Rack::fit(Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT)));
            let y = ROWS[row].0;
            frame(&ctx, &mut app, vec![]);
            click(
                &ctx,
                &mut app,
                rack.rect(166.0, y + 94.0, 33.0, 19.0).center(),
            );
            assert_eq!(app.drum_length(row), 64);
            // Fourth page in the left two-by-two selector, then the unchanged first step.
            click(
                &ctx,
                &mut app,
                rack.rect(118.0, y + 177.0, 85.0, 24.0).center(),
            );
            let instrument = if row == 2 {
                app.panel.inst808
            } else {
                app.panel.inst909
            };
            let first_page = app.drum_step(row, instrument, 0);
            app.drum_set_step(row, instrument, 48, 0);
            click(
                &ctx,
                &mut app,
                rack.rect(224.0, y + 226.0, 34.0, 19.0).center(),
            );
            assert_eq!(app.drum_step(row, instrument, 48), if row == 2 { 1 } else { 2 });
            assert_eq!(app.drum_step(row, instrument, 0), first_page);
        }
    }

    #[test]
    fn tb_note_context_menu_can_open_choices_and_select_a_named_note() {
        fn collect(shape: &egui::Shape, labels: &mut Vec<(String, Rect)>) {
            match shape {
                egui::Shape::Text(t) => labels.push((
                    t.galley.text().into(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect(shape, labels);
                    }
                }
                _ => {}
            }
        }
        fn frame(
            ctx: &egui::Context,
            app: &mut App,
            events: Vec<egui::Event>,
        ) -> Vec<(String, Rect)> {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT));
            let row = app.panel.focus;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| app.rack_tb(ui, Rack::fit(screen), row, ROWS[row].0),
            );
            let mut labels = Vec::new();
            for shape in &output.shapes {
                collect(&shape.shape, &mut labels);
            }
            output.textures_delta.clear();
            labels
        }
        fn click(
            ctx: &egui::Context,
            app: &mut App,
            pos: Pos2,
            button: egui::PointerButton,
        ) -> Vec<(String, Rect)> {
            frame(ctx, app, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    ctx,
                    app,
                    vec![egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: Default::default(),
                    }],
                );
            }
            frame(ctx, app, vec![])
        }
        for (row, initial, target, expected) in [(0, 0, "D", 2), (1, 5, "A#", 10)] {
            let ctx = egui::Context::default();
            let mut app = App::new(Panel::new(), None);
            app.panel.focus = row;
            let note = &mut app.panel.synth[row].patterns[0][2];
            note.note = initial;
            note.rest = false;
            note.accent = true;
            note.slide = true;
            note.up = true;
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT));
            let step = Rack::fit(screen)
                .rect(300.0, ROWS[row].0 + 126.0, 34.0, 27.0)
                .center();
            frame(&ctx, &mut app, vec![]);
            let labels = click(&ctx, &mut app, step, egui::PointerButton::Secondary);
            let choice = labels
                .iter()
                .find(|(s, _)| s == target)
                .unwrap_or_else(|| panic!("Named note choices did not open: {labels:?}"))
                .1
                .center();
            click(&ctx, &mut app, choice, egui::PointerButton::Primary);
            click(
                &ctx,
                &mut app,
                Pos2::new(1000.0, 1000.0),
                egui::PointerButton::Primary,
            );
            let note = app.panel.synth[row].patterns[0][2];
            assert_eq!(note.note, expected, "TB {}", row + 1);
            assert_eq!(app.panel.synth[row].edit, 2);
            assert!(!note.rest);
            assert!(note.accent && note.slide && note.up);
            assert!(!note.down);
        }
    }

    #[test]
    fn tb_step_menu_shows_note_names_and_keeps_accent_and_slide_visible() {
        fn labels(shape: &egui::Shape, text: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => text.push(t.galley.text().into()),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        labels(shape, text);
                    }
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut app = App::new(Panel::new(), None);
        let note = &mut app.panel.synth[0].patterns[0][2];
        note.note = 5;
        note.rest = false;
        note.accent = true;
        note.slide = true;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT));
        let rack = Rack::fit(screen);
        let position = rack.rect(300.0, ROWS[0].0 + 126.0, 34.0, 27.0).center();
        let mut text = Vec::new();
        for pressed in [None, Some(true), Some(false), None] {
            let events = pressed.map_or_else(Vec::new, |pressed| {
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]
            });
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| app.rack_tb(ui, rack, 0, ROWS[0].0),
            );
            text.clear();
            for shape in &output.shapes {
                labels(&shape.shape, &mut text);
            }
            output.textures_delta.clear();
        }
        for label in ["STEP 03", "Note", "F", "A", "S", "Rest", "Accent", "Slide"] {
            assert!(
                text.iter().any(|text| text == label),
                "Missing {label}: {text:?}"
            );
        }
        assert!(!text.iter().any(|text| text == "5"));
        assert_eq!(app.panel.synth[0].patterns[0][2].note, 5);
        assert!(app.panel.synth[0].patterns[0][2].accent);
        assert!(app.panel.synth[0].patterns[0][2].slide);
    }

    #[test]
    fn peak_meter_uses_dbfs_and_draws_orange_and_latched_red() {
        let ctx = egui::Context::default();
        let orange = meter_color(-3.0);
        let red = meter_color(0.0);
        assert!((meter_db(0.5) + 6.0206).abs() < 0.001);
        assert!((meter_position(-24.0) - 0.4).abs() < 0.001);
        assert!((meter_position(-3.0) - 0.9).abs() < 0.001);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            mix_meter(
                ui,
                Rect::from_min_size(egui::pos2(20.0, 20.0), Vec2::new(8.0, 100.0)),
                orb_engine::studio::meter::Reading {
                    peak: 0.8,
                    hold: 1.2,
                    clip: true,
                },
            );
        });
        out.textures_delta.clear();
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == orange))
        );
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == red))
        );
    }
    use crate::model::Panel;

    #[test]
    fn native_arp_buttons_apply_each_tbs_settings_without_opening_the_editor() {
        for row in 0..2 {
            let ctx = egui::Context::default();
            let mut app = App::new(Panel::new(), None);
            app.arpeggiator.options[row].root = if row == 0 { 0 } else { 9 };
            app.arpeggiator.options[row].length = 7;
            app.panel.press(&format!("pattern{}.bankD", row + 1), 0.0);
            app.panel
                .press(&format!("pattern{}.pattern8", row + 1), 0.0);
            let before = [app.panel.pattern_bytes(0), app.panel.pattern_bytes(1)];
            let expected = app.arpeggiator_preview(row).unwrap().bytes;
            let selected = app.panel.rows[row].pattern;
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT));
            let position = Rack::fit(screen)
                .rect(685.0, ROWS[row].0 + 9.0, 49.0, 19.0)
                .center();
            for pressed in [None, Some(true), Some(false)] {
                let events = pressed.map_or_else(Vec::new, |pressed| {
                    vec![
                        egui::Event::PointerMoved(position),
                        egui::Event::PointerButton {
                            pos: position,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::default(),
                        },
                    ]
                });
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        app.graphite_rack(ui, screen);
                    },
                );
                output.textures_delta.clear();
            }
            assert_eq!(app.panel.pattern_bytes(row), expected);
            assert_eq!(app.panel.pattern_bytes(1 - row), before[1 - row]);
            assert_eq!(app.panel.rows[row].pattern, selected);
            assert_eq!(app.arpeggiator.open, [false, false]);
            assert!(app.doc.modified);
            assert!(app.undo_arpeggiator(row));
            assert_eq!(app.panel.pattern_bytes(row), before[row]);
        }
    }

    #[test]
    fn every_real_drum_parameter_is_directly_available_with_no_invented_controls() {
        use std::collections::BTreeSet;
        for (section, voices) in [("tr808", VOICES_808), ("tr909", VOICES_909)] {
            let actual: BTreeSet<_> = layout::controls()
                .into_iter()
                .filter(|c| c.section == section && c.kind == "knob")
                .map(|c| c.id)
                .collect();
            let exposed: BTreeSet<_> = voices
                .iter()
                .flat_map(|voice| voice.iter())
                .map(|(name, _)| format!("{section}.{name}"))
                .collect();
            assert_eq!(
                exposed, actual,
                "The {section} face must expose its real voice controls"
            );
        }
    }

    #[test]
    fn drum_attack_decay_and_snappy_are_directly_draggable_on_the_rack() {
        for (id, row, instrument, parameter) in [
            ("tr808.bd_decay", 2, 1, 2),
            ("tr808.sd_snappy", 2, 2, 2),
            ("tr909.bd_attack", 3, 1, 2),
            ("tr909.sd_snappy", 3, 2, 3),
        ] {
            let ctx = egui::Context::default();
            let mut app = App::new(Panel::new(), None);
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT));
            let rack = Rack::fit(screen);
            let pitch = if row == 3 { 30.0 } else { 40.0 };
            let pos = rack
                .rect(
                    236.0 + instrument as f32 * 50.0,
                    ROWS[row].0 + 35.0 + parameter as f32 * pitch,
                    22.0,
                    pitch,
                )
                .center();
            let before = app.panel.knob(id);
            let moved = pos - Vec2::new(0.0, 20.0);
            for events in [
                vec![],
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
                vec![egui::Event::PointerMoved(moved)],
                vec![egui::Event::PointerButton {
                    pos: moved,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                }],
            ] {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        app.graphite_rack(ui, screen);
                    },
                );
                output.textures_delta.clear();
            }
            assert!(
                app.panel.knob(id) > before,
                "{id} must be editable without opening EDIT"
            );
            assert!(app.panel.events.iter().any(|event|
                matches!(event, crate::model::Event::Set { id: changed, .. } if changed == id)));
        }
    }

    #[test]
    fn native_rack_does_not_push_the_menu_to_the_bottom() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut app = App::new(Panel::new(), None);
        app.studio.modern = true;
        app.menu = true;
        let mut menu_bottom = 0.0;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT))),
                ..Default::default()
            },
            |ui| {
                app.show(ui);
                menu_bottom = ui.cursor().top();
            },
        );
        assert!(
            menu_bottom < 70.0,
            "The menu must remain at the top of its parent UI"
        );
        output.textures_delta.clear();
    }

    #[test]
    fn master_controls_are_independent_and_clickable_in_studio_and_performance() {
        for (size, live) in [
            (Vec2::new(WIDTH, HEIGHT), false),
            (Vec2::new(860.0, 492.0), true),
        ] {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            let mut app = App::new(Panel::new(), None);
            app.studio.modern = true;
            app.set_performance(live);
            // Old projects may have a master route and a bypassed processor.
            app.panel.adopt("mixer.comp_id", 1);
            app.panel.adopt("comp.on", 0);
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let frame = |app: &mut App, events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| app.show(ui),
                );
                out.textures_delta.clear();
            };
            let bounds = |id: &str| {
                ctx.read_response(egui::Id::unique(("graphite-button", id)))
                    .unwrap()
                    .interact_rect
            };
            let click = |app: &mut App, id: &str| {
                let pos = bounds(id).center();
                for pressed in [true, false] {
                    frame(
                        app,
                        vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::default(),
                            },
                        ],
                    );
                }
            };
            frame(&mut app, vec![]);
            let comp = bounds("master.comp");
            let limit = bounds("master.limiter");
            assert!(screen.contains_rect(comp) && screen.contains_rect(limit));
            assert!(comp.right() < limit.left());
            assert!(limit.right() < bounds("stage-fullscreen").left());
            assert!(!app.panel.toggle_on("master.comp"));
            assert!(app.master_limiter_enabled());
            click(&mut app, "master.comp");
            assert!(app.panel.toggle_on("master.comp") && app.panel.toggle_on("comp.on"));
            assert!(app.master_limiter_enabled());
            click(&mut app, "master.limiter");
            assert!(!app.master_limiter_enabled());
            assert!(app.panel.toggle_on("master.comp"));
            click(&mut app, "master.comp");
            assert!(!app.panel.toggle_on("master.comp") && !app.master_limiter_enabled());
            click(&mut app, "master.limiter");
            assert!(app.master_limiter_enabled());
        }
    }

    #[test]
    fn sidechain_controls_stay_on_the_right() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT));
        for area in sidechain_areas(rect) {
            assert!(rect.contains_rect(area));
            assert!(area.left() > rect.center().x);
        }
    }
}
