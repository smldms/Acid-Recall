//! Graphite rack adapted from orb-ui/src/graphite_rack.rs to host parameters.
use crate::params::{Machine, Parameters};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[path = "editor_focus.rs"]
mod focus;
#[path = "editor_generator.rs"]
mod generator;

const ACID: Color32 = Color32::from_rgb(190, 215, 126);
const INK: Color32 = Color32::from_rgb(232, 234, 231);
const DIM: Color32 = Color32::from_rgb(133, 138, 136);
const FACE: Color32 = Color32::from_rgb(29, 31, 32);
const BORDER: Color32 = Color32::from_rgb(54, 58, 57);
const MACHINES: [&str; 4] = ["TB-303 A", "TB-303 B", "TR-808", "TR-909"];
const NOTES: [&str; 13] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B", "C+",
];
const ROWS: [(f32, f32); 4] = [
    (84.0, 168.0),
    (262.0, 168.0),
    (440.0, 250.0),
    (700.0, 250.0),
];
// Original voice grouping; indices address host parameters, not engine payload bytes.
const V808: [&[(usize, &str)]; 12] = [
    &[(0, "LEVEL")],
    &[(1, "LEVEL"), (2, "TONE"), (3, "DECAY")],
    &[(4, "LEVEL"), (5, "TONE"), (6, "SNAPPY")],
    &[(7, "LEVEL"), (8, "TUNE")],
    &[(10, "LEVEL"), (11, "TUNE")],
    &[(13, "LEVEL"), (14, "TUNE")],
    &[(16, "LEVEL")],
    &[(18, "LEVEL")],
    &[(20, "LEVEL")],
    &[(21, "LEVEL"), (22, "TONE"), (23, "DECAY")],
    &[(24, "LEVEL"), (25, "DECAY")],
    &[(26, "LEVEL")],
];
const V909: [&[(usize, &str)]; 12] = [
    &[(0, "LEVEL"), (27, "FLAM")],
    &[(1, "LEVEL"), (2, "TUNE"), (3, "ATTACK"), (4, "DECAY")],
    &[(5, "LEVEL"), (6, "TUNE"), (7, "TONE"), (8, "SNAPPY")],
    &[(9, "LEVEL"), (10, "TUNE"), (11, "DECAY")],
    &[(12, "LEVEL"), (13, "TUNE"), (14, "DECAY")],
    &[(15, "LEVEL"), (16, "TUNE"), (17, "DECAY")],
    &[(18, "LEVEL")],
    &[(19, "LEVEL")],
    &[(28, "LEVEL"), (21, "DECAY")],
    &[(20, "LEVEL"), (22, "DECAY")],
    &[(23, "LEVEL"), (24, "TUNE")],
    &[(25, "LEVEL"), (26, "TUNE")],
];
const N808: [&str; 12] = [
    "AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CB", "CY", "OH", "CH",
];
const N909: [&str; 12] = [
    "AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CC", "RC",
];
const MIDI808: [u8; 12] = [0, 36, 38, 41, 45, 48, 37, 39, 56, 49, 46, 42];
const MIDI909: [u8; 12] = [0, 36, 38, 41, 45, 48, 37, 39, 42, 46, 49, 51];

#[derive(Clone, Copy)]
struct Rack {
    origin: Pos2,
    scale: f32,
}
impl Rack {
    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(
            self.origin + Vec2::new(x, y) * self.scale,
            Vec2::new(w, h) * self.scale,
        )
    }
    fn text(self, ui: &Ui, x: f32, y: f32, size: f32, text: &str, color: Color32) {
        ui.painter().text(
            self.origin + Vec2::new(x, y) * self.scale,
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(size * self.scale),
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

fn set<P: Param>(setter: &ParamSetter, parameter: &P, value: P::Plain) {
    setter.begin_set_parameter(parameter);
    setter.set_parameter(parameter, value);
    setter.end_set_parameter(parameter);
}

fn button(
    ui: &mut Ui,
    rack: Rack,
    rect: Rect,
    id: impl std::hash::Hash,
    label: &str,
    on: bool,
) -> egui::Response {
    let response = ui.interact(rect, ui.id().with(id), Sense::click());
    let fill = if on {
        ACID
    } else if response.hovered() {
        Color32::from_rgb(62, 67, 63)
    } else {
        Color32::from_rgb(40, 44, 43)
    };
    ui.painter().rect_filled(rect, 3.0 * rack.scale, fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0 * rack.scale),
        if on { Color32::BLACK } else { INK },
    );
    response
}

fn knob<P: Param>(
    ui: &mut Ui,
    rack: Rack,
    rect: Rect,
    label: &str,
    parameter: &P,
    setter: &ParamSetter,
    id: impl std::hash::Hash,
) {
    let response = ui.interact(rect, ui.id().with(id), Sense::click_and_drag());
    if response.drag_started() {
        setter.begin_set_parameter(parameter);
    }
    if response.dragged() {
        let delta =
            ui.input(|i| -i.pointer.delta().y * if i.modifiers.shift { 0.0008 } else { 0.004 });
        setter.set_parameter_normalized(
            parameter,
            (parameter.unmodulated_normalized_value() + delta).clamp(0.0, 1.0),
        );
    }
    if response.drag_stopped() {
        setter.end_set_parameter(parameter);
    }
    if response.double_clicked() {
        set(setter, parameter, parameter.default_plain_value());
    }
    let value = parameter.unmodulated_normalized_value();
    let r = rect.width() * 0.43;
    let center = Pos2::new(rect.center().x, rect.top() + rect.width() * 0.5);
    ui.painter()
        .circle_filled(center, r * 0.72, Color32::from_rgb(43, 47, 46));
    ui.painter()
        .circle_stroke(center, r * 0.72, Stroke::new(rack.scale, BORDER));
    let point = |angle: f32, radius: f32| center + Vec2::new(angle.sin(), -angle.cos()) * radius;
    let start = -std::f32::consts::PI * 0.75;
    let sweep = std::f32::consts::PI * 1.5;
    for (fraction, color) in [(1.0, BORDER), (value, ACID)] {
        let arc = (0..=36)
            .map(|n| point(start + sweep * fraction * n as f32 / 36.0, r))
            .collect();
        ui.painter()
            .add(egui::Shape::line(arc, Stroke::new(1.7 * rack.scale, color)));
    }
    let angle = start + sweep * value;
    ui.painter().line_segment(
        [point(angle, r * 0.25), point(angle, r * 0.60)],
        Stroke::new(2.0 * rack.scale, INK),
    );
    ui.painter().text(
        Pos2::new(rect.center().x, rect.bottom() - 3.0 * rack.scale),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.0 * rack.scale),
        DIM,
    );
    response.on_hover_text(format!(
        "{}: {}\nDrag vertically; Shift: fine. Double-click: reset.",
        parameter.name(),
        parameter.normalized_value_to_string(value, true)
    ));
}

#[derive(Default)]
struct State {
    voices: [usize; 2],
    clipboard: Option<([i32; 16], [i32; 16], bool)>,
    random: u32,
    mapping_help: bool,
    generator: generator::Generator,
}

fn patterns(
    ui: &mut Ui,
    rack: Rack,
    y: f32,
    row: usize,
    m: &Machine,
    setter: &ParamSetter,
    state: &mut State,
) {
    let pattern = m.pattern.value();
    for i in 0..8 {
        if button(
            ui,
            rack,
            rack.rect(28.0 + i as f32 * 22.5, y + 39.0, 20.0, 22.0),
            (row, "pattern", i),
            &(i + 1).to_string(),
            pattern % 8 == i,
        )
        .clicked()
        {
            set(setter, &m.pattern, pattern / 8 * 8 + i);
        }
    }
    for (i, label) in ["A", "B", "C", "D"].iter().enumerate() {
        if button(
            ui,
            rack,
            rack.rect(28.0 + i as f32 * 45.0, y + 67.0, 42.0, 20.0),
            (row, "bank", i),
            label,
            pattern / 8 == i as i32,
        )
        .clicked()
        {
            set(setter, &m.pattern, i as i32 * 8 + pattern % 8);
        }
    }
    let length = &m.lengths[pattern as usize].value;
    rack.text(
        ui,
        28.0,
        y + 104.0,
        10.0,
        &format!("LENGTH {:02}", length.value()),
        DIM,
    );
    for (i, delta) in [-1, 1].iter().enumerate() {
        if button(
            ui,
            rack,
            rack.rect(122.0 + i as f32 * 28.0, y + 94.0, 24.0, 20.0),
            (row, "length", i),
            if *delta < 0 { "-" } else { "+" },
            false,
        )
        .clicked()
        {
            set(setter, length, (length.value() + delta).clamp(1, 16));
        }
    }
    let offset = pattern as usize * 16;
    for (i, label) in ["COPY", "PASTE", "RND", "CLEAR"].iter().enumerate() {
        if button(
            ui,
            rack,
            rack.rect(28.0 + i as f32 * 45.0, y + 124.0, 42.0, 21.0),
            (row, "tools", i),
            label,
            false,
        )
        .clicked()
        {
            if i == 0 {
                state.clipboard = Some((
                    std::array::from_fn(|s| m.steps[offset + s].value.value()),
                    std::array::from_fn(|s| {
                        m.details.get(offset + s).map_or(0, |v| v.value.value())
                    }),
                    row < 2,
                ));
            } else {
                for s in 0..16 {
                    let value = match i {
                        1 => match state.clipboard {
                            Some((data, _, synth)) if synth == (row < 2) => data[s],
                            _ => continue,
                        },
                        2 => {
                            state.random =
                                state.random.wrapping_mul(1664525).wrapping_add(1013904223);
                            let n = state.random;
                            if row < 2 {
                                [0, 3, 5, 7, 10][(n as usize >> 8) % 5]
                                    | if n & 3 == 0 { 32 } else { 0 }
                                    | if n & 7 == 1 { 16 } else { 0 }
                                    | if n & 15 == 2 { 256 } else { 0 }
                            } else {
                                (if s % 4 == 0 { 2 } else { 0 })
                                    | (if s % 8 == 4 { 4 } else { 0 })
                                    | (if n & 1 == 0 {
                                        1 << if row == 2 { 11 } else { 8 }
                                    } else {
                                        0
                                    })
                            }
                        }
                        _ => {
                            if row < 2 {
                                256
                            } else {
                                0
                            }
                        }
                    };
                    set(setter, &m.steps[offset + s].value, value);
                    if let Some(details) = m.details.get(offset + s) {
                        let value = if i == 1 {
                            state.clipboard.map_or(0, |(_, data, _)| data[s])
                        } else {
                            0
                        };
                        set(setter, &details.value, value);
                    }
                }
            }
        }
    }
}

fn tb(
    ui: &mut Ui,
    rack: Rack,
    row: usize,
    y: f32,
    m: &Machine,
    setter: &ParamSetter,
    step: Option<usize>,
) {
    for (i, label) in ["TUNE", "CUTOFF", "RESONANCE", "ENV MOD", "DECAY", "ACCENT"]
        .iter()
        .enumerate()
    {
        knob(
            ui,
            rack,
            rack.rect(241.0 + i as f32 * 96.0, y + 35.0, 55.0, 68.0),
            label,
            &m.controls[i].value,
            setter,
            (row, "tb", i),
        );
    }
    let wave = &m.controls[6].value;
    if button(
        ui,
        rack,
        rack.rect(850.0, y + 44.0, 84.0, 24.0),
        (row, "wave"),
        if wave.value() == 0 { "SAW" } else { "SQUARE" },
        false,
    )
    .clicked()
    {
        set(setter, wave, 1 - wave.value());
    }
    rack.text(ui, 850.0, y + 87.0, 11.0, "MIDI: chromatic", DIM);
    rack.text(ui, 850.0, y + 104.0, 10.0, "Overlap = slide", DIM);
    rack.text(ui, 850.0, y + 120.0, 10.0, "Velocity >= 102 = accent", DIM);
    for s in 0..16 {
        let parameter = &m.steps[m.pattern.value() as usize * 16 + s].value;
        let value = parameter.value();
        let rect = rack.rect(224.0 + s as f32 * 38.0, y + 126.0, 34.0, 27.0);
        let label = if value & 256 != 0 {
            "-"
        } else {
            NOTES[(value as usize & 15).min(12)]
        };
        let response = button(ui, rack, rect, (row, "step", s), label, value & 256 == 0);
        if response.clicked() {
            set(setter, parameter, value ^ 256);
        }
        if step == Some(s) {
            ui.painter().rect_filled(
                rack.rect(225.0 + s as f32 * 38.0, y + 120.0, 32.0, 2.0),
                0.0,
                ACID,
            );
        }
        if value & 48 != 0 {
            ui.painter().text(
                rect.right_bottom(),
                Align2::RIGHT_BOTTOM,
                if value & 48 == 48 {
                    "AS"
                } else if value & 32 != 0 {
                    "A"
                } else {
                    "S"
                },
                FontId::proportional(8.0 * rack.scale),
                Color32::BLACK,
            );
        }
        response
            .on_hover_text("Click: gate. Right-click: note, accent, slide and octave.")
            .context_menu(|ui| {
                ui.label(format!("STEP {:02}", s + 1));
                egui::Grid::new((row, s, "notes"))
                    .num_columns(7)
                    .show(ui, |ui| {
                        for (n, name) in NOTES.iter().enumerate() {
                            if ui.selectable_label(value & 15 == n as i32, *name).clicked() {
                                set(setter, parameter, (value & !271) | n as i32);
                            }
                            if n % 7 == 6 {
                                ui.end_row();
                            }
                        }
                    });
                for (mask, name) in [
                    (256, "Rest"),
                    (32, "Accent"),
                    (16, "Slide"),
                    (64, "Octave +"),
                    (128, "Octave -"),
                ] {
                    let mut on = value & mask != 0;
                    if ui.checkbox(&mut on, name).changed() {
                        set(setter, parameter, value ^ mask);
                    }
                }
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn drums(
    ui: &mut Ui,
    rack: Rack,
    row: usize,
    y: f32,
    m: &Machine,
    setter: &ParamSetter,
    state: &mut State,
    step: Option<usize>,
) {
    let (voices, names, notes) = if row == 2 {
        (&V808, &N808, &MIDI808)
    } else {
        (&V909, &N909, &MIDI909)
    };
    for (i, voice_controls) in voices.iter().enumerate() {
        let x = 224.0 + i as f32 * 50.0;
        ui.painter().rect_filled(
            rack.rect(x, y + 33.0, 46.0, 165.0),
            3.0 * rack.scale,
            Color32::from_rgb(25, 28, 28),
        );
        for (k, &(index, label)) in voice_controls.iter().enumerate() {
            knob(
                ui,
                rack,
                rack.rect(x + 10.0, y + 35.0 + k as f32 * 40.0, 26.0, 39.0),
                label,
                &m.controls[index].value,
                setter,
                (row, "voice", i, k),
            );
        }
        if row == 2 && (3..=7).contains(&i) {
            let index = [9, 12, 15, 17, 19][i - 3];
            let parameter = &m.controls[index].value;
            let on = parameter.value() != 0;
            let labels = if i < 6 {
                ["CON", "TOM"]
            } else if i == 6 {
                ["CLAVE", "RIM"]
            } else {
                ["MAR", "CLAP"]
            };
            if button(
                ui,
                rack,
                rack.rect(x + 1.0, y + 171.0, 44.0, 19.0),
                (row, "switch", i),
                labels[usize::from(on)],
                on,
            )
            .clicked()
            {
                set(setter, parameter, i32::from(!on));
            }
        }
        if button(
            ui,
            rack,
            rack.rect(x, y + 198.0, 46.0, 21.0),
            (row, "select", i),
            names[i],
            state.voices[row - 2] == i,
        )
        .clicked()
        {
            state.voices[row - 2] = i;
        }
        rack.text(
            ui,
            x + 7.0,
            y + 229.0,
            9.0,
            &if i == 0 {
                "VEL".to_owned()
            } else {
                format!("MIDI {}", notes[i])
            },
            DIM,
        );
    }
    let voice = state.voices[row - 2];
    rack.text(
        ui,
        28.0,
        y + 170.0,
        11.0,
        &format!("EDIT {} / MIDI {}", names[voice], notes[voice]),
        ACID,
    );
    for s in 0..16 {
        let parameter = &m.steps[m.pattern.value() as usize * 16 + s].value;
        let mask = 1 << voice;
        let rect = rack.rect(
            28.0 + (s % 8) as f32 * 22.5,
            y + 185.0 + (s / 8) as f32 * 27.0,
            20.0,
            22.0,
        );
        let response = button(
            ui,
            rack,
            rect,
            (row, "hit", s),
            &(s + 1).to_string(),
            parameter.value() & mask != 0,
        );
        if response.clicked() {
            set(setter, parameter, parameter.value() ^ mask);
        }
        if row == 3 && voice > 0 {
            response
                .on_hover_text("Right-click: accent and flam.")
                .context_menu(|ui| {
                    let details = &m.details[m.pattern.value() as usize * 16 + s].value;
                    for (bit, label) in [(voice, "Accent"), (voice + 12, "Flam")] {
                        let mut on = details.value() & (1 << bit) != 0;
                        if ui.checkbox(&mut on, label).changed() {
                            set(setter, details, details.value() ^ (1 << bit));
                            set(setter, parameter, parameter.value() | mask);
                        }
                    }
                });
        }
        if step == Some(s) {
            ui.painter()
                .circle_filled(rect.center_top(), 2.0 * rack.scale, INK);
        }
    }
    rack.text(ui, 850.0, y + 52.0, 12.0, "MIDI DRUM NOTES", ACID);
    for (k, text) in [
        "BD = C1 (36)",
        "SD = D1 (38)",
        "CP = D#1 (39)",
        "CH = F#1 (42)",
        "OH = A#1 (46)",
        "Velocity = hit level",
    ]
    .iter()
    .enumerate()
    {
        rack.text(ui, 850.0, y + 78.0 + k as f32 * 21.0, 11.0, text, DIM);
    }
}

pub fn create(
    params: Arc<Parameters>,
    step: Arc<AtomicU32>,
    panic: Arc<AtomicBool>,
    preview: Arc<crate::preview::Shared>,
) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor.clone(),
        State {
            generator: generator::Generator::new(preview),
            ..State::default()
        },
        |ctx, _| {
            let mut visuals = egui::Visuals::dark();
            visuals.selection.bg_fill = ACID;
            visuals.selection.stroke.color = Color32::BLACK;
            ctx.set_visuals(visuals);
        },
        move |ctx, setter, state| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(Color32::from_rgb(12, 14, 14)))
                .show(ctx, |ui| {
                    if params.midi_mode.value() {
                        focus::show(ui, &params, setter, state, &panic);
                        return;
                    }
                    let avail = ui.max_rect();
                    let scale = (avail.width() / 1280.0).min(avail.height() / 1190.0);
                    let rack = Rack {
                        origin: avail.center() - Vec2::new(1280.0, 1190.0) * scale * 0.5,
                        scale,
                    };
                    rack.text(ui, 28.0, 29.0, 26.0, "ACID RECALL", ACID);
                    rack.text(ui, 29.0, 53.0, 11.0, "1.0 / VST3 / GRAPHITE", DIM);
                    for (i, (name, value)) in [("HOST MIDI", true), ("INTERNAL RACK", false)]
                        .iter()
                        .enumerate()
                    {
                        if button(
                            ui,
                            rack,
                            rack.rect(258.0 + i as f32 * 150.0, 23.0, 140.0, 29.0),
                            ("mode", i),
                            name,
                            params.midi_mode.value() == *value,
                        )
                        .clicked()
                        {
                            set(setter, &params.midi_mode, *value);
                        }
                    }
                    let focus = if params.midi_mode.value() {
                        format!("EDITING: {}", MACHINES[params.midi_target.value() as usize])
                    } else {
                        "INTERNAL RACK / ALL MACHINES".to_owned()
                    };
                    rack.text(ui, 580.0, 29.0, 20.0, &focus, ACID);
                    knob(
                        ui,
                        rack,
                        rack.rect(1150.0, 10.0, 45.0, 62.0),
                        "MASTER",
                        &params.gain,
                        setter,
                        "gain",
                    );
                    knob(
                        ui,
                        rack,
                        rack.rect(1080.0, 10.0, 45.0, 62.0),
                        "TEMPO",
                        &params.tempo,
                        setter,
                        "tempo",
                    );
                    for (i, (name, parameter)) in
                        [("HOST SYNC", &params.sync), ("PLAY", &params.play)]
                            .iter()
                            .enumerate()
                    {
                        if button(
                            ui,
                            rack,
                            rack.rect(580.0 + i as f32 * 110.0, 48.0, 100.0, 23.0),
                            ("transport", i),
                            name,
                            if params.midi_mode.value() {
                                i == 0
                            } else {
                                parameter.value()
                            },
                        )
                        .clicked()
                            && !params.midi_mode.value()
                        {
                            set(setter, *parameter, !parameter.value());
                        }
                    }
                    if button(
                        ui,
                        rack,
                        rack.rect(810.0, 48.0, 90.0, 23.0),
                        "panic",
                        "PANIC",
                        false,
                    )
                    .clicked()
                    {
                        panic.store(true, Ordering::Relaxed);
                    }
                    let current = if params.midi_mode.value() {
                        None
                    } else {
                        Some(step.load(Ordering::Relaxed) as usize)
                    };
                    for (row, &(y, height)) in ROWS.iter().enumerate() {
                        let m = params.machines()[row];
                        rack.card(ui, rack.rect(14.0, y, 1030.0, height));
                        rack.card(ui, rack.rect(1054.0, y, 212.0, height));
                        let target = params.midi_target.value() == row as i32;
                        rack.text(
                            ui,
                            28.0,
                            y + 20.0,
                            18.0,
                            MACHINES[row],
                            if target { ACID } else { INK },
                        );
                        if button(
                            ui,
                            rack,
                            rack.rect(850.0, y + 8.0, 174.0, 23.0),
                            (row, "input"),
                            if target && params.midi_mode.value() {
                                "MIDI INPUT ACTIVE"
                            } else {
                                "PLAY FROM MIDI"
                            },
                            target && params.midi_mode.value(),
                        )
                        .clicked()
                        {
                            set(setter, &params.midi_target, row as i32);
                            set(setter, &params.midi_mode, true);
                        }
                        patterns(ui, rack, y, row, m, setter, state);
                        if row < 2 {
                            tb(ui, rack, row, y, m, setter, current);
                        } else {
                            drums(ui, rack, row, y, m, setter, state, current);
                        }
                        for (i, (label, parameter)) in [
                            ("LEVEL", &m.level),
                            ("PAN", &m.pan),
                            ("DELAY", &m.send),
                            ("REVERB", &m.reverb_send),
                        ]
                        .iter()
                        .enumerate()
                        {
                            knob(
                                ui,
                                rack,
                                rack.rect(1066.0 + i as f32 * 49.0, y + 35.0, 36.0, 58.0),
                                label,
                                *parameter,
                                setter,
                                (row, "mix", i),
                            );
                        }
                        for (i, (label, parameter)) in [("ON", &m.enabled), ("DIST", &m.distortion)]
                            .iter()
                            .enumerate()
                        {
                            if button(
                                ui,
                                rack,
                                rack.rect(1066.0 + i as f32 * 65.0, y + 112.0, 59.0, 23.0),
                                (row, "mix-switch", i),
                                label,
                                parameter.value(),
                            )
                            .clicked()
                            {
                                set(setter, *parameter, !parameter.value());
                            }
                        }
                        let route = row as i32 + 1;
                        if button(
                            ui,
                            rack,
                            rack.rect(1196.0, y + 112.0, 59.0, 23.0),
                            (row, "pcf-route"),
                            "PCF",
                            params.effects.pcf_route.value() == route,
                        )
                        .clicked()
                        {
                            set(
                                setter,
                                &params.effects.pcf_route,
                                if params.effects.pcf_route.value() == route {
                                    0
                                } else {
                                    route
                                },
                            );
                        }
                        if params.midi_mode.value() {
                            let whole_row = rack.rect(14.0, y, 1252.0, height);
                            if target {
                                ui.painter().rect_stroke(
                                    whole_row,
                                    6.0 * rack.scale,
                                    Stroke::new(2.5 * rack.scale, ACID),
                                    egui::StrokeKind::Inside,
                                );
                                ui.painter().rect_filled(
                                    rack.rect(14.0, y + 8.0, 4.0, height - 16.0),
                                    rack.scale,
                                    ACID,
                                );
                            } else {
                                // Paint-only veil: the MIDI selection button remains clickable.
                                ui.painter().rect_filled(
                                    whole_row,
                                    6.0 * rack.scale,
                                    Color32::from_black_alpha(115),
                                );
                            }
                        }
                    }
                    effects(ui, rack, &params, setter);
                });
        },
    )
}

fn effects(ui: &mut Ui, rack: Rack, p: &Parameters, setter: &ParamSetter) {
    let fx = &p.effects;
    for (x, w) in [(14.0, 290.0), (314.0, 210.0), (534.0, 732.0)] {
        rack.card(ui, rack.rect(x, 960.0, w, 98.0));
    }
    for (id, x, label, parameter) in [
        ("delay-on", 28.0, "DELAY", &p.delay),
        ("dist-on", 328.0, "DISTORTION", &fx.distortion),
        ("pcf-on", 548.0, "PCF", &fx.pcf),
    ] {
        if button(
            ui,
            rack,
            rack.rect(x, 970.0, 110.0, 21.0),
            id,
            label,
            parameter.value(),
        )
        .clicked()
        {
            set(setter, parameter, !parameter.value());
        }
    }
    for (i, (x, label, parameter)) in [
        (32.0, "TIME", &p.delay_steps),
        (123.0, "FEEDBACK", &p.feedback),
        (220.0, "SWING", &p.shuffle),
        (340.0, "AMOUNT", &p.drive),
        (440.0, "SHAPE", &fx.shape),
        (560.0, "FREQUENCY", &fx.frequency),
        (670.0, "RESONANCE", &fx.resonance),
        (780.0, "AMOUNT", &fx.amount),
        (890.0, "PATTERN", &fx.pattern),
        (1000.0, "DECAY", &fx.decay),
    ]
    .iter()
    .enumerate()
    {
        knob(
            ui,
            rack,
            rack.rect(*x, 997.0, 36.0, 51.0),
            label,
            *parameter,
            setter,
            ("effect", i),
        );
    }
    if button(
        ui,
        rack,
        rack.rect(1110.0, 1008.0, 136.0, 28.0),
        "pcf-mode",
        if fx.lowpass.value() {
            "LOW-PASS"
        } else {
            "BAND-PASS"
        },
        fx.lowpass.value(),
    )
    .clicked()
    {
        set(setter, &fx.lowpass, !fx.lowpass.value());
    }
    let route = fx.pcf_route.value();
    let route_name = if route == 0 {
        "Route with a machine's PCF button"
    } else {
        MACHINES[route as usize - 1]
    };
    rack.text(ui, 685.0, 980.0, 11.0, route_name, DIM);
    rack.card(ui, rack.rect(14.0, 1068.0, 1252.0, 108.0));
    if button(
        ui,
        rack,
        rack.rect(28.0, 1080.0, 130.0, 25.0),
        "reverb-on",
        "REVERB",
        fx.reverb.value(),
    )
    .clicked()
    {
        set(setter, &fx.reverb, !fx.reverb.value());
    }
    rack.text(ui, 28.0, 1130.0, 11.0, "STUDIO SPACE / 1.8 s", DIM);
    for (i, (label, parameter)) in [
        ("RETURN", &fx.return_gain),
        ("PRE-DELAY", &fx.predelay),
        ("LOW CUT", &fx.low_cut),
        ("HIGH CUT", &fx.high_cut),
        ("WIDTH", &fx.width),
    ]
    .iter()
    .enumerate()
    {
        knob(
            ui,
            rack,
            rack.rect(240.0 + i as f32 * 130.0, 1090.0, 46.0, 66.0),
            label,
            *parameter,
            setter,
            ("reverb", i),
        );
    }
    for (i, name) in crate::params::SPACES.iter().enumerate() {
        let x = 888.0 + (i % 2) as f32 * 182.0;
        let y = 1084.0 + (i / 2) as f32 * 40.0;
        if button(
            ui,
            rack,
            rack.rect(x, y, 174.0, 34.0),
            ("space", i),
            name,
            fx.space.value() == i as i32,
        )
        .clicked()
        {
            set(setter, &fx.space, i as i32);
        }
    }
}
