//! One clock, four native loop lengths. Each voice has its own random stream, so
//! locking a part or changing its density leaves the other instruments reproducible.
use super::{Layer, Options, Rng, Scale, Step303, bytes303, finish_slides, note};
use orb_engine::{
    studio::acid_synth::{Slot, Step},
    tr808, tr909,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Polymeter {
    #[default]
    Hypnotic,
    Industrial,
    Raw,
}

/// A and B have coprime lengths. Any two steps will meet, so choose the
/// two pitch sets together. The Phrygian bass can lean a semitone above
/// the tonic without running into an upper tonic on the following pass.
fn voices(scale: Scale) -> [[u8; 4]; 2] {
    match scale {
        Scale::Minor => [[0, 3, 7, 12]; 2],
        Scale::Dorian => [[0, 9, 5, 12], [0, 5, 9, 12]],
        Scale::Phrygian => [[0, 8, 1, 12], [5, 8, 5, 17]],
        Scale::Pentatonic => [[0, 3, 10, 12], [3, 7, 7, 15]],
        Scale::Major => [[0, 4, 7, 12]; 2],
    }
}

impl Polymeter {
    pub const ALL: [Self; 3] = [Self::Hypnotic, Self::Industrial, Self::Raw];

    pub fn name(self) -> &'static str {
        match self {
            Self::Hypnotic => "Hypnotic",
            Self::Industrial => "Industrial",
            Self::Raw => "Raw",
        }
    }

    /// TB A, TB B, 808 and 909, in sixteenths.
    pub fn lengths(self) -> [u8; 4] {
        match self {
            Self::Hypnotic => [16, 15, 12, 16],
            Self::Industrial => [16, 13, 7, 16],
            Self::Raw => [16, 7, 12, 16],
        }
    }

    /// Short AcidSynth phrases meet the main cycle without lengthening it.
    pub fn synth_lengths(self) -> [u16; 2] {
        match self {
            Self::Hypnotic => [5, 12],
            Self::Industrial => [7, 13],
            Self::Raw => [12, 7],
        }
    }

    pub(super) fn bars(self) -> usize {
        let [_, b, tr, _] = self.lengths().map(usize::from);
        (1..=b * tr)
            .find(|n| n * 16 % b == 0 && n * 16 % tr == 0)
            .unwrap()
    }

    /// Bass attacks in priority order. The first six form the hook, followed
    /// by pickups, then the remaining positions for very high densities.
    fn accents(self) -> [usize; 16] {
        match self {
            Self::Hypnotic => [0, 6, 3, 8, 14, 11, 7, 2, 10, 15, 5, 13, 1, 9, 4, 12],
            Self::Industrial => [0, 5, 10, 13, 3, 8, 6, 9, 15, 1, 11, 4, 7, 14, 2, 12],
            Self::Raw => [0, 3, 7, 11, 14, 6, 2, 8, 15, 10, 4, 13, 5, 9, 1, 12],
        }
    }

    pub(super) fn tb(
        self,
        row: usize,
        o: &Options,
        layer: Layer,
        tuning: i16,
        seed: u64,
    ) -> Vec<u8> {
        let len = usize::from(self.lengths()[row]);
        let mut steps = [Step303::default(); 16];
        let density = activity(o, layer);
        let mut rng = Rng(seed ^ (0x4143_4944 + row as u64));
        let rotation = rng.pick(len);
        let answer = row == 1;
        let mut order = self.accents();
        if rng.chance(o.variation) {
            // Exchange just one pickup and an unused position, keeping the hook.
            order.swap(6 + rng.pick(3), 11 + rng.pick(4));
        }
        let count = if answer {
            (density * len).div_ceil(200)
        } else {
            // Leave room for the higher, moving voice.
            (density * 13).div_ceil(100)
        };
        let [a, b, c, high] = voices(o.scale)[row];
        let motif = match (self, answer) {
            (Self::Hypnotic, false) => [a, a, c, a, high, c],
            (Self::Hypnotic, true) => [c, b, a, b, c, a],
            (Self::Industrial, false) => [a, high, a, c, a, high],
            (Self::Industrial, true) => [a, c, c, a, b, c],
            (Self::Raw, false) => [a, b, a, c, high, a],
            (Self::Raw, true) => [c, a, high, a, b, a],
        };
        let root = i32::from(o.root % 12) - i32::from(tuning)
            + 12 * (i32::from(layer.octave) - i32::from(!answer));
        for (n, &bass_step) in order.iter().take(count).enumerate() {
            let at = if answer {
                pulse(n, len, count, rotation)
            } else {
                bass_step
            };
            let mut degree = motif[n % motif.len()];
            if n > 0 && rng.chance(o.variation / 2) {
                degree = motif[rng.pick(motif.len())];
            }
            let strong = n == 0 || (!answer && n < 4);
            let accent = o.accents > 0 && (strong || rng.chance(o.accents));
            steps[at] = note(root + i32::from(degree), accent);
        }
        finish_slides(&mut steps, len, o.slides, &mut rng);
        bytes303(&steps, len)
    }

    pub(super) fn drums(self, row: usize, o: &Options, seed: u64) -> Vec<u8> {
        let len = usize::from(self.lengths()[row]);
        let mut bytes = vec![0; 2 + len * 12];
        bytes[1] = len as u8;
        let density = o.drum_density.min(100);
        if density == 0 {
            return bytes;
        }
        let mut rng = Rng(seed ^ (0x4452_554d + row as u64));
        if row == 2 {
            // A rotating low/mid/metal conversation with no second kick.
            use tr808::{CH, HT, LT, MT, RS};
            let voices = match self {
                Self::Hypnotic => [MT, RS, LT, HT],
                Self::Industrial => [RS, MT, RS, HT],
                Self::Raw => [LT, CH, RS, MT],
            };
            let count = (usize::from(density) * len).div_ceil(160);
            let rotation = rng.pick(len);
            for n in 0..count {
                let at = 2 + pulse(n, len, count, rotation) * 12;
                let voice = if n > 0 && rng.chance(o.variation) {
                    rng.pick(4)
                } else {
                    n % 4
                };
                bytes[at + voices[voice]] = 1;
                bytes[at + tr808::AC] =
                    u8::from(o.accents > 0 && (n == 0 || rng.chance(o.accents / 2)));
            }
        } else {
            // Stable downbeats, offbeat air and a few very quiet answers.
            for (s, step) in bytes[2..].chunks_exact_mut(12).enumerate() {
                if s % 4 == 0 {
                    step[tr909::BD] = 2;
                    if density > 30 && s % 8 == 4 {
                        step[if self == Self::Industrial {
                            tr909::SD
                        } else {
                            tr909::CP
                        }] = 1;
                    }
                    continue;
                }
                if s % 4 == 2 && density >= 20 {
                    let open = match self {
                        Self::Hypnotic => s == 6 || s == 14,
                        Self::Industrial => s == 10,
                        Self::Raw => s != 6,
                    };
                    step[if open { tr909::OH } else { tr909::CH }] = 1;
                } else if rng.chance(density.saturating_sub(24)) {
                    step[tr909::CH] = 1;
                }
                if density >= 40 && matches!(s, 3 | 11 | 15) && rng.chance(o.variation) {
                    step[if self == Self::Industrial {
                        tr909::RS
                    } else {
                        tr909::SD
                    }] = 1;
                }
            }
        }
        bytes
    }

    /// Drones or short stabs on the performer's existing grid. Keep the two
    /// voices apart, with the upper part answering at another point in the bar.
    pub(super) fn synth(
        self,
        row: usize,
        slot: &Slot,
        o: &Options,
        layer: Layer,
        seed: u64,
    ) -> Vec<Step> {
        let mut out = vec![Step::default(); slot.step_count()];
        let density = activity(o, layer);
        if density == 0 {
            return out;
        }
        let mut rng = Rng(seed ^ (0x5359_4e54 + row as u64));
        let ticks = usize::from(slot.ticks_per_step());
        let bar = (768 / ticks).max(1);
        let root = (48 + i16::from(o.root % 12) + 12 * i16::from(layer.octave)) as u8;
        let [lo, mid, hi, _] = voices(o.scale)[1];
        let (offsets, gate) = match self {
            Self::Hypnotic => ([0, 10], 6),
            Self::Industrial => ([3, 9], 1),
            Self::Raw => ([6, 14], 2),
        };
        for (i, section) in out.chunks_mut(bar).enumerate() {
            if i != 0 && !rng.chance(density as u8) {
                continue;
            }
            let mut offset = offsets[row];
            if i % 4 == 3 && rng.chance(o.variation) {
                offset = (offset + 3) % 16;
            }
            let at = (offset * 48 / ticks) % section.len();
            let notes = match (self, row) {
                (Self::Industrial, _) => [root + if row == 0 { lo } else { mid }, 0, 0, 0],
                (_, 0) => [root + lo, root + if hi == lo { mid } else { hi }, 0, 0],
                _ => [root + 12 + lo, root + 12 + mid, 0, 0],
            };
            section[at] = Step {
                notes,
                gate_steps: (gate * 48 / ticks).clamp(1, section.len() - at) as u16,
            };
            // Occasional single-note reply. It must clear both the stab
            // and its gate, including on a one-step or partial last bar.
            if section.len() >= 5 && density > 45 && rng.chance(o.variation) {
                let reply = (at + section.len().div_ceil(2)) % section.len();
                if reply < at || reply >= at + usize::from(section[at].gate_steps) {
                    section[reply].notes[0] = root + if row == 0 { mid } else { lo + 12 };
                }
            }
        }
        out
    }
}

fn activity(o: &Options, layer: Layer) -> usize {
    (usize::from(o.density.min(100)) * usize::from(layer.density.min(100))).div_ceil(100)
}

/// Rotate a Euclidean distribution, keeping a single shared sixteenth-note clock.
fn pulse(n: usize, steps: usize, hits: usize, rotation: usize) -> usize {
    (n * steps / hits + rotation) % steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::App,
        generator::{pitch, steps303},
        model::Panel,
    };
    use orb_engine::{
        frame::SongDevice,
        process::ProcessState,
        samples::{COUNT, Sample, SampleSet},
        studio::acid_synth::PhraseLength,
        tb303::Tb303,
    };
    use std::sync::Arc;

    #[test]
    fn modal_pitch_sets_fit_over_every_later_alignment() {
        for scale in Scale::ALL {
            let [bass, answer] = voices(scale);
            for a in bass.into_iter().chain(answer) {
                assert!(scale.intervals().contains(&(a % 12)));
                for b in answer {
                    assert!(matches!((a + 24 - b) % 12, 0 | 3 | 4 | 5 | 7 | 8 | 9));
                }
            }
        }
    }

    #[test]
    fn native_devices_keep_phase_until_the_complete_common_cycle() {
        let kit = Arc::new(SampleSet::from_samples(vec![
            Sample::from_audio(&[0; 128]);
            COUNT
        ]));
        for (style, bars) in Polymeter::ALL.into_iter().zip([15, 91, 21]) {
            assert_eq!(style.bars(), bars);
            let mut app = App::new(Panel::new(), None);
            assert!(app.generate_polymeter_with_seed(style, 23));
            let mut bass = Tb303::new();
            let mut answer = Tb303::new();
            let process = ProcessState::new();
            let mut toms = tr808::Tr808::new(kit.clone(), process.clone());
            let mut beat = tr909::Tr909::new(kit.clone(), process);
            bass.patterns[..98].copy_from_slice(&app.panel.pattern_bytes(0));
            answer.patterns[..98].copy_from_slice(&app.panel.pattern_bytes(1));
            toms.patterns[..194].copy_from_slice(&app.panel.pattern_bytes(2));
            beat.patterns[..194].copy_from_slice(&app.panel.pattern_bytes(3));
            let cycle = bars as i32 * 768;
            for t in (0..=cycle).step_by(24) {
                bass.step(t, t, 140_000);
                answer.step(t, t, 140_000);
                toms.step(t, t, 140_000);
                beat.step(t, t, 140_000);
                let phases = [bass.last_pos, answer.last_pos, toms.last_pos, beat.last_pos];
                assert_eq!(phases, style.lengths().map(|n| t % (i32::from(n) * 48)));
                assert_eq!(phases == [0; 4], t == 0 || t == cycle);
            }
        }
    }

    #[test]
    fn pitches_match_after_tuning_slides_have_a_target_and_only_909_kicks() {
        for style in Polymeter::ALL {
            for scale in Scale::ALL {
                for density in [0, 1, 25, 72, 100, 255] {
                    let o = Options {
                        root: 11,
                        scale,
                        density,
                        drum_density: density,
                        slides: 100,
                        ..Options::default()
                    };
                    for (row, tuning) in [-8, 11].into_iter().enumerate() {
                        let bytes = style.tb(row, &o, Layer::default(), tuning, 95);
                        assert_eq!(bytes, style.tb(row, &o, Layer::default(), tuning, 95));
                        let steps = steps303(&bytes);
                        let active = &steps[..usize::from(bytes[1])];
                        assert_eq!(active.iter().all(|n| n.rest), density == 0);
                        for (i, &s) in active.iter().enumerate() {
                            assert_eq!(s.slide, !s.rest && !active[(i + 1) % active.len()].rest);
                            if s.rest {
                                continue;
                            }
                            let degree = (pitch(s) + i32::from(tuning) - i32::from(o.root))
                                .rem_euclid(12) as u8;
                            assert!(scale.intervals().contains(&degree));
                            if i == 0 && row == 0 {
                                assert_eq!(degree, 0);
                            }
                        }
                    }
                    let drums = style.drums(2, &o, 17);
                    assert!(drums[2..].chunks_exact(12).all(|step| step[tr808::BD] == 0));
                    assert_eq!(drums[2..].iter().all(|&b| b == 0), density == 0);
                    let drums = style.drums(3, &o, 17);
                    for (i, step) in drums[2..].chunks_exact(12).enumerate() {
                        assert_eq!(step[tr909::BD] == 2, density > 0 && i % 4 == 0);
                        assert!(step[tr909::OH] == 0 || step[tr909::CH] == 0);
                    }
                }
            }
        }
    }

    #[test]
    fn undo_restores_six_layers_hidden_pages_and_native_length() {
        let mut app = App::new(Panel::new(), None);
        app.panel.set_pattern_length(2, 9);
        app.drum_set_length(2, 64);
        app.drum_set_step(2, tr808::MT, 42, 1);
        app.drum_set_step(2, tr808::RS, 15, 1);
        app.panel.synth[1].patterns[0][15] = note(7, true);
        app.panel.rows[1].shuffle[0] = true;
        for slot in &mut app.studio.settings.synth_slots {
            slot.set_synth_active(true);
            slot.set_length(PhraseLength::Bars(4));
            slot.set_step_rate(96);
            slot.step_mut(24).notes[0] = 67;
        }
        let slots = app.studio.settings.synth_slots.clone();
        let pages = app.studio.settings.drum_patterns.clone();
        let before: [_; 4] = std::array::from_fn(|r| app.panel.pattern_bytes(r));
        app.generator.synth_cycles = true;
        let style = Polymeter::Industrial;
        assert!(app.generate_polymeter_with_seed(style, 39));
        assert!(app.panel.rows[1].shuffle[0]);
        assert_eq!(app.panel.synth[1].patterns[0][15], note(7, true));
        assert_eq!(app.drum_step(2, tr808::MT, 42), 1);
        assert_eq!(app.drum_step(2, tr808::RS, 15), 1);
        for (slot, n) in app
            .studio
            .settings
            .synth_slots
            .iter()
            .zip(style.synth_lengths())
        {
            assert_eq!(slot.step_count(), usize::from(n));
            assert_eq!(slot.ticks_per_step(), 48);
            assert_eq!(slot.step(24).notes[0], 67);
            assert!((0..slot.step_count()).any(|i| slot.step(i).notes[0] != 0));
        }
        assert!(app.undo_random());
        assert_eq!(app.studio.settings.synth_slots, slots);
        assert_eq!(app.studio.settings.drum_patterns, pages);
        for (r, pattern) in before.iter().enumerate() {
            assert_eq!(&app.panel.pattern_bytes(r), pattern);
        }
    }

    #[test]
    fn one_to_three_steps_work_in_every_generator_and_direction() {
        for length in 1..=3 {
            for ticks in [1, 48, 96, 192, 768] {
                let mut app = App::new(Panel::new(), None);
                for row in 0..4 {
                    app.panel.set_pattern_length(row, length);
                }
                for style in super::super::DrumStyle::ALL {
                    app.generator.options.drum_style = style;
                    for row in 0..4 {
                        app.random_pattern_with_seed(row, 13);
                        assert_eq!(app.panel.pattern_bytes(row)[1], length);
                        assert!(app.undo_random());
                    }
                }
                app.generator.options.link_tb = true;
                app.panel.set_pattern_length(1, 4 - length);
                app.random_pattern_with_seed(1, 200);
                assert!(app.undo_random());
                for (i, slot) in app.studio.settings.synth_slots.iter_mut().enumerate() {
                    slot.set_synth_active(true);
                    slot.edit_synth = Some(true);
                    slot.set_length(PhraseLength::Steps(u16::from(if i == 0 {
                        length
                    } else {
                        4 - length
                    })));
                    slot.set_step_rate(if i == 0 { ticks } else { 48 });
                }
                let before = app.studio.settings.synth_slots.clone();
                for row in 0..2 {
                    for linked in [false, true] {
                        app.generator.options.link_tb = linked;
                        app.random_pattern_with_seed(row, 136);
                        assert!(app.undo_random());
                    }
                    app.linked_chords_from_tbs(row);
                    assert!(app.undo_random());
                    app.linked_tbs_from_chords(row);
                    assert!(app.undo_random());
                }
                for style in Polymeter::ALL {
                    for short in [false, true] {
                        app.generator.synth_cycles = short;
                        assert!(app.generate_polymeter_with_seed(style, 17));
                        for slot in &app.studio.settings.synth_slots {
                            let n = slot.step_count();
                            assert!(n > 0);
                            assert!((0..n).all(|i| usize::from(slot.step(i).gate_steps) <= n - i));
                        }
                        assert!(app.undo_random());
                        assert_eq!(app.studio.settings.synth_slots, before);
                    }
                }
            }
        }
    }

    #[test]
    fn selected_phrases_reach_the_player_and_save_then_undo_exact_legacy_bytes() {
        let samples = Some(rbm::standard::builtin_samples());
        let (link, mut audio) =
            crate::link::Link::new(Arc::new(orb_engine::tables::Tables::new()), samples.clone());
        let mut app = App::with_link(Panel::new(), link, None);
        app.samples = samples;
        app.new_now();
        let mut out = vec![0i16; 2 * orb_player::CALL_FRAMES];
        audio.render_i16(&mut out);
        audio.render_i16(&mut out);
        app.link.as_mut().unwrap().sync(&mut app.panel);
        for row in [0, 2] {
            let mut data = app.panel.pattern_bytes(row);
            data[0] = 255;
            app.panel.replace_pattern(row, 0, data);
        }
        app.link.as_mut().unwrap().sync(&mut app.panel);
        let before = app.link.as_ref().unwrap().patterns().clone();
        let style = Polymeter::Industrial;
        assert!(app.generate_polymeter_with_seed(style, 23));
        audio.render_i16(&mut out);
        audio.render_i16(&mut out);
        for (row, len) in style.lengths().into_iter().enumerate() {
            let data = audio.current_mut().frame.devices.channels[row]
                .patterns_mut()
                .unwrap();
            assert_eq!(data[1], len);
        }
        let song = rbs::Song::parse(&app.song_bytes().unwrap()).unwrap();
        assert_eq!(song.tb303[1].patterns[0].length, 13);
        assert_eq!(song.tr808.patterns[0].length, 7);
        assert!(app.undo_random());
        assert_eq!(app.link.as_ref().unwrap().patterns(), &before);
    }

    #[test]
    fn locks_are_local_and_edits_invalidate_the_entire_undo() {
        let mut app = App::new(Panel::new(), None);
        app.generator.layers[1].locked = true;
        app.generator.drum_locks[1] = true;
        app.studio.settings.synth_slots[0].set_synth_active(true);
        app.studio.settings.synth_slots[0].sequence_enabled = false;
        let old = app.studio.settings.synth_slots.clone();
        let answer = app.panel.pattern_bytes(1);
        let kick = app.panel.pattern_bytes(3);
        assert!(app.generate_polymeter_with_seed(Polymeter::Raw, 58));
        assert_eq!(app.panel.pattern_bytes(1), answer);
        assert_eq!(app.panel.pattern_bytes(3), kick);
        assert_eq!(app.studio.settings.synth_slots, old);
        assert!(app.can_undo_random());
        let bass = app.panel.pattern_bytes(0);
        app.drum_set_step(2, tr808::BD, 0, 1);
        assert!(!app.undo_random());
        assert_eq!(app.panel.pattern_bytes(0), bass);
    }
}
