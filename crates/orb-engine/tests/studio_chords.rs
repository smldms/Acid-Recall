//! Verify harmony in the actual stereo master as well as in the read-only synth meters.
use orb_engine::frame::{Devices, Engine};
use orb_engine::studio::Studio;
use orb_engine::studio::acid_live::Event;
use orb_engine::studio::acid_presets::ALLOY_START;
use orb_engine::studio::acid_synth::{PhraseLength, Step};
use orb_engine::studio::audio_file::RATE;
use orb_engine::studio::convolution::Convolver;
use orb_engine::tables::Tables;
use std::f64::consts::TAU;
use std::sync::Arc;

const DM7: [u8; 4] = [50, 53, 57, 60];

fn instrument(row: usize, mono: bool) -> Engine {
    let mut studio = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
    let slot = &mut studio.settings.synth_slots[row];
    slot.enabled = true;
    slot.tb_enabled = Some(false);
    slot.select_factory_preset(ALLOY_START);
    slot.patch.mono = mono;
    slot.set_length(PhraseLength::Bars(4));
    slot.set_step_rate(48);
    slot.steps = [Step::default(); 16];
    slot.steps[0] = Step {
        notes: DM7,
        gate_steps: 28,
    };
    let mut engine = Engine::new(Arc::new(Tables::new()), Devices::implemented(None));
    engine.frame.studio = Some(Box::new(studio));
    engine.set_tempo(137000);
    engine.mixer_global(0, 100);
    for channel in 0..4 {
        engine.mixer_channel(channel, 0, u8::from(usize::from(channel) == row));
    }
    engine.mixer_channel(row as u8, 1, 106);
    engine.mixer_channel(row as u8, 2, 64);
    engine
}

fn read(engine: &mut Engine, frames: usize) -> Vec<i16> {
    let mut pcm = vec![0; frames * 2];
    for chunk in pcm.chunks_mut(1024) {
        engine.render(chunk, chunk.len() / 2);
    }
    pcm
}

fn pitches(engine: &Engine, row: usize) -> Vec<u8> {
    let mut out: Vec<_> = engine.frame.studio.as_ref().unwrap().synth_notes()[row]
        .into_iter()
        .filter(|&n| n != 0)
        .collect();
    out.sort_unstable();
    out
}

/// Hann-windowed amplitude in the mono fold-down, at the exact equal-tempered frequency.
fn amplitude(pcm: &[i16], midi: u8) -> f64 {
    let hz = 440.0 * 2.0_f64.powf((f64::from(midi) - 69.0) / 12.0);
    let len = (pcm.len() / 2) as f64;
    let (mut x, mut y) = (0.0, 0.0);
    for (i, lr) in pcm.chunks_exact(2).enumerate() {
        let w = 0.5 - 0.5 * (TAU * i as f64 / len).cos();
        let sample = w * (f64::from(lr[0]) + f64::from(lr[1])) / 65536.0;
        let (s, c) = (TAU * i as f64 * hz / RATE as f64).sin_cos();
        x += c * sample;
        y += s * sample;
    }
    4.0 * x.hypot(y) / len
}

#[test]
fn four_fundamentals_reach_the_master_simultaneously_with_a_mono_control() {
    let mut synth = instrument(1, true);
    synth.play();
    let dry = read(&mut synth, RATE * 2);
    assert_eq!(pitches(&synth, 1), [50]);
    let mut poly = instrument(1, false);
    poly.play();
    let chord = read(&mut poly, RATE * 2);
    assert_eq!(pitches(&poly, 1), DM7);
    assert!(chord.iter().all(|v| v.unsigned_abs() < 32767));
    // Each half-second slice must contain every note of Dm7. A broken chord played
    // a note at a time could otherwise sneak through a full-phrase measurement.
    for start in [RATE * 2, RATE * 3] {
        let mono = DM7.map(|n| amplitude(&dry[start..start + RATE], n));
        let multi = DM7.map(|n| amplitude(&chord[start..start + RATE], n));
        eprintln!("Dm7 POLY {multi:.5?}  MONO {mono:.5?}");
        assert!(mono[0] > 0.001);
        assert!(multi.iter().all(|&x| x > 0.001));
        for n in 1..4 {
            assert!(multi[n] > mono[n] * 10.0, "missing pitch {}", DM7[n]);
        }
    }
}

#[test]
fn switching_voice_mode_revoices_held_steps_and_chord_lab_matches_the_sequence() {
    let mut synth = instrument(0, true);
    synth.play();
    read(&mut synth, 4096);
    assert_eq!(pitches(&synth, 0), [50]);
    for mono in [false, true] {
        synth.frame.studio.as_mut().unwrap().settings.synth_slots[0]
            .patch
            .mono = mono;
        read(&mut synth, 4096);
        assert_eq!(pitches(&synth, 0), if mono { &DM7[..1] } else { &DM7[..] });
    }
    let mut keys = instrument(1, true);
    let play = |engine: &mut Engine, notes| {
        let studio = engine.frame.studio.as_mut().unwrap();
        studio.live_note(
            1,
            Event::Audition {
                notes,
                frames: 22_050,
            },
            0.0,
            0.0,
        );
        read(engine, 2048);
        pitches(engine, 1)
    };
    assert_eq!(play(&mut keys, DM7), [50]);
    keys.frame.studio.as_mut().unwrap().settings.synth_slots[1]
        .patch
        .mono = false;
    assert_eq!(play(&mut keys, DM7), DM7);
    assert_eq!(play(&mut keys, [57, 0, 0, 0]), [57]);
    read(&mut keys, 22_050);
    assert!(pitches(&keys, 1).is_empty());
}
