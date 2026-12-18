//! Six native 8-bar Atmos performances in D at 137 BPM. The optional second argument
//! exports individual stereo loops while the audition fades between patches.
//! cargo run -p orb-engine --release --example atmos_bank -- Atmos-137.wav loops/
use orb_engine::frame::{BLOCK, Devices, Engine, export::wav_bytes};
use orb_engine::studio::Studio;
use orb_engine::studio::acid_presets::{ATMOS_START, PRESETS};
use orb_engine::studio::acid_synth::{PhraseLength, Slot, Step};
use orb_engine::studio::audio_file::RATE;
use orb_engine::studio::convolution::{Convolver, synthetic};
use orb_engine::tables::Tables;
use std::{fs, io, path::PathBuf, sync::Arc};

const BPM: usize = 137;
const FRAMES: usize = (RATE * 240 * 8 + BPM / 2) / BPM;
const TAIL: usize = FRAMES / 2;
const PREVIEW_RMS: [f32; 6] = [0.112, 0.110, 0.105, 0.095, 0.106, 0.113];

fn score(slot: &mut Slot, cue: usize) {
    // Leave the second eight bars empty for the releases and hall response.
    slot.set_length(PhraseLength::Bars(16));
    slot.set_step_rate(48);
    slot.steps = [Step::default(); 16];
    let mut play = |at, notes, gate_steps| *slot.step_mut(at) = Step { notes, gate_steps };
    match cue {
        0 => {
            play(0, [50, 57, 60, 65], 33);
            play(32, [50, 57, 62, 69], 30);
            play(62, [50, 58, 62, 65], 34);
            play(96, [50, 55, 60, 67], 32);
        }
        1 => {
            play(0, [50, 57, 0, 0], 63);
            play(10, [60, 65, 0, 0], 22);
            play(38, [62, 69, 0, 0], 24);
            play(64, [50, 55, 62, 0], 58);
            play(77, [70, 0, 0, 0], 18);
            play(98, [65, 69, 0, 0], 28);
        }
        2 => {
            play(0, [50, 57, 65, 0], 47);
            play(28, [72, 0, 0, 0], 34);
            play(46, [50, 58, 62, 0], 34);
            play(78, [50, 55, 62, 70], 21);
            play(98, [50, 57, 65, 69], 30);
        }
        3 => {
            play(0, [57, 62, 65, 0], 44);
            play(17, [72, 0, 0, 0], 27);
            play(42, [58, 62, 67, 0], 44);
            play(67, [74, 0, 0, 0], 26);
            play(86, [57, 62, 69, 0], 41);
            play(106, [65, 0, 0, 0], 22);
        }
        4 => {
            play(0, [50, 57, 62, 0], 29);
            play(30, [50, 57, 65, 0], 18);
            play(48, [50, 55, 60, 0], 23);
            play(72, [50, 58, 65, 0], 23);
            play(96, [50, 57, 62, 69], 31);
        }
        5 => {
            play(0, [50, 57, 62, 0], 128);
            play(16, [65, 0, 0, 0], 59);
            play(44, [72, 0, 0, 0], 52);
            play(82, [67, 0, 0, 0], 43);
            play(103, [69, 0, 0, 0], 22);
        }
        _ => unreachable!(),
    }
}

fn render(tables: Arc<Tables>, cue: usize) -> io::Result<Vec<f32>> {
    let ir = Convolver::new(&synthetic(1, 1.65)).map_err(io::Error::other)?;
    let mut studio = Studio::new(Box::new(ir));
    let slot = &mut studio.settings.synth_slots[0];
    slot.enabled = true;
    slot.select_factory_preset(ATMOS_START + cue);
    score(slot, cue);
    studio.settings.sends[0] = 0.18;
    studio.settings.return_gain = 0.34;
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
    let mut samples = vec![0.0; FRAMES * 2];
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    for start in (0..FRAMES + TAIL).step_by(BLOCK) {
        let phase = start.min(FRAMES) as f32 / FRAMES as f32;
        let rise = (std::f32::consts::PI * phase).sin().powi(2);
        let slot = &mut engine.frame.studio.as_mut().unwrap().settings.synth_slots[0];
        slot.macros = [
            0.42 + 0.25 * rise,
            0.44 + 0.29 * rise,
            0.77,
            0.39 + 0.19 * rise,
        ];
        engine
            .frame
            .block(&mut left, &mut right)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        for i in 0..BLOCK.min(FRAMES + TAIL - start) {
            // Fold the hall and the natural release onto bar one, keeping the downbeat fixed.
            let frame = start + i;
            let fade = ((FRAMES + TAIL - 1 - frame) as f32 / RATE as f32).min(1.0);
            let at = 2 * (frame % FRAMES);
            samples[at] += left[i] * fade;
            samples[at + 1] += right[i] * fade;
        }
    }
    Ok(samples)
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().unwrap_or_else(|| "AcidSynth-Atmos-137.wav".into());
    let loops = args.next().map(PathBuf::from);
    if let Some(dir) = &loops {
        fs::create_dir_all(dir)?;
    }
    let tables = Arc::new(Tables::new());
    let mut preview = Vec::new();
    for (cue, target) in PREVIEW_RMS.into_iter().enumerate() {
        let samples = render(tables.clone(), cue)?;
        let name = PRESETS[ATMOS_START + cue].0.trim_start_matches("Atmos / ");
        let peak = samples.iter().fold(0.0_f32, |p, x| p.max(x.abs()));
        let rms = (samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>()
            / samples.len() as f64)
            .sqrt() as f32;
        if !rms.is_finite() || rms < 0.0001 {
            return Err(io::Error::other(format!("Silent or nonfinite output in {name}")));
        }
        let gain = (target / rms).min(0.64 / peak);
        println!(
            "{:5.2}s  {name:8}  peak {peak:.4}  RMS {rms:.4}  preview gain {gain:.2}",
            (cue * FRAMES) as f64 / RATE as f64
        );
        let mut pcm = Vec::with_capacity(samples.len());
        for (i, sample) in samples.into_iter().enumerate() {
            let frame = i / 2;
            let fade = (frame.min(FRAMES - 1 - frame) as f32 / (0.25 * RATE as f32)).min(1.0);
            let value = sample * gain * 32767.0;
            pcm.push(value.round() as i16);
            preview.push((value * fade).round() as i16);
        }
        if let Some(dir) = &loops {
            let file = format!("{:02}-{name}-Dm-{BPM}.wav", cue + 1);
            fs::write(dir.join(file), wav_bytes(&pcm))?;
        }
    }
    fs::write(path, wav_bytes(&preview))
}
