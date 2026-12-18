//! Play the same D minor phrase through all eight Alloy patches. No external
//! reverb, rhythm track, processing or automation. Only the listening gains vary.
//! cargo run --locked --release -p orb-engine --example alloy_bank -- Alloy-137.wav
use orb_engine::frame::{BLOCK, Devices, Engine, export::wav_bytes};
use orb_engine::studio::Studio;
use orb_engine::studio::acid_presets::{ALLOY_START, PRESETS};
use orb_engine::studio::acid_synth::{PhraseLength, Step};
use orb_engine::studio::audio_file::RATE;
use orb_engine::studio::convolution::{Convolver, synthetic};
use orb_engine::tables::Tables;
use std::{fs, io, sync::Arc};

const BPM: usize = 137;
const FRAMES: usize = (RATE * 240 * 4 + BPM / 2) / BPM;
// Approximately -18 LUFS for each excerpt, measured over the same four bars.
const PREVIEW_RMS: [f32; 8] = [0.097, 0.076, 0.0925, 0.0885, 0.0895, 0.0795, 0.0795, 0.0905];

fn render(tables: Arc<Tables>, cue: usize) -> io::Result<Vec<f32>> {
    let ir = Convolver::new(&synthetic(1, 0.1)).map_err(io::Error::other)?;
    let mut studio = Studio::new(Box::new(ir));
    let slot = &mut studio.settings.synth_slots[0];
    slot.enabled = true;
    slot.select_factory_preset(ALLOY_START + cue);
    slot.set_length(PhraseLength::Bars(4));
    slot.set_step_rate(48);
    slot.steps = [Step::default(); 16];
    *slot.step_mut(0) = Step {
        notes: [50, 57, 60, 65],
        gate_steps: 30,
    };
    *slot.step_mut(32) = Step {
        notes: [50, 55, 57, 62],
        gate_steps: 14,
    };
    *slot.step_mut(48) = Step {
        notes: [50, 53, 57, 60],
        gate_steps: 11,
    };
    studio.settings.return_gain = 0.0;
    studio.settings.sanitize();

    let mut engine = Engine::new(tables, Devices::implemented(None));
    engine.frame.studio = Some(Box::new(studio));
    engine.set_tempo(BPM as u32 * 1000);
    engine.mixer_global(0, 100);
    for channel in 0..4 {
        engine.mixer_channel(channel, 0, u8::from(channel == 0));
    }
    engine.mixer_channel(0, 1, 110);
    engine.mixer_channel(0, 2, 64);
    engine.play();
    let mut samples = Vec::with_capacity(FRAMES * 2);
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    for start in (0..FRAMES).step_by(BLOCK) {
        engine
            .frame
            .block(&mut left, &mut right)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        for i in 0..BLOCK.min(FRAMES - start) {
            samples.extend([left[i], right[i]]);
        }
    }
    Ok(samples)
}

fn main() -> io::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "AcidSynth-Alloy-137.wav".into());
    let tables = Arc::new(Tables::new());
    let mut preview = Vec::new();
    for (cue, target) in PREVIEW_RMS.into_iter().enumerate() {
        let samples = render(tables.clone(), cue)?;
        let name = PRESETS[ALLOY_START + cue].0.trim_start_matches("Alloy / ");
        let peak = samples.iter().fold(0.0_f32, |p, x| p.max(x.abs()));
        let rms = (samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>()
            / samples.len() as f64)
            .sqrt() as f32;
        if !rms.is_finite() || rms < 0.0001 || peak >= 1.0 {
            return Err(io::Error::other(format!(
                "Silent, clipped or nonfinite output in {name}"
            )));
        }
        let gain = (target / rms).min(0.72 / peak);
        println!(
            "{:5.2}s  {name:10}  peak {peak:.4}  RMS {rms:.4}  preview gain {gain:.2}",
            (cue * FRAMES) as f64 / RATE as f64
        );
        for (i, sample) in samples.into_iter().enumerate() {
            let frame = i / 2;
            let fade = ((FRAMES - 1 - frame) as f32 / (0.25 * RATE as f32)).min(1.0);
            preview.push((sample * gain * fade * 32767.0).round() as i16);
        }
    }
    fs::write(path, wav_bytes(&preview))
}
