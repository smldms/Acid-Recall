//! Deterministic phrase generation and Standard MIDI File export, off the audio thread.
#[path = "../../../crates/orb-ui/src/generator/rhythms.rs"]
mod rhythms;

pub const PPQ: u32 = 960;
pub const STEP: u32 = PPQ / 4;
pub const SCALES: [(&str, &[u8]); 5] = [
    ("Minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("Pentatonic", &[0, 3, 5, 7, 10]),
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DrumStyle {
    Techno,
    Idm,
    Break,
}

#[derive(Clone)]
pub struct Options {
    pub steps: u8,
    pub root: u8,
    pub scale: usize,
    pub density: u8,
    pub accents: u8,
    pub slides: u8,
    pub variation: u8,
    pub drum_density: u8,
    pub drum_style: DrumStyle,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            steps: 16,
            root: 2,
            scale: 0,
            density: 72,
            accents: 35,
            slides: 28,
            variation: 35,
            drum_density: 48,
            drum_style: DrumStyle::Techno,
        }
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut n = self.0;
        n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        n ^ (n >> 31)
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: u8) -> bool {
        self.pick(100) < usize::from(percent.min(100))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub start: u32,
    pub end: u32,
    pub pitch: u8,
    pub velocity: u8,
}

pub fn generate(o: &Options, machine: usize, seed: u64) -> Vec<Note> {
    let length = o.steps.clamp(1, 64);
    if machine >= 2 {
        let bytes = rhythms::pattern(o, machine == 2, length, seed);
        let map = if machine == 2 {
            [0, 36, 38, 41, 45, 48, 37, 39, 56, 49, 46, 42]
        } else {
            [0, 36, 38, 41, 45, 48, 37, 39, 42, 46, 49, 51]
        };
        let mut notes = Vec::new();
        for s in 0..usize::from(length) {
            let row = &bytes[2 + s * 12..14 + s * 12];
            for voice in 1..12 {
                if row[voice] == 0 {
                    continue;
                }
                let start = s as u32 * STEP;
                let accented = row[0] != 0 || row[voice] == 2;
                notes.push(Note {
                    start,
                    end: start + 80,
                    pitch: map[voice],
                    velocity: if accented { 112 } else { 80 },
                });
                if machine == 3 && row[voice] == 3 {
                    notes.push(Note {
                        start: start + 40,
                        end: start + 100,
                        pitch: map[voice],
                        velocity: 72,
                    });
                    let at = notes.len() - 2;
                    notes[at].end = start + 32;
                }
            }
        }
        return notes;
    }
    let mut rng = Rng(seed);
    let scale = SCALES[o.scale.min(4)].1;
    let motif = [
        0,
        rng.pick(scale.len()),
        rng.pick(scale.len()),
        rng.pick(scale.len()),
    ];
    let mut notes = Vec::new();
    for s in 0..u32::from(length) {
        if o.density == 0 || (s != 0 && !rng.chance(o.density)) {
            continue;
        }
        let degree = if s % 16 == 0 {
            0
        } else if rng.chance(o.variation) {
            rng.pick(scale.len())
        } else {
            motif[s as usize % 4]
        };
        let pitch = 36 + o.root % 12 + scale[degree] + if rng.chance(12) { 12 } else { 0 };
        notes.push(Note {
            start: s * STEP,
            end: s * STEP + STEP * 3 / 4,
            pitch,
            velocity: if rng.chance(o.accents) { 112 } else { 80 },
        });
    }
    for i in 0..notes.len().saturating_sub(1) {
        if notes[i + 1].start == notes[i].start + STEP
            && notes[i + 1].pitch != notes[i].pitch
            && rng.chance(o.slides)
        {
            // Overlap triggers the plug-in's legato/slide; never overlap the same MIDI key.
            notes[i].end = notes[i + 1].start + 20;
        }
    }
    notes
}

fn vlq(mut n: u32, out: &mut Vec<u8>) {
    let mut bytes = [0u8; 4];
    let mut i = 3;
    bytes[i] = (n & 127) as u8;
    while {
        n >>= 7;
        n != 0
    } {
        i -= 1;
        bytes[i] = (n & 127) as u8 | 128;
    }
    out.extend_from_slice(&bytes[i..]);
}

pub fn midi(notes: &[Note], steps: u8) -> Vec<u8> {
    let end = u32::from(steps.clamp(1, 64)) * STEP;
    let mut events = Vec::new();
    for note in notes {
        events.push((note.start, 1u8, [0x90, note.pitch, note.velocity]));
        events.push((note.end.min(end), 0u8, [0x80, note.pitch, 0]));
    }
    events.sort_by_key(|e| (e.0, e.1));
    let mut track = vec![0, 0xff, 0x58, 4, 4, 2, 24, 8];
    let mut previous = 0;
    for (tick, _, event) in events {
        vlq(tick - previous, &mut track);
        track.extend_from_slice(&event);
        previous = tick;
    }
    vlq(end - previous, &mut track);
    track.extend_from_slice(&[0xff, 0x2f, 0]);
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01\x03\xc0MTrk".to_vec();
    file.extend_from_slice(&(track.len() as u32).to_be_bytes());
    file.extend(track);
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scales_accents_and_legato_survive_generation() {
        for (scale, (_, scale_intervals)) in SCALES.iter().enumerate() {
            for root in 0..12 {
                let o = Options {
                    steps: 64,
                    scale,
                    root,
                    density: 100,
                    accents: 100,
                    slides: 100,
                    ..Options::default()
                };
                let notes = generate(&o, 0, 77);
                assert_eq!(notes.len(), 64);
                assert!(
                    notes
                        .iter()
                        .all(|n| scale_intervals.contains(&((n.pitch - root) % 12)))
                );
                assert!(notes.iter().all(|n| n.velocity >= 102));
                assert!(notes.windows(2).any(|p| p[0].end > p[1].start));
            }
        }
        for machine in 0..4 {
            let o = Options {
                density: 0,
                drum_density: 0,
                ..Options::default()
            };
            assert!(generate(&o, machine, 77).is_empty());
        }
    }
    #[test]
    fn phrases_are_bounded_and_reproducible_for_every_length_and_machine() {
        for steps in 1..=64 {
            for machine in 0..4 {
                let o = Options {
                    steps,
                    ..Options::default()
                };
                let notes = generate(&o, machine, 42);
                assert_eq!(notes, generate(&o, machine, 42));
                assert!(!notes.is_empty());
                for n in &notes {
                    assert!(n.start < n.end && n.end <= u32::from(steps) * STEP);
                    assert!(n.pitch < 128 && n.velocity > 0 && n.velocity < 128);
                    if machine >= 2 {
                        assert!(
                            [36, 38, 41, 45, 48, 37, 39, 56, 49, 46, 42, 51].contains(&n.pitch)
                        );
                    }
                }
                for pitch in 0..128 {
                    let mut matching: Vec<_> = notes.iter().filter(|n| n.pitch == pitch).collect();
                    matching.sort_by_key(|n| n.start);
                    assert!(matching.windows(2).all(|pair| pair[0].end <= pair[1].start));
                }
            }
        }
    }
    #[test]
    fn midi_round_trip_preserves_events_and_exact_length_including_trailing_rests() {
        for steps in [1, 7, 16, 31, 64] {
            let notes = generate(
                &Options {
                    steps,
                    density: 30,
                    ..Options::default()
                },
                0,
                99,
            );
            let file = midi(&notes, steps);
            assert_eq!(&file[..14], b"MThd\0\0\0\x06\0\0\0\x01\x03\xc0");
            let size = u32::from_be_bytes(file[18..22].try_into().unwrap()) as usize;
            assert_eq!(size, file.len() - 22);
            let mut cursor = 30;
            let mut tick = 0;
            let mut active = [None; 128];
            let mut decoded = Vec::new();
            loop {
                let mut delta = 0;
                loop {
                    let b = file[cursor];
                    cursor += 1;
                    delta = (delta << 7) | u32::from(b & 127);
                    if b & 128 == 0 {
                        break;
                    }
                }
                tick += delta;
                let status = file[cursor];
                cursor += 1;
                if status == 0xff {
                    assert_eq!(&file[cursor..], &[0x2f, 0]);
                    break;
                }
                let pitch = file[cursor];
                let velocity = file[cursor + 1];
                cursor += 2;
                if status == 0x90 {
                    assert!(active[pitch as usize].is_none());
                    active[pitch as usize] = Some((tick, velocity));
                } else {
                    assert_eq!(status, 0x80);
                    let (start, velocity) = active[pitch as usize].take().unwrap();
                    decoded.push(Note {
                        start,
                        end: tick,
                        pitch,
                        velocity,
                    });
                }
            }
            assert_eq!(tick, u32::from(steps) * STEP);
            assert!(active.iter().all(Option::is_none));
            decoded.sort_by_key(|n| (n.start, n.pitch));
            let mut expected = notes;
            expected.sort_by_key(|n| (n.start, n.pitch));
            assert_eq!(decoded, expected);
        }
    }
}
