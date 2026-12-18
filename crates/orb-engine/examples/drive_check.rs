//! Render four passes of a two-bar 303 phrase at 137 BPM. All takes share
//! one fader setting and one filter sweep. No normalisation or final compression.
use orb_engine::frame::{Devices, Engine, export::wav_bytes};
use orb_engine::song::Device;
use orb_engine::studio::{Studio, convolution::Convolver};
use orb_engine::tables::Tables;
use std::sync::Arc;

const FRAMES: usize = (2 * 240 * 44_100 + 68) / 137;

fn take(tables: Arc<Tables>, model: u8, amount: u8, shape: u8) -> Vec<i16> {
    let mut engine = Engine::new(tables, Devices::implemented(None));
    let mut studio = Studio::new(Box::new(Convolver::new(&[[0.0; 2]]).unwrap()));
    studio.settings.drive_model = model;
    engine.frame.studio = Some(Box::new(studio));
    engine.set_tempo(137_000);
    engine.mixer_global(0, 100);
    for channel in 0..4 {
        engine.mixer_channel(channel, 0, u8::from(channel == 0));
    }
    engine.mixer_channel(0, 1, 103);
    engine.mixer_channel(0, 4, u8::from(amount > 0));
    for (param, value) in [(0, 1), (1, amount), (2, shape)] {
        engine.device_param(Device::Distortion, param, value);
    }
    for (param, value) in [(2, 64), (3, 30), (4, 84), (5, 64), (6, 48), (7, 91), (8, 0)] {
        engine.device_param(Device::Tb303_1, param, value);
    }
    let pattern = engine.frame.devices.channels[0].patterns_mut().unwrap();
    pattern[1] = 16;
    for (i, note) in [2, 0, 2, 2, 0, 5, 9, 2, 2, 0, 0, 2, 0, 5, 2, 9]
        .into_iter()
        .enumerate()
    {
        let slide = u8::from(matches!(i, 2 | 5 | 7 | 10 | 14));
        let accent = u8::from(matches!(i, 0 | 6 | 11 | 13));
        let rest = u8::from(matches!(i, 1 | 4 | 9 | 12 | 15));
        pattern[2 + 6 * i..8 + 6 * i].copy_from_slice(&[
            note,
            slide,
            accent,
            u8::from(i == 13),
            u8::from(i == 0),
            rest,
        ]);
    }
    engine.play();
    let mut pcm = vec![0; 2 * FRAMES];
    for (i, block) in pcm.chunks_mut(2 * 512).enumerate() {
        let phase = i as f32 * 512.0 / FRAMES as f32;
        let cutoff = 30.0 + 49.0 * (std::f32::consts::PI * phase).sin().powi(2);
        engine.device_param(Device::Tb303_1, 3, cutoff as u8);
        engine.render(block, block.len() / 2);
    }
    for i in 0..256 {
        let at = pcm.len() - 1 - i;
        pcm[at] = (f32::from(pcm[at]) * (i / 2) as f32 / 128.0).round() as i16;
    }
    pcm
}

fn main() -> std::io::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "Drive-137.wav".into());
    let tables = Arc::new(Tables::new());
    let mut out = Vec::new();
    for (label, model, amount) in [
        ("DRY", 0, 0),
        ("SOFT", 0, 92),
        ("PLUS", 1, 92),
        ("RAT", 2, 92),
    ] {
        let pcm = take(tables.clone(), model, amount, 64);
        let rms = (pcm
            .iter()
            .map(|&v| (f64::from(v) / 32768.).powi(2))
            .sum::<f64>()
            / pcm.len() as f64)
            .sqrt();
        let peak = pcm.iter().map(|v| v.unsigned_abs()).max().unwrap();
        println!(
            "{label} RMS {:.2} dBFS, peak {:.2} dBFS",
            20. * rms.log10(),
            20. * (f64::from(peak) / 32768.).log10()
        );
        assert!(rms > 0.0001 && peak < 32767);
        out.extend_from_slice(&pcm);
    }
    std::fs::write(path, wav_bytes(&out))
}
