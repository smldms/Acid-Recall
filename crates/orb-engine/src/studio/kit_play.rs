//! Studio drum playback. Edits are latched by the next hit. Native voices use the
//! original render loop and summation order whenever the lane needs no processing.

use crate::drums::Simple;
use crate::frame::{BLOCK, Block};
use crate::studio::{audio_file::RATE, iron, kit};
use std::sync::Arc;

const MAX_DELAY: usize = RATE * 50 / 1000;
const EVENT_SLOTS: usize = MAX_DELAY / BLOCK + 1;

/// The write head moves when a new hit is shifted. The read head keeps running
/// at unity speed, so a change never transposes a tail or plays old data twice.
#[derive(Clone, Debug)]
struct Track {
    delay: Box<[f32]>,
    cursor: usize,
    lag: usize,
    remaining: usize,
    gain: f32,
    decay: f32,
    alternate: bool,
    shot: Simple,
    ratio: f64,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            delay: vec![0.0; MAX_DELAY + 1].into_boxed_slice(),
            cursor: 0,
            lag: 0,
            remaining: 0,
            gain: 1.0,
            decay: 1.0,
            alternate: false,
            shot: Simple::default(),
            ratio: 1.0,
        }
    }
}

impl Track {
    fn silence(&mut self) {
        self.shot.silence();
        if self.remaining > 0 {
            self.delay.fill(0.0);
        }
        self.remaining = 0;
        self.lag = 0;
        self.decay = 1.0;
        self.alternate = false;
    }

    fn mix(&mut self, out: &mut Block, mut render: impl FnMut(&mut Block)) {
        if self.remaining == 0 && self.lag == 0 && self.decay == 1.0 {
            if self.alternate {
                self.shot.process(out);
            } else {
                render(out);
            }
            return;
        }
        let mut dry = [0.0; BLOCK];
        if self.alternate {
            self.shot.process(&mut dry);
        } else {
            render(&mut dry);
        }
        // A decay of 127 bypasses this extra envelope. Preserve each machine's
        // own articulation (including decay, tone, choke and velocity) upstream.
        if self.decay < 1.0 {
            for x in &mut dry {
                *x *= self.gain;
                self.gain *= self.decay;
            }
            if self.gain < 1e-8 {
                self.gain = 0.0;
            }
        }
        if self.remaining == 0 && self.lag == 0 {
            for (dst, x) in out.iter_mut().zip(dry) {
                *dst += x;
            }
            return;
        }
        let mut write = (self.cursor + self.lag) % (MAX_DELAY + 1);
        for (dst, x) in out.iter_mut().zip(dry) {
            self.delay[write] += x;
            *dst += std::mem::take(&mut self.delay[self.cursor]);
            write = (write + 1) % (MAX_DELAY + 1);
            self.cursor = (self.cursor + 1) % (MAX_DELAY + 1);
        }
        self.remaining = self.remaining.saturating_sub(BLOCK).max(self.lag);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Rack {
    kit: Option<Arc<kit::Kit>>,
    tracks: Box<[Track]>,
    machine: usize,
    other_bank: iron::Bank,
    impact: super::impact::Impact,
    // Sidechain and modulation follow the delayed audio block, including flams.
    events: [[u8; 12]; EVENT_SLOTS],
    clock: usize,
    /// Sum of the individual post-voice taps, before the shared strip inserts.
    send: Option<Block>,
    levels: [f32; 12],
    previous: Option<[f32; 12]>,
}

impl Rack {
    pub fn new(machine: usize) -> Self {
        Self {
            kit: None,
            tracks: (0..12).map(|_| Track::default()).collect(),
            machine,
            other_bank: iron::Bank::new(1 - machine),
            impact: Default::default(),
            events: [[0; 12]; EVENT_SLOTS],
            clock: 0,
            send: None,
            levels: [0.0; 12],
            previous: None,
        }
    }

    pub fn set(&mut self, kit: Option<&Arc<kit::Kit>>) {
        match (&self.kit, kit) {
            (None, None) => return,
            (Some(current), Some(next)) if Arc::ptr_eq(current, next) => return,
            _ => {}
        }
        if kit.is_none() {
            self.silence();
        }
        // Release imported voice references while the old Kit still owns the
        // buffer. Studio retires the Kit itself through the UI garbage queue.
        if let Some(old) = &self.kit {
            for (i, track) in self.tracks.iter_mut().enumerate().skip(1) {
                if let Some(playing) = &track.shot.v.sample
                    && old.lanes[i]
                        .sample
                        .as_ref()
                        .is_some_and(|s| Arc::ptr_eq(s, playing))
                    && !kit.is_some_and(|k| {
                        k.lanes[i]
                            .sample
                            .as_ref()
                            .is_some_and(|s| Arc::ptr_eq(s, playing))
                    })
                {
                    track.shot.silence();
                    track.shot.v.sample = None;
                }
            }
        }
        self.kit = kit.cloned();
    }

    pub fn silence(&mut self) {
        for track in &mut self.tracks[1..] {
            track.silence();
        }
        self.impact = Default::default();
        self.events.fill([0; 12]);
        self.send = None;
        self.previous = None;
    }

    pub fn advance(&mut self, triggers: &mut [u64; 12], kicks: &mut u64) {
        if self.kit.is_none() {
            return;
        }
        self.clock = (self.clock + 1) % EVENT_SLOTS;
        let due = std::mem::take(&mut self.events[self.clock]);
        // Column zero is not a voice, so it carries the non-muted kick count.
        *kicks = kicks.wrapping_add(due[0].into());
        for i in 1..12 {
            triggers[i] = triggers[i].wrapping_add(due[i].into());
        }
    }

    /// Returns true for an imported or reassigned one-shot. Native timbres
    /// retain the original TR voice class, filters and parameter automation.
    pub fn trigger(
        &mut self,
        i: usize,
        bank: &iron::Bank,
        gain: f32,
        triggers: &mut [u64; 12],
        kicks: &mut u64,
    ) -> bool {
        let lane = self.kit.as_ref().map(|kit| &kit.lanes[i]);
        let track = &mut self.tracks[i];
        let offset = lane.map_or(0, |l| l.delay_ms.min(50) as usize);
        track.lag = (offset * RATE + 500) / 1000;
        let kick = i == 1 && gain > 0.0;
        let blocks = track.lag / BLOCK;
        if blocks == 0 {
            triggers[i] = triggers[i].wrapping_add(1);
            if kick {
                *kicks = kicks.wrapping_add(1);
            }
        } else {
            let at = &mut self.events[(self.clock + blocks) % EVENT_SLOTS];
            at[i] = at[i].saturating_add(1);
            at[0] = at[0].saturating_add(kick.into());
        }
        let tune = lane.map_or(0, |l| l.tune.clamp(-24, 24));
        track.ratio = if tune == 0 {
            1.0
        } else {
            libm::exp2(f64::from(tune) / 12.0)
        };
        let cut = f32::from(127 - lane.map_or(127, |l| l.decay.min(127))) / 127.0;
        track.gain = 1.0;
        // Roughly 16/125/1000 ms to -60 dB at 0/64/95, open at 127.
        track.decay = 1.0 - 0.01 * cut * cut * cut;
        let sample = match lane.map(|l| l.source) {
            Some(kit::USER) => lane.and_then(|l| l.sample.clone()),
            Some(source @ kit::FIRST_IRON..=kit::LAST_IRON) => {
                let (machine, col, _) = iron::VOICES[usize::from(source - kit::FIRST_IRON)];
                let bank = if machine == self.machine {
                    bank
                } else {
                    &self.other_bank
                };
                bank.voice(col)
            }
            _ => None,
        };
        track.alternate = sample.is_some();
        if i == 1 {
            let amount = self.kit.as_ref().map_or(0, |k| k.impact);
            if track.alternate || !kick {
                self.impact = Default::default();
            } else {
                self.impact.hit(self.machine, amount);
            }
        }
        if track.alternate {
            track.shot.trigger(sample, gain, 1.0, 0);
            track.shot.v.tune(track.ratio);
        }
        track.alternate
    }

    pub fn uses_iron(&self, col: usize, inherited: bool) -> bool {
        match self.kit.as_ref().map(|k| k.lanes[col].source) {
            None | Some(kit::INHERIT) => inherited,
            Some(kit::IRON) => true,
            _ => false,
        }
    }

    pub fn ratio(&self, i: usize) -> f64 {
        self.tracks[i].ratio
    }

    pub fn step(&self, i: usize, original: u32) -> u32 {
        (f64::from(original) * self.ratio(i)).round() as u32
    }

    pub fn begin_block(&mut self, curve: &crate::tables::LevelCurve) {
        self.send = None;
        if let Some(kit) = &self.kit {
            if let Some(prev) = &mut self.previous {
                *prev = self.levels;
            }
            self.levels = std::array::from_fn(|i| curve[kit.lanes[i].delay_send.min(127) as usize]);
            // On the first block, even a one-sample hit gets the full requested amount.
            self.previous.get_or_insert(self.levels);
        }
    }

    pub fn delay_stem(&self) -> Option<&Block> {
        self.send.as_ref()
    }

    pub fn mix(&mut self, i: usize, out: &mut Block, mut render: impl FnMut(&mut Block)) {
        // BD is always first on an empty bus. Track::mix only invokes this
        // closure for a native voice, before timing, decay and the delay tap.
        let render = |block: &mut Block| {
            render(block);
            if i == 1 {
                self.impact.process(block);
            }
        };
        let Some(previous) = &self.previous else {
            self.tracks[i].mix(out, render);
            return;
        };
        let (from, to) = (previous[i], self.levels[i]);
        if from == 0.0 && to == 0.0 {
            self.tracks[i].mix(out, render);
            return;
        }

        // Snapshot the accumulating bus so the dry render keeps its exact native summation
        // order. Only this instrument's contribution reaches the tap, after its pitch, decay
        // and timing controls. Ramp knob moves over one block without smearing new projects.
        let before = *out;
        self.tracks[i].mix(out, render);
        let tap = self.send.get_or_insert([0.0; BLOCK]);
        let step = (to - from) / BLOCK as f32;
        for j in 0..BLOCK {
            tap[j] += (out[j] - before[j]) * (from + step * (j + 1) as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{BlockContext, ChannelDevice};
    use crate::process::ProcessState;
    use crate::samples::{COUNT, Sample, SampleSet};
    use crate::tables::Tables;
    use crate::{tr808, tr909};

    fn machines() -> [Box<dyn ChannelDevice>; 2] {
        let signal: Vec<_> = (0..4096).map(|i| (100 + i) as i16).collect();
        let data = Arc::new(Sample::from_audio(&signal));
        let set = Arc::new(SampleSet::from_shared(vec![data; COUNT]));
        [
            Box::new(tr808::Tr808::new(set.clone(), ProcessState::new())),
            Box::new(tr909::Tr909::new(set, ProcessState::new())),
        ]
    }

    fn fire(d: &mut dyn ChannelDevice, kit: &Arc<kit::Kit>, col: usize) {
        d.silence();
        d.set_voice_kit(Some(kit));
        let pat = d.patterns_mut().unwrap();
        pat[2..14].fill(0);
        pat[2 + col] = 1;
        d.start(0);
        d.set_studio_tick(Some(0));
        d.step(0, 0, 137_000);
    }

    fn block(d: &mut dyn ChannelDevice, tables: &Tables) -> Block {
        let mut bus = [0.0; BLOCK];
        d.process(
            &mut bus,
            &BlockContext {
                tables,
                meter_index: 0,
                tempo: 137_000,
                tick: 0,
                stack_word: None,
            },
        );
        bus
    }

    #[test]
    fn impact_only_voices_the_native_kick_and_clears_on_stop() {
        let tables = Tables::new();
        let pcm = Arc::new(Sample::from_audio(&[16_000, -4000, 8000, 0]));
        for device in &mut machines() {
            let d = device.as_mut();
            let mut kit = Arc::new(kit::Kit::default());
            for (col, native) in [(1, true), (2, true), (1, false)] {
                let k = Arc::make_mut(&mut kit);
                k.impact = 0;
                if !native {
                    k.lanes[1].import("already voiced".into(), pcm.clone());
                }
                fire(d, &kit, col);
                let bypassed = block(d, &tables);
                Arc::make_mut(&mut kit).impact = 88;
                fire(d, &kit, col);
                let voiced = block(d, &tables);
                if col == 1 && native {
                    assert!(voiced[1].abs() > 1.5 * bypassed[1].abs());
                    assert_eq!(*d.kick_stem().unwrap(), voiced);
                } else {
                    assert_eq!(bypassed, voiced);
                }
                d.stop();
                assert_eq!(block(d, &tables), [0.0; BLOCK]);
            }
        }
    }

    #[test]
    fn every_column_reads_imported_pcm_with_sample_accurate_delay_and_audible_trigger() {
        let tables = Tables::new();
        let pcm = Arc::new(Sample::from_audio(&[16_000, -4000, 8000, 0]));
        for device in &mut machines() {
            let d = device.as_mut();
            for col in 1..12 {
                let mut kit = kit::Kit::default();
                let lane = &mut kit.lanes[col];
                lane.import("four".into(), pcm.clone());
                lane.delay_ms = if col == 1 { 50 } else { col as u8 };
                lane.tune = 12;
                let start = (lane.delay_ms as usize * RATE + 500) / 1000;
                let before = d.drum_trigger_count(col);
                let kick_before = d.kick_count();
                fire(d, &Arc::new(kit), col);
                let mut out = vec![];
                for b in 0..=start / BLOCK + 1 {
                    if b > 0 {
                        d.set_studio_tick(Some(0));
                    }
                    let due = b >= start / BLOCK;
                    assert_eq!(d.drum_trigger_count(col), before + u64::from(due));
                    assert_eq!(d.kick_count(), kick_before + u64::from(due && col == 1));
                    let bus = block(d, &tables);
                    assert_eq!(
                        *d.kick_stem().unwrap(),
                        if col == 1 { bus } else { [0.0; BLOCK] }
                    );
                    out.extend(bus);
                }
                assert!(out[..start].iter().all(|v| *v == 0.0));
                assert!(out[start] > 0.0);
                assert_eq!(out[start + 1], out[start] * 0.5);
                assert!(out[start + 2..].iter().all(|v| *v == 0.0));
            }
        }
    }

    #[test]
    fn stock_pitch_and_decay_cover_all_voice_classes_and_delay_clears_on_stop() {
        let tables = Tables::new();
        for device in &mut machines() {
            let d = device.as_mut();
            for col in 1..12 {
                let mut kit = Arc::new(kit::Kit::default());
                fire(d, &kit, col);
                let native = block(d, &tables);
                Arc::make_mut(&mut kit).lanes[col].tune = -12;
                fire(d, &kit, col);
                let tuned = block(d, &tables);
                assert_ne!(native, tuned);
                Arc::make_mut(&mut kit).lanes[col].decay = 0;
                fire(d, &kit, col);
                let short = block(d, &tables);
                assert!(short[63] < 0.6 * tuned[63] && short[0] == tuned[0]);
                Arc::make_mut(&mut kit).lanes[col].delay_ms = 9;
                fire(d, &kit, col);
                assert_eq!(block(d, &tables), [0.0; BLOCK]);
                d.stop();
                for _ in 0..10 {
                    assert_eq!(block(d, &tables), [0.0; BLOCK]);
                }
            }
        }
    }

    #[test]
    fn each_tr_voice_and_import_can_feed_the_shared_delay_after_timing() {
        let tables = Tables::new();
        let pcm = Arc::new(Sample::from_audio(&[18_000, -3000, 8000, 0]));
        for device in &mut machines() {
            let d = device.as_mut();
            for col in 1..12 {
                for imported in [false, true] {
                    let mut kit = Arc::new(kit::Kit::default());
                    let lane = &mut Arc::make_mut(&mut kit).lanes[col];
                    if imported {
                        lane.import("short".into(), pcm.clone());
                    }
                    lane.delay_ms = 1;
                    lane.decay = 81;
                    lane.delay_send = 127;
                    fire(d, &kit, col);
                    let direct = block(d, &tables);
                    assert!(direct[..44].iter().all(|v| *v == 0.0));
                    assert!(direct[44..].iter().any(|v| *v != 0.0));
                    assert_eq!(d.drum_delay_stem().unwrap(), &direct);
                    Arc::make_mut(&mut kit).lanes[col].delay_send = 0;
                    fire(d, &kit, col);
                    assert_eq!(block(d, &tables), direct);
                    assert!(d.drum_delay_stem().is_none());
                }
            }
        }
    }

    #[test]
    fn old_timing_is_not_an_echo_and_new_sends_are_bounded() {
        let mut lane: kit::Lane = serde_json::from_str(r#"{"delay_ms":18}"#).unwrap();
        assert_eq!((lane.delay_ms, lane.delay_send), (18, 0));
        lane.delay_send = 127;
        lane.validate().unwrap();
        let saved = serde_json::to_string(&lane).unwrap();
        assert_eq!(serde_json::from_str::<kit::Lane>(&saved).unwrap(), lane);
        lane.delay_send = 128;
        assert!(lane.validate().is_err());
    }

    #[test]
    fn any_iron_voice_on_either_drum_machine_and_safe_sample_retirement() {
        let tables = Tables::new();
        for mut device in machines() {
            let d = device.as_mut();
            let mut kit = Arc::new(kit::Kit::default());
            for source in kit::FIRST_IRON..=kit::LAST_IRON {
                Arc::make_mut(&mut kit).lanes[1].source = source;
                fire(d, &kit, 1);
                assert!(block(d, &tables).iter().any(|x| *x != 0.0));
            }
            let sample = Arc::new(Sample::from_audio(&[123; 4096]));
            Arc::make_mut(&mut kit).lanes[1].import("test".into(), sample.clone());
            fire(d, &kit, 1);
            assert!(block(d, &tables).iter().any(|x| *x != 0.0));
            d.set_voice_kit(Some(&Arc::default()));
            assert_eq!(Arc::strong_count(&sample), 2);
            assert_eq!(block(d, &tables), [0.0; BLOCK]);
        }
    }
}
