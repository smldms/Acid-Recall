use crate::params::{Machine, Parameters};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, widgets};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

fn set(setter: &ParamSetter, parameter: &IntParam, value: i32) {
    setter.begin_set_parameter(parameter);
    setter.set_parameter(parameter, value);
    setter.end_set_parameter(parameter);
}

fn toggle(ui: &mut egui::Ui, setter: &ParamSetter, parameter: &BoolParam) {
    let mut value = parameter.value();
    if ui.checkbox(&mut value, parameter.name()).changed() {
        setter.begin_set_parameter(parameter);
        setter.set_parameter(parameter, value);
        setter.end_set_parameter(parameter);
    }
}

fn bit(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    parameter: &IntParam,
    mask: i32,
    label: &str,
    inverted: bool,
) {
    let value = parameter.value();
    if ui
        .selectable_label(((value & mask) != 0) ^ inverted, label)
        .clicked()
    {
        set(setter, parameter, value ^ mask);
    }
}

fn demo(machine: &Machine, index: usize, setter: &ParamSetter, clear: bool) {
    let offset = machine.pattern.value() as usize * 16;
    for step in 0..16 {
        let value = if clear {
            if index < 2 { 256 } else { 0 }
        } else if index < 2 {
            let note = [0, 0, 7, 0, 3, 0, 10, 7, 0, 12, 7, 0, 3, 7, 10, 12][step];
            note | if step % 4 == 0 { 32 } else { 0 }
                | if step % 4 == 3 { 16 } else { 0 }
                | if index == 1 && step % 2 == 1 { 256 } else { 0 }
        } else if index == 2 {
            (if step % 4 == 0 { 2 } else { 0 })
                | (if step % 8 == 4 { 4 } else { 0 })
                | (if step % 2 == 0 { 1 << 11 } else { 0 })
        } else {
            (if step % 4 == 2 { 1 << 9 } else { 0 }) | (if step % 8 == 4 { 1 << 7 } else { 0 })
        };
        set(setter, &machine.steps[offset + step].value, value);
    }
}

pub fn create(params: Arc<Parameters>, step: Arc<AtomicU32>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor.clone(),
        0usize,
        |ctx, _| {
            let mut visuals = egui::Visuals::dark();
            visuals.selection.bg_fill = egui::Color32::from_rgb(195, 245, 45);
            visuals.selection.stroke.color = egui::Color32::BLACK;
            ctx.set_visuals(visuals);
        },
        move |ctx, setter, selected| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(
                        egui::RichText::new("ACID RECALL")
                            .strong()
                            .size(29.0)
                            .color(egui::Color32::from_rgb(195, 245, 45)),
                    );
                    ui.label("1.0 / VST3 ALPHA");
                    ui.separator();
                    toggle(ui, setter, &params.sync);
                    ui.add_enabled_ui(!params.sync.value(), |ui| {
                        toggle(ui, setter, &params.play);
                        ui.add(widgets::ParamSlider::for_param(&params.tempo, setter));
                    });
                });
                ui.label(
                    "32 patterns per machine | MIDI channels 1-4: \
                    notes 36-67 select patterns",
                );
                ui.separator();
                ui.horizontal(|ui| {
                    let names = ["TB-303 A", "TB-303 B", "TR-808", "TR-909"];
                    for (i, name) in names.iter().enumerate() {
                        let label = egui::RichText::new(*name).size(20.0);
                        if ui.selectable_label(*selected == i, label).clicked() {
                            *selected = i;
                        }
                    }
                });
                let machine = params.machines()[*selected];
                ui.horizontal(|ui| {
                    toggle(ui, setter, &machine.enabled);
                    ui.label(format!("PATTERN {:02}", machine.pattern.value() + 1));
                    ui.add(widgets::ParamSlider::for_param(&machine.pattern, setter));
                    let pattern = machine.pattern.value() as usize;
                    let length = &machine.lengths[pattern].value;
                    ui.add(widgets::ParamSlider::for_param(length, setter));
                    if ui.button("Demo pattern").clicked() {
                        demo(machine, *selected, setter, false);
                    }
                    if ui.button("Clear pattern").clicked() {
                        demo(machine, *selected, setter, true);
                    }
                });
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for parameter in [&machine.level, &machine.pan, &machine.send] {
                            ui.vertical(|ui| {
                                ui.label(parameter.name());
                                ui.add(widgets::ParamSlider::for_param(parameter, setter));
                            });
                        }
                        toggle(ui, setter, &machine.distortion);
                    });
                    egui::Grid::new("sound")
                        .num_columns(6)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            for (index, control) in machine.controls.iter().enumerate() {
                                ui.vertical(|ui| {
                                    ui.set_width(145.0);
                                    ui.label(control.value.name());
                                    ui.add(widgets::ParamSlider::for_param(&control.value, setter));
                                });
                                if index % 6 == 5 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.separator();
                    let offset = machine.pattern.value() as usize * 16;
                    egui::Grid::new("sequence")
                        .spacing([8.0, 3.0])
                        .show(ui, |ui| {
                            ui.label("STEP");
                            for index in 0..16 {
                                let color = if step.load(Ordering::Relaxed) as usize == index {
                                    egui::Color32::from_rgb(195, 245, 45)
                                } else {
                                    egui::Color32::GRAY
                                };
                                ui.label(
                                    egui::RichText::new(format!("{:02}", index + 1)).color(color),
                                );
                            }
                            ui.end_row();
                            if *selected < 2 {
                                ui.label("Note");
                                for index in 0..16 {
                                    let parameter = &machine.steps[offset + index].value;
                                    let value = parameter.value();
                                    let mut note = (value & 15).min(12);
                                    if ui
                                        .add(egui::DragValue::new(&mut note).range(0..=12))
                                        .changed()
                                    {
                                        set(setter, parameter, (value & !15) | note);
                                    }
                                }
                                ui.end_row();
                                for (label, mask, inverted) in [
                                    ("Gate", 256, true),
                                    ("Slide", 16, false),
                                    ("Accent", 32, false),
                                    ("Octave +", 64, false),
                                    ("Octave -", 128, false),
                                ] {
                                    ui.label(label);
                                    for index in 0..16 {
                                        let parameter = &machine.steps[offset + index].value;
                                        bit(ui, setter, parameter, mask, "\u{25cf}", inverted);
                                    }
                                    ui.end_row();
                                }
                            } else {
                                let labels = if *selected == 2 {
                                    [
                                        "Accent",
                                        "Kick",
                                        "Snare",
                                        "Low tom",
                                        "Mid tom",
                                        "High tom",
                                        "Rim",
                                        "Clap",
                                        "Cowbell",
                                        "Cymbal",
                                        "Open hat",
                                        "Closed hat",
                                    ]
                                } else {
                                    [
                                        "Accent",
                                        "Kick",
                                        "Snare",
                                        "Low tom",
                                        "Mid tom",
                                        "High tom",
                                        "Rim",
                                        "Clap",
                                        "Closed hat",
                                        "Open hat",
                                        "Crash",
                                        "Ride",
                                    ]
                                };
                                for (voice, name) in labels.iter().enumerate() {
                                    ui.label(*name);
                                    for index in 0..16 {
                                        let parameter = &machine.steps[offset + index].value;
                                        bit(ui, setter, parameter, 1 << voice, "\u{25cf}", false);
                                    }
                                    ui.end_row();
                                }
                            }
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        toggle(ui, setter, &params.delay);
                        let effects = [
                            &params.delay_steps,
                            &params.feedback,
                            &params.drive,
                            &params.shuffle,
                        ];
                        for parameter in effects {
                            ui.vertical(|ui| {
                                ui.label(parameter.name());
                                ui.add(widgets::ParamSlider::for_param(parameter, setter));
                            });
                        }
                    });
                    ui.label("Output");
                    ui.add(widgets::ParamSlider::for_param(&params.gain, setter));
                    ui.small(
                        "Patterns start empty. Choose Demo pattern or enter notes, \
                        then start your DAW.",
                    );
                });
            });
        },
    )
}
