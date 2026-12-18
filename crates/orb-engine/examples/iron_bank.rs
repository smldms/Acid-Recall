//! Export the exact IRON sources and a 137 BPM audition, in slot order.
//! cargo run --locked -p orb-engine --example iron_bank -- IRON-137
use orb_engine::studio::{audio_file::RATE, iron};
use std::{env, fs, io, path::Path};

fn mono(path: &Path, samples: &[i16]) -> io::Result<()> {
    let bytes = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(bytes as usize + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(bytes + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend_from_slice(&(RATE as u32).to_le_bytes());
    wav.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
    wav.extend_from_slice(b"\x02\0\x10\0data");
    wav.extend_from_slice(&bytes.to_le_bytes());
    wav.extend(samples.iter().flat_map(|x| x.to_le_bytes()));
    fs::write(path, wav)
}

fn main() -> io::Result<()> {
    let directory = env::args_os().nth(1).unwrap_or_else(|| "IRON-137".into());
    let root = Path::new(&directory);
    fs::create_dir_all(root)?;
    let frame = |step: usize| (step * RATE * 15 + 68) / 137;
    let mut demo = vec![0; frame(16 * iron::VOICES.len())];
    let banks = [iron::Bank::new(0), iron::Bank::new(1)];
    for (i, (machine, column, name)) in iron::VOICES.into_iter().enumerate() {
        let tr = [808, 909][machine];
        let sample = banks[machine].voice(column).expect("mapped voice");
        let path = root.join(format!("{:02}-TR{tr}-{name}.wav", i + 1));
        mono(&path, sample.audio())?;
        // A bar per sound, one full hit and two quieter strikes.
        for (step, gain) in [(0, 1.0), (6, 0.58), (11, 0.79)] {
            let start = frame(16 * i + step);
            for (dst, &x) in demo[start..].iter_mut().zip(sample.audio()) {
                *dst = (f64::from(x) * gain).round() as i16;
            }
        }
    }
    mono(&root.join("IRON-137-Audition.wav"), &demo)
}
