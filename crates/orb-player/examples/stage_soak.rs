//! Unpaced offline rehearsal. No device, GUI or physical MIDI latency is represented.
//! cargo run --release --locked -p orb-player --example stage_soak -- 7200 48000 256
//! Optional fourth argument writes the first 65 measures to a new 16-bit stereo WAV.
//! This exercises the player transaction and performance bus directly, independently
//! of the GUI, MIDI hardware, pad arm gestures and the UI's scene interpolation.

use orb_engine::{
    song::Device,
    studio::{
        Settings, Studio,
        acid_presets::INDUSTRIAL_START,
        acid_synth::Step,
        audio_file::Wave,
        convolution::{Convolver, synthetic},
    },
    tables::Tables,
};
use orb_player::{Command, Player, output::Output};
use std::{error::Error, sync::Arc, time::Instant};

fn pattern(device: Device, variant: usize) -> Command {
    let melodic = matches!(device, Device::Tb303_1 | Device::Tb303_2);
    let stride = if melodic { 6 } else { 12 };
    let mut bytes = vec![0; 2 + 16 * stride];
    bytes[1] = 16;
    for (n, s) in bytes[2..].chunks_exact_mut(stride).enumerate() {
        let i = (n + variant) % 16;
        if melodic {
            s[0] = [2, 5, 9, 7][i / 4];
            s[1] = u8::from(i % 8 == 3);
            s[2] = u8::from(i % 4 == 0);
            s[5] = u8::from(i % 4 == 2);
        } else if device == Device::Tr909 {
            s[1] = 2 * u8::from(n % 4 == 0);
            s[2] = 2 * u8::from(i % 8 == 4);
        } else {
            s[10] = u8::from(i % 4 == 2);
            s[4] = u8::from(i % 7 == 1);
        }
    }
    Command::Pattern {
        device,
        pattern: 0,
        bytes: bytes.into_boxed_slice(),
    }
}

fn scene(s: &Settings, n: usize) -> Vec<Command> {
    let mut settings = Box::new(s.clone());
    let pos = n % 64;
    let amount = if pos < 16 {
        0.0
    } else if (32..48).contains(&pos) {
        (pos - 32) as f32 / 16.0
    } else {
        1.0
    };
    for (k, slot) in settings.synth_slots.iter_mut().enumerate() {
        slot.select_factory_preset(
            INDUSTRIAL_START
                + if k == 0 {
                    1
                } else if pos < 16 {
                    3
                } else {
                    4
                },
        );
        slot.macros[0] = 0.22 + 0.38 * amount;
        slot.macros[3] = 0.12 + 0.22 * amount;
    }
    settings.rumble.values[3] = 0.38 + amount * 0.32;
    vec![
        Command::StudioSettings(settings),
        pattern(Device::Tb303_1, 0),
        pattern(Device::Tb303_2, 3),
        pattern(Device::Tr808, usize::from(pos >= 16) * 3),
        pattern(Device::Tr909, 0),
        Command::MixerChannel {
            channel: 2,
            field: 0,
            value: u8::from(!(16..32).contains(&pos)),
        },
        Command::MixerChannel {
            channel: 3,
            field: 0,
            value: u8::from(pos < 56),
        },
        Command::DeviceParam {
            device: Device::Tb303_1,
            ctrl: 3,
            value: 42 + (amount * 52.0) as u8,
        },
    ]
}

fn write_take(path: std::ffi::OsString, rate: u32, pcm: &[i16]) -> std::io::Result<()> {
    use std::io::{BufWriter, Write};
    let mut w = BufWriter::new(std::fs::File::create_new(path)?);
    let bytes = (pcm.len() * 2) as u32;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + bytes).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16_u32.to_le_bytes())?;
    w.write_all(&1_u16.to_le_bytes())?;
    w.write_all(&2_u16.to_le_bytes())?;
    w.write_all(&rate.to_le_bytes())?;
    w.write_all(&(rate * 4).to_le_bytes())?;
    w.write_all(&4_u16.to_le_bytes())?;
    w.write_all(&16_u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&bytes.to_le_bytes())?;
    for v in pcm {
        w.write_all(&v.to_le_bytes())?;
    }
    w.flush()
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seconds = args
        .next()
        .unwrap_or_else(|| "120".into())
        .parse::<usize>()?;
    let rate = args
        .next()
        .unwrap_or_else(|| "48000".into())
        .parse::<u32>()?;
    let frames = args
        .next()
        .unwrap_or_else(|| "256".into())
        .parse::<usize>()?;
    assert!(
        (1..=86400).contains(&seconds)
            && matches!(rate, 44100 | 48000)
            && matches!(frames, 128 | 256 | 512)
    );
    let mut studio = Box::new(Studio::new(Box::new(Convolver::new(&synthetic(1, 1.25))?)));
    studio.settings.rumble.enabled = true;
    studio.settings.rumble.source = 1;
    studio.settings.rumble.sync = true;
    for (k, slot) in studio.settings.synth_slots.iter_mut().enumerate() {
        slot.enabled = true;
        slot.sequence_enabled = true;
        slot.tb_enabled = Some(true);
        slot.steps = [Step::default(); 16];
        for i in [0, 5, 9, 13] {
            let p = 48 + k as u8 * 12;
            slot.steps[i] = Step {
                notes: [p, p + 3, p + 7, p + 12],
                gate_steps: 3,
            };
        }
    }
    studio.settings.lanes[0].steps[5] = 100;
    let frames_wave = (0..4400)
        .map(|i| {
            let p = i as f32 / 4400.0;
            [0.09 * (p * 500.0).sin() * (1.0 - p); 2]
        })
        .collect();
    studio.sampler.replace(
        0,
        Some(Box::new(Wave {
            frames: frames_wave,
        })),
    );
    studio.settings.sanitize();
    let settings = studio.settings.clone();
    let (mut player, audio) = Player::new(
        Arc::new(Tables::new()),
        Some(rbm::standard::builtin_samples()),
    );
    let mut output = Output::new(audio, 2, rate)?;
    let mut send = |command| assert!(player.send(command).is_ok());
    send(Command::SongMode(false));
    send(Command::Tempo(150_000));
    // Keep additional headroom for the unattended long soak. The optional
    // recorded take uses the live mix at the native master reference level.
    let output_path = std::env::args_os().nth(4);
    let (master, levels) = if output_path.is_some() {
        (100, [70, 67, 74, 94])
    } else {
        (79, [51, 48, 50, 73])
    };
    send(Command::Master(master));
    send(Command::Studio(studio));
    for channel in 0..4 {
        for (field, value) in [1, levels[channel as usize], 64].into_iter().enumerate() {
            send(Command::MixerChannel {
                channel,
                field: field as u8,
                value,
            });
        }
    }
    for cmd in scene(&settings, 0) {
        send(cmd);
    }
    send(Command::Play);
    let mut signal = vec![0.0f32; frames * 2];
    let (mut peak, mut sum, mut bad, mut clips) = (0.0f32, 0.0f64, 0_u64, 0_u64);
    let mut activity = [0.0f32; 8];
    let mut next = 1;
    let callbacks = (seconds * rate as usize).div_ceil(frames);
    let mut silent = 0usize;
    let mut longest = 0;
    let mut max_drift = 0.0f64;
    let mut missed = 0;

    let record_frames = if output_path.is_some() {
        seconds.min(104) * rate as usize
    } else {
        0
    };
    let mut recording = Vec::with_capacity(record_frames * 2);
    let start = Instant::now();
    for i in 0..callbacks {
        let tick = player.scene_tick() as usize;
        if tick + 192 >= next * 768 {
            assert!(player.schedule_scene((next * 768) as u64, scene(&settings, next)));
            next += 1;
        }
        let bar = tick / 768 % 64;
        let pads = match bar {
            48..=55 => (1 << 10) | (1 << (bar % 4)),
            56..=61 => (1 << 11) | (1 << (4 + bar % 4)) | (1 << (12 + bar % 3)),
            _ => 0,
        };
        player.performance_pads(pads, if bar == 48 { 0.3 } else { 0.0 });
        output.fill(&mut signal);
        // Avoid filesystem work in fill or the timed part of the driver.
        if recording.len() < record_frames * 2 {
            let count = signal.len().min(record_frames * 2 - recording.len());
            for &v in &signal[..count] {
                let left = record_frames - recording.len() / 2 - 1;
                let fade = (left as f32 / (0.008 * rate as f32)).min(1.0);
                recording.push((v * 32767.0 * fade).round() as i16);
            }
        }
        let mut block_peak = 0.0f32;
        for &v in &signal {
            bad += u64::from(!v.is_finite());
            clips += u64::from(v.abs() >= 1.0);
            block_peak = block_peak.max(v.abs());
            sum += f64::from(v) * f64::from(v);
        }
        peak = peak.max(block_peak);
        silent = if block_peak < 1e-6 {
            silent + frames
        } else {
            0
        };
        longest = longest.max(silent);
        let now = player.scene_tick() as usize;
        let s = player.snapshot();
        if tick / 768 != now / 768 && s.mixer.channels[3].enabled != u8::from(now / 768 % 64 < 56) {
            missed += 1;
        }
        for (v, meter) in activity.iter_mut().zip(s.studio_meters) {
            *v = v.max(meter.peak);
        }
        let expected = s.frames as f64 * 480.0 / 44100.0;
        max_drift = max_drift.max((now as f64 - expected).abs());
        if (i + 1) % (rate as usize * 600 / frames) == 0 {
            eprintln!(
                "{} s rendered, {:.1} s elapsed",
                (i + 1) * frames / rate as usize,
                start.elapsed().as_secs_f32()
            );
        }
    }
    let (load, p99, late) = player.audio_metrics();
    let s = player.snapshot();
    let rms = (sum / (callbacks * frames * 2) as f64).sqrt();
    println!(
        "offline seconds={seconds} output_hz={rate} frames={frames} callbacks={callbacks} elapsed_s={:.2} scheduled={} p99_upper_pct={p99:.2} max_pct={load:.2} over_budget={late}",
        start.elapsed().as_secs_f64(),
        next - 1
    );
    println!(
        "peak={peak:.5} rms={rms:.5} clips={clips} nonfinite={bad} longest_quiet_frames={longest} tempo={} playing={} faults={} output_errors={} max_tick_error={max_drift:.4} missed_mute_edges={missed} meters={activity:?}",
        s.tempo, s.playing, s.faulted_calls, s.output_errors
    );
    assert!(s.playing && s.tempo == 150_000 && s.faulted_calls == 0 && s.output_errors == 0);
    assert!(rms > 0.0001 && bad == 0 && missed == 0 && max_drift < 1.01);
    if let Some(path) = output_path {
        write_take(path, rate, &recording)?;
    }
    Ok(())
}
