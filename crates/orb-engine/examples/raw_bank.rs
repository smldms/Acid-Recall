//! Solo audition of the eight Raw patches in factory order at 140 BPM.
//! cargo run -p orb-engine --release --example raw_bank -- AcidSynth-Raw-140.wav
use orb_engine::frame::{BLOCK, Devices, Engine, export::wav_bytes};
use orb_engine::studio::Studio;
use orb_engine::studio::acid_presets::{PRESETS, RAW_START};
use orb_engine::studio::acid_synth::{PhraseLength, Slot, Step};
use orb_engine::studio::audio_file::RATE;
use orb_engine::studio::convolution::{Convolver, synthetic};
use orb_engine::tables::Tables;
use std::{io, sync::Arc};

const BPM: usize = 140;
const FRAMES: usize = RATE * 240 * 4 / BPM;

// Per-phrase RMS targets calibrated to about -17 LUFS integrated on these scores.
// Playback trim is only for the audition. The patches retain their actual levels.
const PREVIEW_RMS: [f32; 8] = [0.125, 0.108, 0.084, 0.098, 0.096, 0.095, 0.099, 0.105];

// Four bars in D. Leave uneven cycles running across the barlines.
fn score(slot: &mut Slot, cue: usize) {
    slot.set_length(PhraseLength::Steps(64));
    slot.set_step_rate(48);
    slot.steps = [Step::default(); 16];
    let mut play = |at, notes, gate_steps| *slot.step_mut(at) = Step { notes, gate_steps };
    if cue == 3 {
        for at in [2, 8, 13, 24, 27, 34, 40, 45, 50, 56] {
            let chord = if at % 16 == 8 {
                [51, 58, 62, 0]
            } else {
                [50, 53, 60, 65]
            };
            play(at, chord, if at == 56 { 3 } else { 1 });
        }
        return;
    }
    if cue == 5 {
        play(0, [50, 57, 65, 0], 24);
        play(21, [60, 0, 0, 0], 20);
        play(32, [51, 58, 0, 0], 19);
        return;
    }
    let pattern: &[u8] = match cue {
        0 => &[0, 0, 38, 38, 0, 0, 38, 0, 0, 45, 38, 0, 0, 0, 41, 39],
        1 => &[50, 0, 57, 0, 0, 51, 0],
        2 => &[38, 0, 0, 0, 0, 50, 0, 38, 0, 0, 0, 45, 0],
        4 => &[50, 0, 38, 0, 51, 0, 38, 45, 0, 38, 0, 57, 0, 38, 0],
        6 => &[0, 38, 0, 0, 0, 50, 38, 0, 0, 45, 0],
        7 => &[62, 0, 0, 0, 0, 0, 0, 0, 0, 63, 0, 0, 0, 0, 57, 0, 0, 0, 0],
        _ => unreachable!(),
    };
    for at in 0..60 {
        let pitch = pattern[at % pattern.len()];
        if pitch > 0 {
            play(at, [pitch, 0, 0, 0], if cue == 7 { 4 } else { 1 });
        }
    }
}

fn render(tables: Arc<Tables>, cue: usize) -> io::Result<Vec<f32>> {
    let ir = Convolver::new(&synthetic(1, 1.25)).map_err(io::Error::other)?;
    let mut studio = Studio::new(Box::new(ir));
    let slot = &mut studio.settings.synth_slots[0];
    slot.enabled = true;
    slot.select_factory_preset(RAW_START + cue);
    score(slot, cue);
    studio.settings.sanitize();

    let mut engine = Engine::new(tables, Devices::implemented(None));
    engine.frame.studio = Some(Box::new(studio));
    engine.set_tempo(BPM as u32 * 1000);
    engine.mixer_global(0, 100);
    for channel in 0..4 {
        engine.mixer_channel(channel, 0, u8::from(channel == 0));
    }
    engine.mixer_channel(0, 1, 120);
    engine.mixer_channel(0, 2, 64);
    engine.play();
    let mut samples = Vec::with_capacity(FRAMES * 2);
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    for start in (0..FRAMES).step_by(BLOCK) {
        // First two bars untouched. Open Timbre, Movement and Space over bar three.
        let rise = (4.0 * start as f32 / FRAMES as f32 - 2.0).clamp(0.0, 1.0);
        let slot = &mut engine.frame.studio.as_mut().unwrap().settings.synth_slots[0];
        slot.macros = [
            0.5 + 0.31 * rise,
            0.35 + 0.46 * rise,
            0.45,
            0.25 + 0.34 * rise,
        ];
        engine
            .frame
            .block(&mut left, &mut right)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        for i in 0..BLOCK.min(FRAMES - start) {
            let fade = ((FRAMES - start - i - 1) as f32 / (RATE as f32 * 0.18)).min(1.0);
            samples.extend([left[i] * fade, right[i] * fade]);
        }
    }
    Ok(samples)
}

fn main() -> io::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "AcidSynth-Raw-140.wav".into());
    let tables = Arc::new(Tables::new());
    let mut pcm = Vec::new();
    for (cue, target) in PREVIEW_RMS.into_iter().enumerate() {
        let samples = render(tables.clone(), cue)?;
        let name = PRESETS[RAW_START + cue].0;
        let peak = samples.iter().fold(0.0_f32, |p, x| p.max(x.abs()));
        let rms = (samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>()
            / samples.len() as f64)
            .sqrt() as f32;
        if !rms.is_finite() || rms < 0.0001 {
            return Err(io::Error::other(format!(
                "Silent or nonfinite output in {name}"
            )));
        }
        let gain = (target / rms).min(0.82 / peak);
        println!(
            "{:5.2}s  {name:16}  peak {peak:.4}  RMS {rms:.4}  preview gain {gain:.2}",
            (cue * FRAMES) as f64 / RATE as f64
        );
        pcm.extend(samples.iter().map(|s| (s * gain * 32767.0).round() as i16));
    }
    std::fs::write(path, wav_bytes(&pcm))
}
