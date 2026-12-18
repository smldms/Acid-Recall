//! Factory patches for AcidSynth. Output trims are stored in dB alongside the sound.
use super::acid_synth::{ModRoute, Patch};
#[path = "acid_voice.rs"]
mod voice;

/// First index in the experimental bank; older project and MIDI preset numbers stay stable.
pub const EXPERIMENTAL_START: usize = 24;

/// Output offsets in stable MIDI program order. Measured in stereo at 137 BPM on
/// held chords, a chord change, single notes, a bass run, stabs and open macros.
/// Aim near -22 LUFS for beds and keep percussion transients and mono bass distinct.
/// These static gains leave envelope shape, drive response and song faders alone.
const TRIMS_DB: [f32; VOICE_START + voice::BANK.len()] = [
    // Original sounds, 0..24
    -2.5, -4.5,  2.5, -4.0, -3.0, -4.5, -5.0, -5.0,
    -5.0,  4.0,  2.0, -2.5, -4.0, -4.5, -5.5, -3.5,
    -8.0, -6.0, -7.5, -5.0, -2.0,  1.0,  2.0, -5.5,
    // Experimental, 24..36
    -2.5, -0.5, -4.5, -2.5, -1.5, 4.0, -1.0, 3.0, 4.0, -1.0, 3.5, 1.5,
    // Industrial, 36..60
     1.0,  0.5,  0.0,  1.5, -2.5, 2.0,  1.5, -1.0,
    -0.5, -0.5,  4.0,  3.5,  0.5, 3.0,  4.0,  3.0,
     4.0,  4.0, -9.0, -2.0, -1.0, 4.0,  2.0,  1.5,
    // Raw, Atmos, Alloy and Voice
    -2.5, -2.5, -3.5,  1.0,  1.5, -1.0, -1.0, -1.0,
    -1.0, -4.5, -0.5, -2.0, -2.5, -1.0,
    -2.5, -6.5, -4.0, -1.0, -3.5, -5.5, -3.0, -3.0,
    -2.0, -3.5, -3.0,  0.5,
];

type FactoryBank = [(&'static str, Patch); TRIMS_DB.len()];

const fn calibrated(mut bank: FactoryBank) -> FactoryBank {
    let mut i = 0;
    while i < bank.len() {
        bank[i].1.trim_db = TRIMS_DB[i];
        i += 1;
    }
    bank
}

/// Stable display order for the patch browser.
pub const PRESETS: &[(&str, Patch)] = &calibrated([
    (
        "Pad / Low Orbit",
        Patch {
            wave_a: 0.18,
            wave_b: 0.49,
            detune: 0.30,
            mix: 0.44,
            attack: 0.54,
            release: 0.67,
            cutoff: 0.42,
            resonance: 0.19,
            lfo_rate: 0.19,
            lfo_depth: 0.22,
            ..Patch::INIT
        },
    ),
    (
        "Pad / Tidal Glass",
        Patch {
            wave_a: 0.70,
            wave_b: 0.13,
            detune: 0.41,
            mix: 0.64,
            attack: 0.61,
            release: 0.78,
            cutoff: 0.62,
            resonance: 0.26,
            lfo_rate: 0.14,
            lfo_depth: 0.37,
            ..Patch::INIT
        },
    ),
    (
        "Pad / Carbon Veil",
        Patch {
            wave_a: 0.86,
            wave_b: 0.61,
            detune: 0.15,
            mix: 0.28,
            attack: 0.72,
            release: 0.59,
            cutoff: 0.28,
            resonance: 0.32,
            lfo_rate: 0.22,
            lfo_depth: 0.19,
            ..Patch::INIT
        },
    ),
    (
        "Pad / First Light",
        Patch {
            wave_a: 0.36,
            wave_b: 0.80,
            detune: 0.48,
            mix: 0.35,
            attack: 0.44,
            release: 0.71,
            cutoff: 0.67,
            resonance: 0.17,
            lfo_rate: 0.28,
            lfo_depth: 0.24,
            ..Patch::INIT
        },
    ),
    (
        "Pad / Meltwater",
        Patch {
            wave_a: 0.10,
            wave_b: 0.57,
            detune: 0.56,
            mix: 0.57,
            attack: 0.66,
            release: 0.88,
            cutoff: 0.53,
            resonance: 0.35,
            lfo_rate: 0.08,
            lfo_depth: 0.51,
            ..Patch::INIT
        },
    ),
    (
        "Dub / Tape Return",
        Patch {
            wave_a: 0.59,
            wave_b: 0.91,
            detune: 0.20,
            mix: 0.32,
            attack: 0.06,
            release: 0.45,
            cutoff: 0.32,
            resonance: 0.46,
            lfo_rate: 0.19,
            lfo_depth: 0.13,
            ..Patch::INIT
        },
    ),
    (
        "Dub / Transit Chord",
        Patch {
            wave_a: 0.77,
            wave_b: 0.40,
            detune: 0.28,
            mix: 0.51,
            attack: 0.03,
            release: 0.27,
            cutoff: 0.47,
            resonance: 0.34,
            lfo_rate: 0.30,
            lfo_depth: 0.18,
            ..Patch::INIT
        },
    ),
    (
        "Dub / Cold Room",
        Patch {
            wave_a: 0.29,
            wave_b: 0.88,
            detune: 0.37,
            mix: 0.60,
            attack: 0.12,
            release: 0.60,
            cutoff: 0.40,
            resonance: 0.56,
            lfo_rate: 0.11,
            lfo_depth: 0.29,
            ..Patch::INIT
        },
    ),
    (
        "Dub / Shutter",
        Patch {
            wave_a: 0.93,
            wave_b: 0.58,
            detune: 0.10,
            mix: 0.40,
            attack: 0.01,
            release: 0.18,
            cutoff: 0.60,
            resonance: 0.49,
            lfo_rate: 0.65,
            lfo_depth: 0.42,
            ..Patch::INIT
        },
    ),
    (
        "Drone / Iron Sleep",
        Patch {
            wave_a: 0.82,
            wave_b: 0.97,
            detune: 0.62,
            mix: 0.46,
            attack: 0.82,
            release: 0.74,
            cutoff: 0.30,
            resonance: 0.39,
            lfo_rate: 0.09,
            lfo_depth: 0.46,
            ..Patch::INIT
        },
    ),
    (
        "Drone / Undertow",
        Patch {
            wave_a: 0.07,
            wave_b: 0.37,
            detune: 0.23,
            mix: 0.39,
            attack: 0.90,
            release: 0.85,
            cutoff: 0.25,
            resonance: 0.24,
            lfo_rate: 0.06,
            lfo_depth: 0.50,
            ..Patch::INIT
        },
    ),
    (
        "Drone / Wire Choir",
        Patch {
            wave_a: 0.96,
            wave_b: 0.44,
            detune: 0.72,
            mix: 0.56,
            attack: 0.52,
            release: 0.69,
            cutoff: 0.59,
            resonance: 0.43,
            lfo_rate: 0.17,
            lfo_depth: 0.34,
            ..Patch::INIT
        },
    ),
    (
        "Drone / Relay Tower",
        Patch {
            wave_a: 0.44,
            wave_b: 0.72,
            detune: 0.17,
            mix: 0.67,
            attack: 0.37,
            release: 0.58,
            cutoff: 0.46,
            resonance: 0.57,
            lfo_rate: 0.47,
            lfo_depth: 0.67,
            ..Patch::INIT
        },
    ),
    (
        "Stab / Flash Memory",
        Patch {
            wave_a: 0.80,
            wave_b: 0.51,
            detune: 0.36,
            mix: 0.35,
            attack: 0.00,
            release: 0.14,
            cutoff: 0.71,
            resonance: 0.36,
            lfo_rate: 0.29,
            lfo_depth: 0.15,
            ..Patch::INIT
        },
    ),
    (
        "Stab / Rivet",
        Patch {
            wave_a: 0.96,
            wave_b: 0.24,
            detune: 0.09,
            mix: 0.24,
            attack: 0.01,
            release: 0.07,
            cutoff: 0.53,
            resonance: 0.54,
            lfo_rate: 0.56,
            lfo_depth: 0.21,
            ..Patch::INIT
        },
    ),
    (
        "Stab / Afterimage",
        Patch {
            wave_a: 0.54,
            wave_b: 0.83,
            detune: 0.45,
            mix: 0.61,
            attack: 0.04,
            release: 0.32,
            cutoff: 0.65,
            resonance: 0.25,
            lfo_rate: 0.33,
            lfo_depth: 0.27,
            ..Patch::INIT
        },
    ),
    (
        "Keys / Frost Line",
        Patch {
            wave_a: 0.03,
            wave_b: 0.42,
            detune: 0.21,
            mix: 0.27,
            attack: 0.03,
            release: 0.36,
            cutoff: 0.76,
            resonance: 0.15,
            lfo_rate: 0.20,
            lfo_depth: 0.10,
            ..Patch::INIT
        },
    ),
    (
        "Keys / Blue Relay",
        Patch {
            wave_a: 0.31,
            wave_b: 0.71,
            detune: 0.34,
            mix: 0.33,
            attack: 0.10,
            release: 0.48,
            cutoff: 0.55,
            resonance: 0.30,
            lfo_rate: 0.39,
            lfo_depth: 0.24,
            ..Patch::INIT
        },
    ),
    (
        "Bass / Pressure Drop",
        Patch {
            wave_a: 0.17,
            wave_b: 0.68,
            detune: 0.05,
            mix: 0.24,
            attack: 0.01,
            release: 0.09,
            cutoff: 0.34,
            resonance: 0.29,
            lfo_rate: 0.13,
            lfo_depth: 0.07,
            ..Patch::INIT
        },
    ),
    (
        "Bass / Moving Floor",
        Patch {
            wave_a: 0.67,
            wave_b: 0.92,
            detune: 0.13,
            mix: 0.41,
            attack: 0.02,
            release: 0.16,
            cutoff: 0.43,
            resonance: 0.50,
            lfo_rate: 0.46,
            lfo_depth: 0.34,
            ..Patch::INIT
        },
    ),
    ("Pad / Ion Cathedral", Patch {
        wave_a: 0.63, wave_b: 0.91, osc_mode: 2, transpose_b: 7, mix: 0.32,
        attack: 0.51, decay: 0.75, sustain: 0.76, release: 0.72,
        cutoff: 0.56, filter_env: 0.38, chorus: 0.77,
        routes: [
            ModRoute { source: 1, dest: 1, amount: 0.16 },
            ModRoute { source: 2, dest: 3, amount: -0.14 },
            ModRoute::OFF, ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Stab / Copper Contacts", Patch {
        wave_a: 0.69, wave_b: 0.41, osc_mode: 1, transpose_b: 12, mix: 0.57,
        attack: 0.01, decay: 0.32, sustain: 0.25, release: 0.24,
        cutoff: 0.32, filter_env: 0.82, resonance: 0.58, drive: 0.27, ..Patch::INIT
    }),
    ("Drone / Polar Current", Patch {
        wave_a: 0.64, wave_b: 0.89, detune: 0.47, mix: 0.54, transpose_b: -12,
        attack: 0.56, release: 0.77, cutoff: 0.49, filter_mode: 3,
        lfo_target: 1, lfo_shape: 1, lfo_rate: 0.11, lfo_depth: 0.88, chorus: 0.42,
        ..Patch::INIT
    }),
    ("Bass / Relay Shunt", Patch {
        wave_a: 0.64, wave_b: 0.99, sub: 0.43, mix: 0.2, drive: 0.5,
        attack: 0.01, decay: 0.26, sustain: 0.42, release: 0.19,
        cutoff: 0.23, filter_env: 0.86, resonance: 0.34, ..Patch::INIT
    }),
    ("Experimental / Porcelain Rotor", Patch {
        osc_mode: 3,
        fm_algorithm: 0,
        fm_ratios: [2.0, 3.02, 7.0],
        fm_index: 0.2,
        fm_feedback: 0.06,
        mix: 0.58,
        attack: 0.01,
        decay: 0.3,
        sustain: 0.13,
        release: 0.39,
        cutoff: 0.63,
        filter_env: 0.22,
        lfo_rate: 0.2,
        routes: [
            ModRoute { source: 2, dest: 0, amount: 0.27 },
            ModRoute { source: 3, dest: 0, amount: 0.16 },
            ModRoute { source: 1, dest: 1, amount: 0.04 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Glass Repeater", Patch {
        osc_mode: 3,
        fm_algorithm: 1,
        fm_ratios: [1.5, 2.0, 4.01],
        fm_index: 0.24,
        fm_feedback: 0.09,
        mix: 0.62,
        attack: 0.04,
        decay: 0.26,
        sustain: 0.38,
        release: 0.35,
        cutoff: 0.49,
        chorus: 0.35,
        lfo_rate: 0.44,
        routes: [
            ModRoute { source: 1, dest: 0, amount: 0.13 },
            ModRoute { source: 2, dest: 2, amount: 0.16 },
            ModRoute { source: 4, dest: 1, amount: 0.12 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Bent Antenna", Patch {
        osc_mode: 3,
        fm_algorithm: 2,
        fm_ratios: [1.37, 2.71, 4.19],
        fm_index: 0.22,
        fm_feedback: 0.11,
        mix: 0.53,
        attack: 0.48,
        decay: 0.65,
        sustain: 0.72,
        release: 0.61,
        cutoff: 0.53,
        filter_mode: 3,
        lfo_rate: 0.18,
        chorus: 0.28,
        routes: [
            ModRoute { source: 1, dest: 0, amount: 0.11 },
            ModRoute { source: 4, dest: 4, amount: 0.07 },
            ModRoute { source: 6, dest: 1, amount: 0.14 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Split Transformer", Patch {
        osc_mode: 3,
        fm_algorithm: 3,
        fm_ratios: [0.5, 1.0, 3.0],
        fm_index: 0.27,
        fm_feedback: 0.12,
        mix: 0.48,
        attack: 0.01,
        decay: 0.24,
        sustain: 0.4,
        release: 0.12,
        cutoff: 0.38,
        sub: 0.21,
        drive: 0.12,
        lfo_rate: 0.23,
        routes: [
            ModRoute { source: 2, dest: 0, amount: 0.32 },
            ModRoute { source: 3, dest: 1, amount: 0.14 },
            ModRoute { source: 4, dest: 2, amount: 0.19 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Lithium Choir", Patch {
        osc_mode: 3,
        fm_algorithm: 1,
        fm_ratios: [1.002, 2.005, 3.99],
        fm_index: 0.13,
        fm_feedback: 0.04,
        mix: 0.58,
        attack: 0.53,
        decay: 0.61,
        sustain: 0.8,
        release: 0.73,
        cutoff: 0.58,
        chorus: 0.49,
        lfo_rate: 0.12,
        routes: [
            ModRoute { source: 1, dest: 0, amount: 0.09 },
            ModRoute { source: 5, dest: 1, amount: 0.15 },
            ModRoute { source: 6, dest: 2, amount: -0.1 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Broken Escapement", Patch {
        osc_mode: 3,
        fm_algorithm: 0,
        fm_ratios: [2.49, 4.0, 9.03],
        fm_index: 0.32,
        fm_feedback: 0.13,
        mix: 0.64,
        attack: 0.01,
        decay: 0.19,
        sustain: 0.09,
        release: 0.12,
        cutoff: 0.57,
        filter_env: 0.2,
        lfo_rate: 0.48,
        lfo_shape: 3,
        routes: [
            ModRoute { source: 2, dest: 0, amount: 0.38 },
            ModRoute { source: 1, dest: 1, amount: 0.07 },
            ModRoute { source: 3, dest: 5, amount: 0.13 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Sheared Ribbon", Patch {
        osc_mode: 4,
        sync: 0.25,
        fold: 0.26,
        wave_a: 0.3,
        wave_b: 0.7,
        mix: 0.57,
        attack: 0.33,
        decay: 0.57,
        sustain: 0.69,
        release: 0.51,
        cutoff: 0.49,
        chorus: 0.38,
        lfo_rate: 0.19,
        routes: [
            ModRoute { source: 1, dest: 0, amount: 0.16 },
            ModRoute { source: 3, dest: 1, amount: 0.17 },
            ModRoute { source: 4, dest: 2, amount: 0.11 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Coil Spring", Patch {
        osc_mode: 4,
        sync: 0.34,
        fold: 0.2,
        wave_a: 0.59,
        wave_b: 0.31,
        mix: 0.64,
        attack: 0.01,
        decay: 0.27,
        sustain: 0.19,
        release: 0.24,
        cutoff: 0.47,
        filter_env: 0.42,
        resonance: 0.32,
        lfo_rate: 0.34,
        routes: [
            ModRoute { source: 2, dest: 1, amount: 0.33 },
            ModRoute { source: 2, dest: 0, amount: 0.15 },
            ModRoute { source: 3, dest: 5, amount: 0.13 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Magnetic Teeth", Patch {
        osc_mode: 4,
        sync: 0.41,
        fold: 0.31,
        wave_a: 0.69,
        wave_b: 0.9,
        mix: 0.53,
        attack: 0.06,
        decay: 0.35,
        sustain: 0.48,
        release: 0.28,
        cutoff: 0.4,
        filter_mode: 1,
        resonance: 0.2,
        lfo_rate: 0.45,
        lfo_shape: 2,
        routes: [
            ModRoute { source: 1, dest: 1, amount: 0.14 },
            ModRoute { source: 4, dest: 0, amount: 0.22 },
            ModRoute { source: 3, dest: 2, amount: 0.11 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Tectonic Plate", Patch {
        osc_mode: 4,
        sync: 0.16,
        fold: 0.23,
        wave_a: 0.36,
        wave_b: 0.68,
        mix: 0.45,
        attack: 0.68,
        decay: 0.81,
        sustain: 0.73,
        release: 0.74,
        cutoff: 0.32,
        sub: 0.18,
        chorus: 0.18,
        lfo_rate: 0.08,
        routes: [
            ModRoute { source: 1, dest: 1, amount: 0.1 },
            ModRoute { source: 1, dest: 0, amount: -0.12 },
            ModRoute { source: 6, dest: 2, amount: 0.12 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Fault Current", Patch {
        osc_mode: 4,
        sync: 0.29,
        fold: 0.35,
        wave_a: 0.75,
        wave_b: 0.43,
        mix: 0.47,
        attack: 0.01,
        decay: 0.29,
        sustain: 0.46,
        release: 0.13,
        cutoff: 0.3,
        sub: 0.24,
        drive: 0.12,
        lfo_rate: 0.32,
        routes: [
            ModRoute { source: 2, dest: 1, amount: 0.24 },
            ModRoute { source: 3, dest: 0, amount: 0.2 },
            ModRoute { source: 4, dest: 5, amount: 0.13 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    ("Experimental / Phosphor Gate", Patch {
        osc_mode: 4,
        sync: 0.38,
        fold: 0.22,
        wave_a: 0.41,
        wave_b: 0.79,
        mix: 0.62,
        attack: 0.13,
        decay: 0.45,
        sustain: 0.62,
        release: 0.42,
        cutoff: 0.51,
        filter_mode: 3,
        lfo_rate: 0.52,
        lfo_shape: 3,
        chorus: 0.28,
        routes: [
            ModRoute { source: 1, dest: 1, amount: 0.12 },
            ModRoute { source: 4, dest: 0, amount: 0.19 },
            ModRoute { source: 5, dest: 2, amount: -0.1 },
            ModRoute::OFF,
        ],
        ..Patch::INIT
    }),
    // Keep factory IDs 0–35 immutable. First six are the soundcheck references.
    ("Industrial / PISTON", PISTON),
    ("Industrial / COLD STEEL", STEEL),
    ("Industrial / SIREN", SIREN),
    ("Industrial / CONCRETE", CONCRETE),
    ("Industrial / FURNACE", FURNACE),
    ("Industrial / RATCHET", RATCHET),
    ("Bass / Diesel", Patch { drive: 0.79, wave_b: 0.98, mix: 0.51, filter_env: 0.84, ..PISTON }),
    ("Bass / Camshaft", Patch { osc_mode: 2, transpose_b: 12, mix: 0.41, cutoff: 0.31, ..PISTON }),
    ("Bass / Bore", Patch { wave_a: 0.09, release: 0.22, decay: 0.39, sub: 0.53, ..PISTON }),
    ("Metal / Anvil", Patch { fm_algorithm: 2, fm_ratios: [1.41, 4.77, 9.02], fm_feedback: 0.37, ..STEEL }),
    ("Metal / Shavings", Patch { filter_mode: 1, release: 0.29, fm_ratios: [3.19, 2.3, 5.29], ..STEEL }),
    ("Metal / Plate", Patch { fm_algorithm: 1, fm_index: 0.37, sustain: 0.04, chorus: 0.42, ..STEEL }),
    ("Lead / Strobe", Patch { lfo_shape: 3, lfo_division: 15, sync: 0.66, lfo_depth: 0.51, ..SIREN }),
    ("Lead / Klaxon", Patch { transpose_b: 7, osc_mode: 0, lfo_target: 2, lfo_rate: 0.74, glide: 0.1, ..SIREN }),
    ("Lead / Oscillate", Patch { lfo_target: 0, fold: 0.71, wave_b: 0.46, lfo_division: 10, ..SIREN }),
    ("Rave / Tunnel", Patch { wave_a: 0.93, filter_env: 0.68, detune: 0.7, chorus: 0.44, ..CONCRETE }),
    ("Rave / Static", Patch { osc_mode: 1, transpose_b: 7, mix: 0.52, drive: 0.41, ..CONCRETE }),
    ("Rave / Shout", Patch { filter_mode: 1, resonance: 0.58, release: 0.35, sustain: 0.36, ..CONCRETE }),
    ("Drone / Cinder", Patch { osc_mode: 3, fm_algorithm: 3, fm_ratios: [1.01, 2.99, 5.5], ..FURNACE }),
    ("Drone / Plasma", Patch { lfo_division: 2, fold: 0.57, sync: 0.79, chorus: 0.8, ..FURNACE }),
    ("Drone / Smelter", Patch { osc_mode: 2, wave_b: 0.84, filter_mode: 3, lfo_target: 3, ..FURNACE }),
    ("Perc / Relay", Patch { filter_mode: 1, fm_index: 0.66, fm_algorithm: 1, ..RATCHET }),
    ("Perc / Hammer", Patch { fm_ratios: [1.98, 3.04, 4.93], drive: 0.62, decay: 0.22, ..RATCHET }),
    ("Perc / Spark", Patch { fm_ratios: [4.73, 7.04, 11.4], release: 0.16, cutoff: 0.81, ..RATCHET }),
    ("Raw / Borehole", BOREHOLE),
    ("Raw / Cable", CABLE),
    ("Raw / Sheet", SHEET),
    ("Raw / Subway", SUBWAY),
    ("Raw / Cathode", CATHODE),
    ("Raw / Fog", FOG),
    ("Raw / Rubble", RUBBLE),
    ("Raw / Relic", RELIC),
    ("Atmos / Vault", VAULT),
    ("Atmos / Oxide", OXIDE),
    ("Atmos / Nave", NAVE),
    ("Atmos / Drift", DRIFT),
    ("Atmos / Rotor", ROTOR),
    ("Atmos / Abyss", ABYSS),
    ("Alloy / Monolith", MONOLITH),
    ("Alloy / Wireglass", WIREGLASS),
    ("Alloy / Turbine", TURBINE),
    ("Alloy / Sirens", SIRENS),
    ("Alloy / Cistern", CISTERN),
    ("Alloy / Arc Flash", ARC_FLASH),
    ("Alloy / Lattice", LATTICE),
    ("Alloy / Ash Choir", ASH_CHOIR),
    voice::BANK[0],
    voice::BANK[1],
    voice::BANK[2],
    voice::BANK[3],
]);

/// Four additive materials. Two different articulations per material, all polyphonic.
pub const ALLOY_START: usize = 74;
/// Formant-based sounds start after the eight original Alloy articulations.
pub const VOICE_START: usize = 82;

const ALLOY: Patch = Patch {
    osc_mode: 5, compensated: true, sub: 0.0, lfo_sync: 1, lfo_depth: 0.82,
    macro_ranges: [[0.23, 0.81], [0.42, 0.99], [0.45, 0.98], [0.09, 0.82]],
    ..Patch::INIT
};

// The bow circles a heavy plate once every four bars. Let the low-mid partials ring.
const MONOLITH: Patch = Patch {
    fm_algorithm: 0, wave_a: 0.36, wave_b: 0.46, detune: 0.62, mix: 0.55,
    attack: 0.45, decay: 0.91, sustain: 0.87, release: 0.92,
    cutoff: 0.33, resonance: 0.53, filter_env: 0.15, drive: 0.31, chorus: 0.56,
    lfo_division: 2, lfo_target: 3,
    routes: [route(1, 0, 0.29), route(1, 2, -0.084), route(4, 1, 0.19), route(2, 3, 0.12)],
    ..ALLOY
};

// Each pitch owns six differently timed glints. Let edges move above the chord.
const WIREGLASS: Patch = Patch {
    fm_algorithm: 1, wave_a: 0.72, wave_b: 0.71, detune: 0.12, mix: 0.81,
    attack: 0.18, decay: 0.67, sustain: 0.85, release: 0.79,
    cutoff: 0.76, resonance: 0.29, filter_env: 0.14, drive: 0.12, chorus: 0.38,
    lfo_division: 3, lfo_target: 0, lfo_depth: 0.96,
    routes: [route(1, 0, -0.36), route(6, 3, 0.13), route(2, 0, 0.18), route(4, 5, 0.17)],
    ..ALLOY
};

// Three smoothed metallic stabs over four motor pulses per bar, even on a single held key.
const TURBINE: Patch = Patch {
    fm_algorithm: 2, wave_a: 0.53, wave_b: 0.63, detune: 0.19, mix: 0.71,
    attack: 0.2, decay: 0.76, sustain: 0.89, release: 0.57,
    cutoff: 0.48, resonance: 0.68, filter_env: 0.23, drive: 0.33, chorus: 0.17,
    lfo_division: 4, lfo_target: 1, lfo_depth: 1.0,
    macro_ranges: [[0.31, 0.75], [0.67, 1.0], [0.24, 0.90], [0.04, 0.68]],
    routes: [route(1, 0, -0.29), route(1, 2, -0.2), route(6, 1, 0.36), route(2, 5, 0.16)],
    ..ALLOY
};

// The two lower formants travel against each other while the fundamental stays fixed.
const SIRENS: Patch = Patch {
    fm_algorithm: 3, wave_a: 0.72, wave_b: 0.55, detune: 0.055, mix: 0.81,
    attack: 0.36, decay: 0.68, sustain: 0.90, release: 0.84,
    filter_mode: 1, cutoff: 0.49, resonance: 0.67, drive: 0.19, chorus: 0.22,
    lfo_division: 5, lfo_target: 0, lfo_depth: 0.56,
    routes: [route(1, 0, 0.26), route(1, 1, -0.37), route(4, 2, 0.11), route(6, 5, 0.15)],
    ..ALLOY
};

// A short, damped strike followed by a hollow, strongly dispersed plate resonance.
const CISTERN: Patch = Patch {
    fm_algorithm: 0, wave_a: 0.81, wave_b: 0.85, detune: 0.17, mix: 0.84,
    attack: 0.04, decay: 0.57, sustain: 0.65, release: 0.92,
    filter_mode: 1, cutoff: 0.23, resonance: 0.72, filter_env: 0.56, drive: 0.35, chorus: 0.13,
    lfo_division: 7, lfo_target: 3, lfo_depth: 0.71,
    routes: [route(1, 0, 0.19), route(2, 3, -0.13), route(4, 2, 0.09), route(6, 1, 0.10)],
    ..ALLOY
};

// Resonant glass with a fast front and a wash of irregular high partials.
const ARC_FLASH: Patch = Patch {
    fm_algorithm: 1, wave_a: 0.28, wave_b: 0.17, detune: 0.42, mix: 0.89,
    attack: 0.055, decay: 0.46, sustain: 0.64, release: 0.70,
    filter_mode: 2, cutoff: 0.20, resonance: 0.41, filter_env: 0.19, drive: 0.49, chorus: 0.18,
    lfo_division: 6, lfo_target: 0, lfo_depth: 1.0, lfo_shape: 1,
    routes: [route(1, 0, 0.21), route(4, 1, 0.49), route(2, 0, 0.32), route(6, 3, 0.15)],
    ..ALLOY
};

// Motor teeth in dotted half notes. The clock realigns with 4/4 after three bars.
const LATTICE: Patch = Patch {
    fm_algorithm: 2, wave_a: 0.82, wave_b: 0.76, detune: 0.17, mix: 0.88,
    attack: 0.25, decay: 0.94, sustain: 0.93, release: 0.77,
    filter_mode: 1, cutoff: 0.49, resonance: 0.60, filter_env: 0.18, drive: 0.51, chorus: 0.28,
    lfo_division: 5, lfo_target: 3, lfo_depth: 0.91,
    macro_ranges: [[0.25, 0.75], [0.52, 1.0], [0.42, 0.95], [0.11, 0.84]],
    routes: [route(1, 2, 0.17), route(2, 0, 0.11), route(4, 1, 0.21), route(6, 5, 0.29)],
    ..ALLOY
};

// Slow minor choir. The top formant fades into the room over an eight-bar cycle.
const ASH_CHOIR: Patch = Patch {
    fm_algorithm: 3, wave_a: 0.44, wave_b: 0.38, detune: 0.89, mix: 0.82,
    attack: 0.58, decay: 0.91, sustain: 0.94, release: 0.97,
    cutoff: 0.49, resonance: 0.56, filter_env: 0.29, drive: 0.11, chorus: 0.61,
    lfo_division: 1, lfo_target: 0, lfo_depth: 0.87,
    macro_ranges: [[0.23, 0.82], [0.22, 0.85], [0.54, 1.0], [0.27, 0.96]],
    routes: [route(1, 1, 0.28), route(2, 0, -0.23), route(4, 3, 0.22), route(6, 2, 0.13)],
    ..ALLOY
};

pub const INDUSTRIAL_START: usize = 36;
const fn route(source: u8, dest: u8, amount: f32) -> ModRoute { ModRoute { source, dest, amount } }
const PISTON: Patch = Patch {
    wave_a: 0.29, wave_b: 0.68, sub: 0.29, mix: 0.28, drive: 0.48,
    attack: 0.0, decay: 0.22, sustain: 0.43, release: 0.077,
    cutoff: 0.27, filter_env: 0.53, resonance: 0.37, mono: true, compensated: true,
    macro_ranges: [[0.08,0.94],[0.0,1.0],[0.0,0.0],[0.0,0.2]],
    routes: [route(3,5,0.21),route(4,2,0.12),ModRoute::OFF,ModRoute::OFF], ..Patch::INIT
};
const STEEL: Patch = Patch {
    osc_mode: 3, fm_algorithm: 0, fm_ratios: [1.41, 3.17, 7.11], fm_index: 0.17,
    fm_feedback: 0.18, mix: 0.81, attack: 0.0, decay: 0.26, sustain: 0.08,
    release: 0.13, cutoff: 0.64, filter_env: 0.35, drive: 0.17, compensated: true,
    routes: [route(2,0,0.16),route(3,0,0.35),route(4,1,0.27),ModRoute::OFF], ..Patch::INIT
};
const SIREN: Patch = Patch {
    osc_mode: 4, wave_a: 0.66, wave_b: 0.8, sync: 0.42, fold: 0.18, mix: 0.69,
    attack: 0.012, decay: 0.3, sustain: 0.73, release: 0.15, cutoff: 0.58, resonance: 0.4,
    lfo_sync: 1, lfo_division: 12, lfo_target: 1, lfo_depth: 0.39,
    drive: 0.26, mono: true, glide: 0.32, compensated: true,
    routes: [route(3,0,0.24),route(4,1,0.31),ModRoute::OFF,ModRoute::OFF], ..Patch::INIT
};
const CONCRETE: Patch = Patch {
    wave_a: 0.67, wave_b: 0.52, detune: 0.41, mix: 0.58, attack: 0.0,
    decay: 0.32, sustain: 0.22, release: 0.22, cutoff: 0.37, resonance: 0.41,
    filter_env: 0.52, chorus: 0.29, drive: 0.24, compensated: true,
    routes: [route(3,2,0.15),route(4,3,0.26),ModRoute::OFF,ModRoute::OFF], ..Patch::INIT
};
const FURNACE: Patch = Patch {
    osc_mode: 4, wave_a: 0.32, wave_b: 0.91, mix: 0.37, fold: 0.19, sync: 0.29,
    attack: 0.47, release: 0.68, chorus: 0.47, filter_mode: 2, cutoff: 0.14,
    lfo_sync: 1, lfo_division: 1, lfo_target: 0, lfo_depth: 0.8, compensated: true,
    routes: [route(1,1,0.12),route(4,0,0.19),route(6,3,0.34),ModRoute::OFF], ..Patch::INIT
};
const RATCHET: Patch = Patch {
    osc_mode: 3, fm_algorithm: 2, fm_ratios: [2.4, 4.71, 8.29], fm_index: 0.48,
    mix: 0.9, attack: 0.0, decay: 0.17, sustain: 0.0, release: 0.06,
    cutoff: 0.53, filter_env: 0.51, drive: 0.27, compensated: true,
    routes: [route(2,4,0.74),route(2,0,0.21),route(4,1,0.27),ModRoute::OFF], ..Patch::INIT
};

/// IDs 60–67. Append after the original industrial patches to preserve saved sounds.
pub const RAW_START: usize = 60;

// A short FM bite above the fundamental. No stereo modulation down in the kick.
const BOREHOLE: Patch = Patch {
    osc_mode: 3, fm_algorithm: 2, fm_ratios: [2.0, 3.0, 7.0],
    fm_index: 0.16, fm_feedback: 0.23, mix: 0.36, sub: 0.10,
    mono: true, glide: 0.14, attack: 0.0, decay: 0.35, sustain: 0.41, release: 0.15,
    cutoff: 0.21, filter_env: 0.51, resonance: 0.56, drive: 0.68,
    lfo_sync: 1, lfo_division: 7, lfo_target: 3, lfo_depth: 0.76,
    macro_ranges: [[0.29, 0.75], [0.09, 1.0], [0.0, 0.23], [0.0, 0.25]],
    routes: [route(2, 0, 0.31), route(2, 5, 0.16), route(4, 1, 0.23), route(1, 2, 0.035)],
    compensated: true, ..Patch::INIT
};

// Two FM pairs. A nearly harmonic second carrier leaves a slow beat in the tube.
const CABLE: Patch = Patch {
    osc_mode: 3, fm_algorithm: 1, fm_ratios: [2.0, 3.024, 5.38],
    fm_index: 0.08, fm_feedback: 0.19, mix: 0.43,
    attack: 0.0, decay: 0.43, sustain: 0.09, release: 0.33,
    cutoff: 0.46, filter_env: 0.41, resonance: 0.53, drive: 0.33, chorus: 0.12,
    lfo_sync: 1, lfo_division: 5, lfo_target: 3, lfo_depth: 0.58,
    macro_ranges: [[0.30, 0.77], [0.14, 0.96], [0.12, 0.85], [0.17, 0.81]],
    routes: [route(2, 0, 0.30), route(1, 2, -0.07), route(4, 1, 0.21), route(3, 5, 0.15)],
    compensated: true, ..Patch::INIT
};

// The envelope excites two inharmonic stacks then leaves a narrow metallic ring.
#[allow(clippy::approx_constant, reason = "6.28 is the calibrated FM ratio for Sheet")]
const SHEET: Patch = Patch {
    osc_mode: 3, fm_algorithm: 3, fm_ratios: [3.43, 6.28, 10.71],
    fm_index: 0.29, fm_feedback: 0.33, mix: 0.62,
    attack: 0.0, decay: 0.46, sustain: 0.14, release: 0.36,
    filter_mode: 1, cutoff: 0.39, filter_env: 0.46, resonance: 0.81, drive: 0.42,
    lfo_sync: 1, lfo_division: 10, lfo_target: 1, lfo_shape: 1, lfo_depth: 0.27,
    macro_ranges: [[0.28, 0.69], [0.12, 0.92], [0.08, 0.61], [0.07, 0.64]],
    routes: [route(2, 0, 0.35), route(1, 3, 0.16), route(2, 4, -0.04), route(4, 1, 0.23)],
    compensated: true, ..Patch::INIT
};

// Dub chords. The octave opens on impact, leaving room below the band-pass for the TB.
const SUBWAY: Patch = Patch {
    wave_a: 0.71, wave_b: 0.93, detune: 0.63, transpose_b: 12, mix: 0.15,
    attack: 0.025, decay: 0.57, sustain: 0.33, release: 0.49,
    filter_mode: 1, cutoff: 0.32, filter_env: 0.38, resonance: 0.78, drive: 0.48, chorus: 0.43,
    lfo_sync: 1, lfo_division: 7, lfo_target: 1, lfo_depth: 0.38,
    macro_ranges: [[0.33, 0.78], [0.10, 0.9], [0.13, 0.86], [0.21, 0.84]],
    routes: [route(2, 3, 0.25), route(1, 1, -0.12), route(4, 0, 0.18), route(2, 5, 0.17)],
    compensated: true, ..Patch::INIT
};

// Retriggered sync hook. The folded slave climbs against the dotted eighth pulse.
const CATHODE: Patch = Patch {
    osc_mode: 4, sync: 0.24, fold: 0.27, mix: 0.69,
    mono: true, glide: 0.23, attack: 0.0, decay: 0.35, sustain: 0.35, release: 0.19,
    filter_mode: 1, cutoff: 0.31, filter_env: 0.51, resonance: 0.83, drive: 0.56,
    lfo_sync: 1, lfo_division: 10, lfo_target: 1, lfo_shape: 1, lfo_depth: 0.41,
    macro_ranges: [[0.26, 0.80], [0.04, 0.87], [0.03, 0.42], [0.02, 0.56]],
    routes: [route(2, 1, 0.26), route(1, 0, -0.14), route(3, 0, 0.17), route(4, 3, 0.19)],
    compensated: true, ..Patch::INIT
};

// Slow ring-modulated fifths. The free LFO gives repeated chords a different drift.
const FOG: Patch = Patch {
    osc_mode: 1, wave_a: 0.61, wave_b: 0.75, detune: 0.51, transpose_b: 7, mix: 0.58,
    attack: 0.31, decay: 0.83, sustain: 0.73, release: 0.84,
    filter_mode: 2, cutoff: 0.17, resonance: 0.44, drive: 0.39, chorus: 0.67,
    lfo_rate: 0.12, lfo_target: 2, lfo_depth: 0.21,
    macro_ranges: [[0.29, 0.76], [0.08, 0.87], [0.23, 0.92], [0.31, 0.85]],
    routes: [route(1, 1, 0.17), route(1, 3, -0.23), route(2, 2, 0.09), route(4, 0, 0.15)],
    compensated: true, ..Patch::INIT
};

// A short, collapsing stack. Hold a key for a single impact with no sustained bed.
const RUBBLE: Patch = Patch {
    osc_mode: 3, fm_algorithm: 0, fm_ratios: [1.50, 4.93, 8.29],
    fm_index: 0.25, fm_feedback: 0.37, mix: 0.43, sub: 0.11,
    attack: 0.0, decay: 0.34, sustain: 0.0, release: 0.12,
    cutoff: 0.36, filter_env: 0.66, resonance: 0.51, drive: 0.71,
    lfo_sync: 1, lfo_division: 7, lfo_target: 3, lfo_depth: 0.74,
    macro_ranges: [[0.26, 0.74], [0.08, 0.96], [0.03, 0.55], [0.03, 0.53]],
    routes: [route(2, 4, 0.51), route(2, 0, 0.38), route(1, 2, 0.10), route(4, 1, 0.27)],
    compensated: true, ..Patch::INIT
};

// A distant phase-modulated call. Slow colour changes carry through note releases.
const RELIC: Patch = Patch {
    osc_mode: 2, wave_a: 0.26, wave_b: 0.65, detune: 0.74, transpose_b: 19, mix: 0.69,
    attack: 0.11, decay: 0.63, sustain: 0.55, release: 0.66,
    filter_mode: 1, cutoff: 0.47, resonance: 0.78, chorus: 0.49, drive: 0.29,
    lfo_sync: 1, lfo_division: 3, lfo_target: 1, lfo_depth: 0.24,
    macro_ranges: [[0.35, 0.71], [0.05, 0.89], [0.20, 0.83], [0.24, 0.86]],
    routes: [route(1, 4, 0.008), route(1, 1, -0.17), route(2, 3, 0.21), route(4, 0, 0.14)],
    compensated: true, ..Patch::INIT
};

/// The pad bank keeps the root fixed while modulating its partials. No sub oscillator,
/// pitch modulation or added thirds: the TBs and the chord determine the harmony.
pub const ATMOS_START: usize = 68;

// Bowed unison. Crossfade two beating oscillators as the low-pass opens over four bars.
const VAULT: Patch = Patch {
    wave_a: 0.63, wave_b: 0.77, detune: 0.43, mix: 0.42,
    attack: 0.43, decay: 0.94, sustain: 0.87, release: 0.86,
    cutoff: 0.33, resonance: 0.53, filter_env: 0.19, chorus: 0.64, drive: 0.13,
    lfo_sync: 1, lfo_division: 2, lfo_depth: 0.52, lfo_target: 1,
    macro_ranges: [[0.27, 0.74], [0.20, 0.87], [0.45, 0.98], [0.22, 0.88]],
    routes: [route(1, 3, -0.18), route(1, 1, 0.15), route(2, 0, 0.08), route(6, 2, 0.06)],
    compensated: true, ..Patch::INIT
};

// Parallel FM pairs. The upper pair beats against the octave of the first,
// with a slow unsynced modulation so that the texture shifts on each repeat.
const OXIDE: Patch = Patch {
    osc_mode: 3, fm_algorithm: 1, fm_ratios: [2.0, 2.008, 3.004],
    fm_index: 0.22, fm_feedback: 0.13, mix: 0.39,
    attack: 0.33, decay: 0.85, sustain: 0.81, release: 0.77,
    cutoff: 0.47, resonance: 0.52, filter_env: 0.12, chorus: 0.56, drive: 0.17,
    lfo_rate: 0.131, lfo_depth: 0.67, lfo_target: 3,
    macro_ranges: [[0.28, 0.76], [0.20, 0.84], [0.34, 0.93], [0.31, 0.80]],
    routes: [route(1, 0, 0.09), route(1, 2, -0.13), route(4, 1, 0.23), route(2, 0, 0.06)],
    compensated: true, ..Patch::INIT
};

// A choir-like octave enters gradually above the main voice, then recedes.
const NAVE: Patch = Patch {
    wave_a: 0.43, wave_b: 0.72, transpose_b: 12, detune: 0.34, mix: 0.17,
    attack: 0.54, decay: 0.95, sustain: 0.90, release: 0.94,
    filter_mode: 2, cutoff: 0.12, resonance: 0.41, drive: 0.17, chorus: 0.82,
    lfo_sync: 1, lfo_division: 1, lfo_target: 0, lfo_depth: 0.55,
    macro_ranges: [[0.32, 0.71], [0.14, 0.87], [0.51, 1.0], [0.20, 0.94]],
    routes: [route(1, 3, 0.16), route(2, 3, 0.24), route(1, 1, -0.19), route(6, 0, 0.11)],
    compensated: true, ..Patch::INIT
};

// Slowly varying phase modulation. The band-pass lets the pads float above the bass.
const DRIFT: Patch = Patch {
    osc_mode: 2, wave_a: 0.21, wave_b: 0.37, transpose_b: 12, detune: 0.48, mix: 0.42,
    attack: 0.41, decay: 0.75, sustain: 0.79, release: 0.97,
    filter_mode: 1, cutoff: 0.29, resonance: 0.70, filter_env: 0.17, drive: 0.23,
    chorus: 0.67, lfo_rate: 0.094, lfo_target: 3, lfo_depth: 0.68,
    macro_ranges: [[0.28, 0.69], [0.15, 0.85], [0.40, 0.94], [0.26, 0.92]],
    routes: [route(1, 0, -0.21), route(1, 2, 0.08), route(2, 1, 0.12), route(6, 3, 0.22)],
    compensated: true, ..Patch::INIT
};

// A hard-synced stack breathes against the straight kick in dotted quarters.
const ROTOR: Patch = Patch {
    osc_mode: 4, sync: 0.31, fold: 0.16, mix: 0.38,
    attack: 0.29, decay: 0.68, sustain: 0.78, release: 0.73,
    filter_mode: 1, cutoff: 0.28, resonance: 0.68, filter_env: 0.16, drive: 0.16, chorus: 0.47,
    lfo_sync: 1, lfo_division: 7, lfo_shape: 1, lfo_target: 1, lfo_depth: 0.68,
    macro_ranges: [[0.31, 0.70], [0.22, 0.80], [0.34, 0.93], [0.22, 0.81]],
    routes: [route(1, 0, 0.11), route(1, 1, 0.06), route(4, 3, 0.22), route(1, 3, -0.12)],
    compensated: true, ..Patch::INIT
};

// An octave ring modulator swells through the fundamental over eight bars.
const ABYSS: Patch = Patch {
    osc_mode: 1, wave_a: 0.17, wave_b: 0.46, transpose_b: 12, detune: 0.20, mix: 0.36,
    attack: 0.63, decay: 0.93, sustain: 0.92, release: 0.98,
    cutoff: 0.27, resonance: 0.43, filter_env: 0.13, chorus: 0.71, drive: 0.17,
    lfo_sync: 1, lfo_division: 1, lfo_target: 3, lfo_depth: 0.77,
    macro_ranges: [[0.30, 0.78], [0.15, 0.93], [0.29, 0.94], [0.27, 0.90]],
    routes: [route(1, 2, 0.11), route(1, 1, 0.25), route(4, 0, 0.025), route(2, 5, 0.17)],
    compensated: true, ..Patch::INIT
};

impl super::acid_synth::Slot {
    /// Replace only the sound. Macro positions and the playing phrase belong to the slot.
    pub fn select_factory_preset(&mut self, index: usize) {
        if let Some((_, patch)) = PRESETS.get(index) {
            self.user_preset.clear();
            self.preset = index as u8;
            self.patch = *patch;
        }
    }
}

#[cfg(test)]
#[path = "acid_levels.rs"]
mod levels;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::acid_synth::Slot;

    #[test]
    fn every_experimental_sound_survives_project_validation() {
        assert_eq!(PRESETS[EXPERIMENTAL_START - 1].0, "Bass / Relay Shunt");
        assert_eq!(INDUSTRIAL_START - EXPERIMENTAL_START, 12);
        assert_eq!(RAW_START - INDUSTRIAL_START, 24);
        assert_eq!(ATMOS_START - RAW_START, 8);
        assert_eq!(ALLOY_START - ATMOS_START, 6);
        assert_eq!(VOICE_START - ALLOY_START, 8);
        assert_eq!(PRESETS.len() - VOICE_START, voice::BANK.len());
        assert!(PRESETS.len() <= 128);
        for (index, (name, patch)) in PRESETS.iter().enumerate().skip(EXPERIMENTAL_START) {
            if index < INDUSTRIAL_START { assert!(name.starts_with("Experimental / ")); }
            assert!(PRESETS[..index].iter().all(|(n, p)| n != name && p != patch));
            let mut slot = Slot::default();
            let macros = slot.macros;
            let step = slot.step(0);
            slot.select_factory_preset(index);
            slot.sanitize();
            assert_eq!(&slot.patch, patch, "{name}");
            assert_eq!(slot.preset as usize, index);
            assert_eq!(slot.macros, macros);
            assert_eq!(slot.step(0), step);
            assert!(patch.routes.iter().filter(|r| r.source != 0).count() >= 2);
        }
    }

    #[test]
    fn experimental_chords_render_with_headroom() {
        use crate::studio::acid_synth::{Bank, Instrument};
        let bank = Bank::new();
        for (name, patch) in &PRESETS[EXPERIMENTAL_START..] {
            let mut slot = Slot::default();
            slot.enabled = true;
            slot.patch = *patch;
            let mut synth = Instrument::default();
            let mut peak = 0.0f32;
            for block in 0..768 {
                let mut output = [0.0; 64];
                synth.render(&bank, &slot, &mut output, f64::from(block) * 0.64, 0.01, true);
                for sample in output {
                    assert!(sample.is_finite(), "{name}");
                    peak = peak.max(sample.abs());
                }
            }
            assert!((0.001..1.0).contains(&peak), "{name}: peak {peak}");
        }
    }

    #[test]
    fn raw_bank_has_usable_levels_and_audible_macro_travel_at_140() {
        use crate::studio::acid_synth::{Bank, Instrument, Step};
        let bank = Bank::new();
        let ticks_per_frame = 140.0 * 192.0 / (60.0 * 44100.0);
        // Include sparse percussive gates, a short dub chord and a held pad.
        let phrases = [
            ([38, 0, 0, 0], 1), ([50, 0, 0, 0], 1), ([38, 0, 0, 0], 1),
            ([50, 53, 60, 65], 1), ([50, 0, 0, 0], 1), ([50, 57, 65, 0], 4),
            ([38, 0, 0, 0], 1), ([62, 0, 0, 0], 4),
        ];
        for (i, (notes, gate_steps)) in phrases.into_iter().enumerate() {
            let name = PRESETS[RAW_START + i].0;
            let mut slot = Slot::default();
            slot.enabled = true;
            slot.select_factory_preset(RAW_START + i);
            slot.set_step_rate(48);
            slot.steps = [Step::default(); 16];
            slot.steps[0] = Step { notes, gate_steps };
            let mut open = slot.clone();
            open.macros = [0.81, 0.81, 0.45, 0.59];
            let mut a = Instrument::default();
            let mut b = Instrument::default();
            let mut energy = 0.0;
            let mut changed = 0.0;
            for block in 0..300 {
                let tick = f64::from(block * 64) * ticks_per_frame;
                let (mut dry, mut bright) = ([0.0; 64], [0.0; 64]);
                a.render(&bank, &slot, &mut dry, tick, ticks_per_frame, true);
                b.render(&bank, &open, &mut bright, tick, ticks_per_frame, true);
                for (x, y) in dry.into_iter().zip(bright) {
                    energy += x * x;
                    changed += (x - y).powi(2);
                    assert!(x.abs().max(y.abs()) < 0.7, "{name}");
                }
            }
            let rms = (energy / (300.0 * 64.0)).sqrt();
            assert!((0.006..0.15).contains(&rms), "{name} RMS {rms}");
            assert!(changed > 0.01 * energy, "{name} does not respond to macros");
        }
    }

    #[test]
    fn atmos_sustains_a_tuned_chord_in_stereo_and_mono_at_137() {
        use crate::studio::acid_synth::{Bank, Instrument, Step};
        let bank = Bank::new();
        let ticks_per_frame = 137.0 * 192.0 / (60.0 * 44100.0);
        for (i, (name, patch)) in PRESETS[ATMOS_START..ALLOY_START].iter().enumerate() {
            assert!(name.starts_with("Atmos / "));
            assert!(!patch.mono && patch.compensated && patch.sub == 0.0, "{name}");
            assert_ne!(patch.lfo_target, 2, "{name} modulates pitch");
            assert!(patch.routes.iter().all(|route| route.dest != 4), "{name}");
            let mut slot = Slot::default();
            slot.enabled = true;
            slot.select_factory_preset(ATMOS_START + i);
            slot.set_step_rate(48);
            slot.steps = [Step::default(); 16];
            slot.steps[0] = Step { notes: [50, 57, 60, 65], gate_steps: 14 };
            slot.macros = [0.52, 0.65, 0.77, 0.49];
            let mut synth = Instrument::default();
            let (mut mid, mut side, mut tail) = (0.0, 0.0, 0.0);
            for block in 0..1200 {
                let tick = f64::from(block * 64) * ticks_per_frame;
                let mut bus = [0.0; 64];
                synth.render(&bank, &slot, &mut bus, tick, ticks_per_frame, true);
                for x in bus {
                    let y = synth.spread(x, slot.macro_value(2)) as f32;
                    assert!(x.abs() + y.abs() < 0.85, "{name}");
                    // Measure after the slowest swell, before the gate closes at block 1056.
                    if (850..1050).contains(&block) {
                        mid += x * x;
                        side += y * y;
                    } else if block >= 1100 {
                        tail += x * x;
                    }
                }
            }
            let rms = (mid / (200.0 * 64.0)).sqrt();
            assert!((0.015..0.25).contains(&rms), "{name} RMS {rms}");
            assert!((0.005..0.5).contains(&(side / mid)), "{name} stereo energy");
            assert!(tail > 0.02 * mid, "{name} abrupt release");
        }
    }

    #[test]
    fn missing_factory_sound_does_not_change_slot() {
        let mut slot = Slot::default();
        let original = slot.clone();
        slot.select_factory_preset(usize::MAX);
        assert_eq!(slot, original);
    }
}
