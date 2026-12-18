//! Industrial witnesses. Pass --review DIR for the 54 eight-bar takes and level sheet.
//! All 909 hits use the same synthesized source, played through the native 909 channel.
use orb_engine::frame::{BLOCK, Devices, Engine};
use orb_engine::samples::{COUNT, Sample, SampleSet};
use orb_engine::song::Device;
use orb_engine::studio::Studio;
use orb_engine::studio::acid_presets::{INDUSTRIAL_START, PRESETS};
use orb_engine::studio::acid_synth::{PhraseLength, Slot, Step};
use orb_engine::studio::convolution::{Convolver, synthetic};
use orb_engine::tables::Tables;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;

const RATE: usize = 44_100;
const CUES: [&str; 6] = [
    "PISTON",
    "COLD-STEEL",
    "SIREN",
    "CONCRETE",
    "FURNACE",
    "RATCHET",
];

fn score(slot: &mut Slot, cue: usize) {
    slot.length = PhraseLength::Steps(128);
    slot.step_ticks = 48;
    slot.steps = [Step::default(); 16];
    for bar in 0..8 {
        let n = bar * 16;
        let root = [38, 38, 41, 38, 38, 38, 36, 41][bar];
        let mut step = |at, notes, gate_steps| *slot.step_mut(n + at) = Step { notes, gate_steps };
        match cue {
            0 => {
                for i in [2, 6, 10, 14] {
                    step(i, [root, 0, 0, 0], 2);
                }
            }
            1 => {
                for i in [0, 5, 11] {
                    step(i, [root + 19, 0, 0, 0], 2);
                }
            }
            2 => {
                for (i, p) in [(0, 24), (5, 31), (8, 36), (14, 27)] {
                    step(i, [root + p, 0, 0, 0], 5);
                }
            }
            3 => {
                for i in [2, 10, 13] {
                    step(i, [root + 12, root + 15, root + 19, root + 26], 2);
                }
            }
            4 => {
                if bar % 4 == 0 {
                    step(0, [root + 12, root + 19, root + 24, 0], 64);
                }
            }
            _ => {
                for i in 0..16 {
                    step(i, [root + if i % 3 == 0 { 24 } else { 19 }, 0, 0, 0], 1);
                }
            }
        }
    }
}

fn kit() -> Arc<SampleSet> {
    let kick: Vec<_> = (0..RATE / 2)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let phase = std::f32::consts::TAU * (51.0 * t + 2.7 * (1.0 - (-74.0 * t).exp()));
            (29000.0 * (1.8 * phase.sin()).tanh() * (-9.0 * t).exp()) as i16
        })
        .collect();
    let mut samples = vec![Arc::new(Sample::from_audio(&[0; 128])); COUNT];
    samples[25..29].fill(Arc::new(Sample::from_audio(&kick)));
    Arc::new(SampleSet::from_shared(samples))
}

fn rhythm(engine: &mut Engine) {
    let mut beat = [0; 194];
    beat[1] = 16;
    for i in [0, 4, 8, 12] {
        beat[2 + 12 * i + 1] = 2;
    }
    engine.pattern(Device::Tr909, 0, &beat);
    let mut acid = [0; 98];
    acid[1] = 16;
    for i in 0..16 {
        let pitch = [2, 2, 9, 5][i / 4];
        acid[2 + i * 6..8 + i * 6].copy_from_slice(&[
            pitch,
            u8::from(i % 8 == 3),
            u8::from(i % 4 == 0),
            0,
            0,
            u8::from(i % 4 == 2),
        ]);
    }
    engine.pattern(Device::Tb303_2, 0, &acid);
    engine.device_param(Device::Tb303_2, 3, 78);
    engine.device_param(Device::Tb303_2, 4, 83);
}

fn render(
    tables: Arc<Tables>,
    cue: usize,
    bpm: u32,
    take: usize,
    bars: usize,
) -> io::Result<(Vec<f32>, f32, f64, f32)> {
    let convolution = Convolver::new(&synthetic(1, 1.25)).map_err(io::Error::other)?;
    let mut studio = Studio::new(Box::new(convolution));
    studio.settings.enabled = take != 0;
    studio.settings.rumble.enabled = take == 2;
    let slot = &mut studio.settings.synth_slots[0];
    slot.enabled = true;
    slot.select_factory_preset(INDUSTRIAL_START + cue);
    score(slot, cue);
    studio.settings.sanitize();
    let mut engine = Engine::new(tables, Devices::implemented(Some(kit())));
    engine.frame.studio = Some(Box::new(studio));
    engine.set_tempo(bpm * 1000);
    engine.mixer_global(0, 100);
    for row in 0..4 {
        engine.mixer_channel(
            row,
            0,
            u8::from(row == 0 || (take > 0 && (row == 1 || row == 3))),
        );
        engine.mixer_channel(row, 1, [120, 47, 0, 59][row as usize]);
        engine.mixer_channel(row, 2, 64);
    }
    if take > 0 {
        rhythm(&mut engine);
    }
    engine.play();
    let frames = RATE * 240 * bars / bpm as usize;
    let mut samples = Vec::with_capacity(frames * 2);
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    for start in (0..frames).step_by(BLOCK) {
        engine
            .frame
            .block(&mut left, &mut right)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        for i in 0..BLOCK.min(frames - start) {
            let fade = ((frames - 1 - start - i) as f32 / (RATE as f32 * 0.12)).min(1.0);
            samples.extend([left[i] * fade, right[i] * fade]);
        }
    }
    let peak = samples.iter().fold(0.0_f32, |max, s| max.max(s.abs()));
    let rms =
        (samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / samples.len() as f64).sqrt();
    if !rms.is_finite() || rms < 0.0001 {
        return Err(io::Error::other(format!(
            "Silent or nonfinite output in {}",
            PRESETS[INDUSTRIAL_START + cue].0
        )));
    }
    let gain = (0.11 / rms as f32).min(0.84 / peak);
    for s in &mut samples {
        *s *= gain;
    }
    Ok((samples, peak, rms, gain))
}

fn pcm(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|s| (s * 32767.0).round() as i16)
        .collect()
}

fn review(dir: &Path, tables: &Arc<Tables>) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut sheet = File::create(dir.join("levels.csv"))?;
    writeln!(
        sheet,
        "file,raw_peak,raw_rms,gain,output_peak,output_rms,impact,identity,clarity,macros"
    )?;
    for bpm in [135, 150, 160] {
        for (cue, name) in CUES.iter().enumerate() {
            for (take, kind) in ["dry", "mix", "rumble"].iter().enumerate() {
                let (samples, peak, rms, gain) = render(tables.clone(), cue, bpm, take, 8)?;
                let file = format!("{bpm}-{name}-{kind}.wav");
                write_wav(&dir.join(&file), &pcm(&samples))?;
                writeln!(
                    sheet,
                    "{file},{peak:.6},{rms:.6},{gain:.6},{:.6},{:.6},,,,",
                    peak * gain,
                    rms * f64::from(gain)
                )?;
            }
        }
    }
    Ok(())
}

fn write_wav(path: &Path, samples: &[i16]) -> io::Result<()> {
    let bytes = (samples.len() * 2) as u32;
    let mut out = BufWriter::new(File::create(path)?);
    out.write_all(b"RIFF")?;
    out.write_all(&(bytes + 36).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16_u32.to_le_bytes())?;
    out.write_all(&1_u16.to_le_bytes())?;
    out.write_all(&2_u16.to_le_bytes())?;
    out.write_all(&(RATE as u32).to_le_bytes())?;
    out.write_all(&(4 * RATE as u32).to_le_bytes())?;
    out.write_all(&4_u16.to_le_bytes())?;
    out.write_all(&16_u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&bytes.to_le_bytes())?;
    for sample in samples {
        out.write_all(&sample.to_le_bytes())?;
    }
    out.flush()
}

fn main() -> io::Result<()> {
    let tables = Arc::new(Tables::new());
    let mut args = std::env::args_os().skip(1);
    let path = args
        .next()
        .unwrap_or_else(|| "AcidSynth-Soundcheck.wav".into());
    if path == "--review" {
        return review(
            Path::new(
                &args
                    .next()
                    .ok_or_else(|| io::Error::other("Expected review directory"))?,
            ),
            &tables,
        );
    }
    let mut samples = Vec::new();
    for (cue, name) in CUES.iter().enumerate() {
        let (output, peak, rms, gain) = render(tables.clone(), cue, 150, 0, 5)?;
        println!(
            "{:02}s  {}  peak {:.3}, RMS {:.3}",
            cue * 8,
            name,
            peak * gain,
            rms * f64::from(gain)
        );
        samples.extend(pcm(&output));
    }
    write_wav(Path::new(&path), &samples)
}
