//! One instrument per host MIDI track, using the same stable host parameters as the rack.
use super::*;

pub(super) fn show(
    ui: &mut Ui,
    p: &Parameters,
    setter: &ParamSetter,
    state: &mut State,
    panic: &AtomicBool,
) {
    let avail = ui.max_rect();
    let scale = (avail.width() / 1280.0).min(avail.height() / 900.0);
    let rack = Rack {
        origin: avail.center() - Vec2::new(1280.0, 900.0) * scale * 0.5,
        scale,
    };
    rack.text(ui, 28.0, 29.0, 26.0, "ACID RECALL", ACID);
    rack.text(
        ui,
        29.0,
        53.0,
        11.0,
        "HOST MIDI / DEDICATED INSTRUMENT",
        DIM,
    );
    for (row, name) in MACHINES.iter().enumerate() {
        if button(
            ui,
            rack,
            rack.rect(300.0 + row as f32 * 145.0, 20.0, 135.0, 36.0),
            ("focus-target", row),
            name,
            p.midi_target.value() == row as i32,
        )
        .clicked()
        {
            set(setter, &p.midi_target, row as i32);
        }
    }
    if button(
        ui,
        rack,
        rack.rect(900.0, 20.0, 138.0, 36.0),
        "focus-rack",
        "INTERNAL RACK",
        false,
    )
    .clicked()
    {
        set(setter, &p.midi_mode, false);
    }
    if button(
        ui,
        rack,
        rack.rect(1050.0, 20.0, 90.0, 36.0),
        "focus-panic",
        "PANIC",
        false,
    )
    .clicked()
    {
        panic.store(true, Ordering::Relaxed);
    }
    knob(
        ui,
        rack,
        rack.rect(1190.0, 8.0, 48.0, 66.0),
        "MASTER",
        &p.gain,
        setter,
        "gain",
    );
    let row = p.midi_target.value() as usize;
    let m = p.machines()[row];
    rack.text(ui, 28.0, 110.0, 36.0, MACHINES[row], ACID);
    rack.text(
        ui,
        310.0,
        110.0,
        13.0,
        "Play from your MIDI track / all channels",
        DIM,
    );
    if button(
        ui,
        rack,
        rack.rect(840.0, 90.0, 186.0, 32.0),
        "random-midi",
        "RANDOM MIDI",
        state.generator.open,
    )
    .clicked()
    {
        state.generator.open = !state.generator.open;
    }
    if button(
        ui,
        rack,
        rack.rect(1040.0, 90.0, 214.0, 32.0),
        "mapping-help",
        "MIDI / AUTOMATION HELP",
        state.mapping_help,
    )
    .clicked()
    {
        state.mapping_help = !state.mapping_help;
    }
    rack.card(ui, rack.rect(14.0, 146.0, 1252.0, 370.0));
    if row < 2 {
        synth(ui, rack, row, m, setter);
    } else {
        percussion(ui, rack, row, m, setter);
    }
    mixer(ui, rack, row, m, p, setter);
    if state.generator.open {
        state.generator.show(ui.ctx(), row);
    }
    // Keep effect controls and their parameter identities shared with the full rack.
    effects(
        ui,
        Rack {
            origin: rack.origin - Vec2::new(0.0, 306.0) * scale,
            scale,
        },
        p,
        setter,
    );
    if state.mapping_help {
        egui::Window::new("MIDI / automation")
            .open(&mut state.mapping_help)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label("1. Choose the machine for this instance at the top.");
                ui.label("2. Enable your host's plug-in parameter configuration.");
                ui.label("3. Move a knob here to expose that parameter in the host.");
                ui.label("4. Assign the exposed parameter to your controller or a macro.");
                ui.separator();
                ui.label("Ableton Live: Configure, move a knob, then MIDI Map (Ctrl+M).");
                ui.label("Enable Remote for your controller's MIDI input in Live.");
                ui.label("Save your Live Set to retain the machine and MIDI assignments.");
                ui.label("Save an Instrument Rack for a reusable instrument / macro preset.");
                ui.separator();
                ui.label(
                    "Mappings stay attached to the named machine when you change instruments.",
                );
                ui.label(
                    "MIDI notes play this instrument. Your host manages controller assignments.",
                );
            });
    }
}

fn synth(ui: &mut Ui, rack: Rack, row: usize, m: &Machine, setter: &ParamSetter) {
    rack.text(ui, 38.0, 180.0, 15.0, "BASS SYNTHESIZER", INK);
    if button(
        ui,
        rack,
        rack.rect(870.0, 164.0, 110.0, 30.0),
        (row, "tb-init"),
        "TB INIT",
        false,
    )
    .clicked()
    {
        for control in &m.controls {
            set(setter, &control.value, control.value.default_plain_value());
        }
    }
    let wave = &m.controls[6].value;
    for (value, label) in ["SAW", "SQUARE"].iter().enumerate() {
        if button(
            ui,
            rack,
            rack.rect(1010.0 + value as f32 * 110.0, 164.0, 100.0, 30.0),
            (row, "focus-wave", value),
            label,
            wave.value() == value as i32,
        )
        .clicked()
        {
            set(setter, wave, value as i32);
        }
    }
    for (i, label) in ["TUNE", "CUTOFF", "RESONANCE", "ENV MOD", "DECAY", "ACCENT"]
        .iter()
        .enumerate()
    {
        let x = 70.0 + i as f32 * 202.0;
        knob(
            ui,
            rack,
            rack.rect(x, 236.0, 112.0, 148.0),
            label,
            &m.controls[i].value,
            setter,
            (row, "tb", i),
        );
        rack.text(
            ui,
            x + 40.0,
            412.0,
            20.0,
            &m.controls[i].value.value().to_string(),
            INK,
        );
    }
    rack.text(
        ui,
        38.0,
        477.0,
        13.0,
        "Chromatic MIDI notes / overlapping notes = slide / velocity 102-127 = accent",
        DIM,
    );
}

fn percussion(ui: &mut Ui, rack: Rack, row: usize, m: &Machine, setter: &ParamSetter) {
    let (voices, names, notes) = if row == 2 {
        (&V808, &N808, &MIDI808)
    } else {
        (&V909, &N909, &MIDI909)
    };
    for (i, controls) in voices.iter().enumerate() {
        let x = 26.0 + i as f32 * 103.0;
        rack.card(ui, rack.rect(x, 160.0, 95.0, 342.0));
        rack.text(ui, x + 15.0, 181.0, 17.0, names[i], ACID);
        for (k, &(index, label)) in controls.iter().enumerate() {
            knob(
                ui,
                rack,
                rack.rect(x + 24.0, 201.0 + k as f32 * 68.0, 48.0, 65.0),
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
                ["CONGA", "TOM"]
            } else if i == 6 {
                ["CLAVE", "RIM"]
            } else {
                ["MARACA", "CLAP"]
            };
            if button(
                ui,
                rack,
                rack.rect(x + 7.0, 429.0, 81.0, 28.0),
                (row, "switch", i),
                labels[usize::from(on)],
                on,
            )
            .clicked()
            {
                set(setter, parameter, i32::from(!on));
            }
        }
        let note = if i == 0 {
            "VELOCITY".to_owned()
        } else {
            format!("MIDI {}", notes[i])
        };
        rack.text(ui, x + 12.0, 482.0, 11.0, &note, DIM);
    }
}

fn mixer(ui: &mut Ui, rack: Rack, row: usize, m: &Machine, p: &Parameters, setter: &ParamSetter) {
    rack.card(ui, rack.rect(14.0, 528.0, 1252.0, 112.0));
    rack.text(ui, 32.0, 552.0, 14.0, "MIX / SENDS", INK);
    for (i, (label, parameter)) in [
        ("LEVEL", &m.level),
        ("PAN", &m.pan),
        ("DELAY SEND", &m.send),
        ("REVERB SEND", &m.reverb_send),
    ]
    .iter()
    .enumerate()
    {
        knob(
            ui,
            rack,
            rack.rect(220.0 + i as f32 * 155.0, 543.0, 62.0, 82.0),
            label,
            *parameter,
            setter,
            (row, "mix", i),
        );
    }
    for (i, (label, parameter)) in [("ON", &m.enabled), ("DIST INSERT", &m.distortion)]
        .iter()
        .enumerate()
    {
        if button(
            ui,
            rack,
            rack.rect(870.0 + i as f32 * 125.0, 564.0, 115.0, 34.0),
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
        rack.rect(1120.0, 564.0, 125.0, 34.0),
        (row, "pcf-route"),
        "PCF INSERT",
        p.effects.pcf_route.value() == route,
    )
    .clicked()
    {
        set(
            setter,
            &p.effects.pcf_route,
            if p.effects.pcf_route.value() == route {
                0
            } else {
                route
            },
        );
    }
}
