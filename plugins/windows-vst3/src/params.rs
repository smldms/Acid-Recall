use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::Arc;

#[path = "params_effects.rs"]
mod effects;
pub use effects::Effects;

pub const SPACES: [&str; 4] = [
    "Tight room",
    "Concrete chamber",
    "Warehouse",
    "Diffuse plate",
];

pub const TB_LABELS: &[&str] = &[
    "Tune",
    "Cutoff",
    "Resonance",
    "Envelope",
    "Decay",
    "Accent",
    "Square wave",
];
pub const TR808_LABELS: &[&str] = &[
    "Accent",
    "Kick level",
    "Kick tone",
    "Kick decay",
    "Snare level",
    "Snare tone",
    "Snare snappy",
    "Low tom level",
    "Low tom tune",
    "Low conga",
    "Mid tom level",
    "Mid tom tune",
    "Mid conga",
    "High tom level",
    "High tom tune",
    "High conga",
    "Rim level",
    "Claves",
    "Clap level",
    "Maracas",
    "Cowbell level",
    "Cymbal level",
    "Cymbal tone",
    "Cymbal decay",
    "Open hat level",
    "Open hat decay",
    "Closed hat level",
];
// The 909's public controllers 20/21/22 map to RS/CP/HH, unlike its payload bytes.
pub const TR909_LABELS: &[&str] = &[
    "Accent",
    "Kick level",
    "Kick tune",
    "Kick attack",
    "Kick decay",
    "Snare level",
    "Snare tune",
    "Snare tone",
    "Snare snappy",
    "Low tom level",
    "Low tom tune",
    "Low tom decay",
    "Mid tom level",
    "Mid tom tune",
    "Mid tom decay",
    "High tom level",
    "High tom tune",
    "High tom decay",
    "Rim level",
    "Clap level",
    "Hat level",
    "Closed hat decay",
    "Open hat decay",
    "Crash level",
    "Crash tune",
    "Ride level",
    "Ride tune",
    "Flam",
    "Closed hat level",
];

#[derive(Params)]
pub struct Control {
    #[id = "value"]
    pub value: IntParam,
}

#[derive(Params)]
pub struct Step {
    #[id = "step"]
    pub value: IntParam,
}

#[derive(Params)]
pub struct Detail {
    #[id = "detail"]
    pub value: IntParam,
}

#[derive(Params)]
pub struct Length {
    #[id = "length"]
    pub value: IntParam,
}

#[derive(Params)]
pub struct Machine {
    #[id = "on"]
    pub enabled: BoolParam,
    #[id = "pat"]
    pub pattern: IntParam,
    #[id = "level"]
    pub level: IntParam,
    #[id = "pan"]
    pub pan: IntParam,
    #[id = "send"]
    pub send: IntParam,
    #[id = "rev_send"]
    pub reverb_send: IntParam,
    #[id = "dist"]
    pub distortion: BoolParam,
    #[nested(array, group = "Sound")]
    pub controls: Vec<Control>,
    #[nested(array, group = "Pattern length")]
    pub lengths: Vec<Length>,
    #[nested(array, group = "Steps")]
    pub steps: Vec<Step>,
    #[nested(array, group = "909 accents and flams")]
    pub details: Vec<Detail>,
}

pub fn integer(name: &str, value: i32, max: i32) -> IntParam {
    IntParam::new(name, value, IntRange::Linear { min: 0, max })
}

impl Machine {
    fn new(index: usize) -> Self {
        let prefix = ["TB A", "TB B", "808", "909"][index];
        let labels = match index {
            0 | 1 => TB_LABELS,
            2 => TR808_LABELS,
            _ => TR909_LABELS,
        };
        let controls = labels
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let (value, max) = match index {
                    0 | 1 => (
                        orb_engine::tb303::DEFAULT_PARAMS[i + 2] as i32,
                        if i == 6 { 1 } else { 127 },
                    ),
                    2 => (
                        orb_engine::tr808::DEFAULT_PARAMS[i + 2] as i32,
                        if [9, 12, 15, 17, 19].contains(&i) {
                            1
                        } else {
                            127
                        },
                    ),
                    _ => {
                        let at = match i + 2 {
                            30 => 20,
                            20 => 21,
                            21 => 22,
                            22 => 20,
                            v => v,
                        };
                        (orb_engine::tr909::DEFAULT_PARAMS[at] as i32, 127)
                    }
                };
                Control {
                    value: integer(&format!("{prefix} {name}"), value, max),
                }
            })
            .collect();
        Self {
            enabled: BoolParam::new(format!("{prefix} Enabled"), true),
            pattern: integer("Pattern", 0, 31),
            level: integer(&format!("{prefix} Level"), 90, 127),
            pan: integer(&format!("{prefix} Pan"), 64, 127),
            send: integer(&format!("{prefix} Delay send"), 0, 127),
            reverb_send: integer(&format!("{prefix} Reverb send"), 0, 127),
            distortion: BoolParam::new(format!("{prefix} Distortion insert"), false),
            controls,
            details: (0..if index == 3 { 512 } else { 0 })
                .map(|_| Detail {
                    value: integer("Accent and flam", 0, 0x00ff_ffff).hide(),
                })
                .collect(),
            lengths: (0..32)
                .map(|_| Length {
                    value: IntParam::new("Length", 16, IntRange::Linear { min: 1, max: 16 }).hide(),
                })
                .collect(),
            steps: (0..512)
                .map(|_| Step {
                    // TB: low nibble note, then slide/accent/up/down/rest. Drums: 12 hit bits.
                    value: integer(
                        "Step data",
                        if index < 2 { 256 } else { 0 },
                        if index < 2 { 511 } else { 4095 },
                    )
                    .hide(),
                })
                .collect(),
        }
    }
}

#[derive(Params)]
pub struct Parameters {
    #[nested(id_prefix = "fx", group = "Effects")]
    pub effects: Effects,
    #[id = "midi_mode"]
    pub midi_mode: BoolParam,
    #[id = "midi_target"]
    pub midi_target: IntParam,
    #[persist = "editor"]
    pub editor: Arc<EguiState>,
    #[id = "gain"]
    pub gain: FloatParam,
    #[id = "sync"]
    pub sync: BoolParam,
    #[id = "play"]
    pub play: BoolParam,
    #[id = "tempo"]
    pub tempo: FloatParam,
    #[id = "shuffle"]
    pub shuffle: IntParam,
    #[id = "delay"]
    pub delay: BoolParam,
    #[id = "dsteps"]
    pub delay_steps: IntParam,
    #[id = "feedbk"]
    pub feedback: IntParam,
    #[id = "drive"]
    pub drive: IntParam,
    #[nested(id_prefix = "a", group = "TB-303 A")]
    pub a: Machine,
    #[nested(id_prefix = "b", group = "TB-303 B")]
    pub b: Machine,
    #[nested(id_prefix = "r8", group = "TR-808")]
    pub r8: Machine,
    #[nested(id_prefix = "r9", group = "TR-909")]
    pub r9: Machine,
}

impl Default for Parameters {
    fn default() -> Self {
        Self {
            effects: Effects::default(),
            midi_mode: BoolParam::new("Host MIDI", true),
            midi_target: integer("MIDI machine", 0, 3).with_value_to_string(Arc::new(|value| {
                ["TB-303 A", "TB-303 B", "TR-808", "TR-909"][value as usize].to_owned()
            })),
            editor: EguiState::from_size(1260, 900),
            gain: FloatParam::new("Output", 0.7, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(10.0)),
            sync: BoolParam::new("Follow host", true),
            play: BoolParam::new("Internal play", false),
            tempo: FloatParam::new(
                "Internal tempo",
                130.0,
                FloatRange::Linear {
                    min: 30.0,
                    max: 300.0,
                },
            )
            .with_unit(" BPM"),
            shuffle: integer("Shuffle", 0, 127),
            delay: BoolParam::new("Delay", true),
            delay_steps: IntParam::new("Delay sixteenths", 3, IntRange::Linear { min: 1, max: 32 }),
            feedback: integer("Feedback", 40, 120),
            drive: integer("Drive", 65, 127),
            a: Machine::new(0),
            b: Machine::new(1),
            r8: Machine::new(2),
            r9: Machine::new(3),
        }
    }
}

impl Parameters {
    pub fn machines(&self) -> [&Machine; 4] {
        [&self.a, &self.b, &self.r8, &self.r9]
    }
}
