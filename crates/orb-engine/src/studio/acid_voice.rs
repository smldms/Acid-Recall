//! Four formant articulations. Moving the first and second formants changes
//! the vowel independently of the played pitch. Leave rhythm to the TR gater.
use super::{Patch, route};

const MOUTH: Patch = Patch {
    osc_mode: 5, fm_algorithm: 3, mix: 0.94, compensated: true, sub: 0.0,
    attack: 0.15, decay: 0.65, sustain: 0.86, release: 0.56,
    lfo_sync: 1, lfo_division: 4, lfo_depth: 0.32,
    macro_ranges: [[0.15, 0.88], [0.23, 0.94], [0.35, 0.87], [0.07, 0.75]],
    ..Patch::INIT
};

// Dark, closed oo. Slow, low resonance with a faint upper throat.
const CRYPT: Patch = Patch {
    wave_a: 0.16, wave_b: 0.04, detune: 0.44, mix: 0.78,
    attack: 0.34, decay: 0.78, sustain: 0.95, release: 0.81,
    cutoff: 0.32, resonance: 0.38, filter_env: 0.11, drive: 0.24, chorus: 0.42,
    lfo_division: 2, lfo_target: 3, lfo_depth: 0.53,
    routes: [route(1, 0, 0.11), route(1, 1, -0.07), route(4, 1, 0.16), route(2, 0, -0.08)],
    ..MOUTH
};

// A short articulated eh–ah in dotted eighths against the straight kick.
const RAIL: Patch = Patch {
    wave_a: 0.61, wave_b: 0.45, detune: 0.035,
    attack: 0.035, decay: 0.26, sustain: 0.67, release: 0.38,
    cutoff: 0.56, resonance: 0.44, filter_env: 0.28, drive: 0.19, chorus: 0.09,
    lfo_division: 10, lfo_shape: 1, lfo_target: 1, lfo_depth: 0.56,
    routes: [route(1, 0, 0.32), route(1, 1, -0.42), route(4, 3, -0.15), route(2, 3, 0.11)],
    ..MOUTH
};

// A sustained open ah, focused at the first formant.
const CANTOR: Patch = Patch {
    wave_a: 0.91, wave_b: 0.21, detune: 0.14,
    attack: 0.22, decay: 0.66, sustain: 0.93, release: 0.65,
    filter_mode: 1, cutoff: 0.52, resonance: 0.46, drive: 0.23, chorus: 0.31,
    lfo_division: 6, lfo_depth: 0.27,
    routes: [route(1, 0, -0.13), route(1, 2, 0.05), route(4, 1, 0.19), route(2, 0, -0.07)],
    ..MOUTH
};

// The high pair of formants hangs above the chord after note-off.
const AIR: Patch = Patch {
    wave_a: 0.24, wave_b: 0.90, detune: 0.78, mix: 0.99,
    attack: 0.48, decay: 0.8, sustain: 0.92, release: 0.92,
    filter_mode: 2, cutoff: 0.42, resonance: 0.24, drive: 0.10, chorus: 0.69,
    lfo_division: 3, lfo_target: 0, lfo_depth: 0.78,
    routes: [route(1, 1, 0.15), route(1, 2, 0.08), route(2, 0, 0.18), route(6, 3, -0.09)],
    ..MOUTH
};

pub(super) const BANK: [(&str, Patch); 4] = [
    ("Voice / Crypt", CRYPT),
    ("Voice / Vowel Rail", RAIL),
    ("Voice / Cantor", CANTOR),
    ("Voice / Hollow Air", AIR),
];
