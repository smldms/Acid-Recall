//! Bounded preview mailbox. The audio callback only tries the lock once, never waits,
//! allocates, frees heap objects, or performs I/O. GUI builds the sorted event list.
use crate::midi_generator::{Note, PPQ, STEP};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

const CAPACITY: usize = 4096;
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Event {
    pub tick: u32,
    pub pitch: u8,
    pub velocity: u8,
}
#[derive(Clone, Copy)]
struct Sequence {
    events: [Event; CAPACITY],
    count: usize,
    end: u32,
    machine: usize,
}
impl Default for Sequence {
    fn default() -> Self {
        Self {
            events: [Event::default(); CAPACITY],
            count: 0,
            end: STEP,
            machine: 0,
        }
    }
}
pub struct Shared {
    sequence: Mutex<Sequence>,
    revision: AtomicU64,
    pub requested: AtomicBool,
    pub looping: AtomicBool,
    pub step: AtomicU32,
}
impl Default for Shared {
    fn default() -> Self {
        Self {
            sequence: Mutex::new(Sequence::default()),
            revision: AtomicU64::new(0),
            requested: AtomicBool::new(false),
            looping: AtomicBool::new(true),
            step: AtomicU32::new(u32::MAX),
        }
    }
}
impl Shared {
    pub fn play(&self, notes: &[Note], steps: u8, machine: usize) -> Result<(), String> {
        if notes.len() * 2 > CAPACITY || machine > 3 {
            return Err("Pattern exceeds preview capacity".into());
        }
        let end = u32::from(steps.clamp(1, 64)) * STEP;
        let mut events = Vec::with_capacity(notes.len() * 2);
        for n in notes {
            if n.start >= n.end || n.end > end || n.pitch > 127 || !(1..128).contains(&n.velocity) {
                return Err("Invalid MIDI note".into());
            }
            events.push(Event {
                tick: n.start,
                pitch: n.pitch,
                velocity: n.velocity,
            });
            events.push(Event {
                tick: n.end,
                pitch: n.pitch,
                velocity: 0,
            });
        }
        // Same stable ordering as SMF: note-offs before note-ons at equal ticks.
        events.sort_by_key(|e| (e.tick, e.velocity != 0));
        let mut slot = self.sequence.lock().map_err(|_| "Preview unavailable")?;
        slot.events[..events.len()].copy_from_slice(&events);
        slot.count = events.len();
        slot.end = end;
        slot.machine = machine;
        self.revision.fetch_add(1, Ordering::Release);
        self.requested.store(true, Ordering::Release);
        Ok(())
    }
    pub fn stop(&self) {
        self.requested.store(false, Ordering::Release);
        self.step.store(u32::MAX, Ordering::Relaxed);
    }
}
#[derive(Default)]
pub struct Player {
    sequence: Sequence,
    revision: u64,
    pub active: bool,
    tick: f64,
    cursor: usize,
}
impl Player {
    /// Returns true when the engine must release its previous voices.
    pub fn update(&mut self, shared: &Shared, machine: usize, allowed: bool) -> bool {
        if !allowed {
            shared.stop();
        }
        if !shared.requested.load(Ordering::Acquire) {
            let was_active = self.active;
            self.active = false;
            return was_active;
        }
        let revision = shared.revision.load(Ordering::Acquire);
        if revision != self.revision
            && let Ok(sequence) = shared.sequence.try_lock()
        {
            self.sequence = *sequence;
            self.revision = shared.revision.load(Ordering::Acquire);
            self.tick = 0.0;
            self.cursor = 0;
            self.active = self.sequence.machine == machine;
            if !self.active {
                shared.stop();
            }
            return true;
        }
        if self.active && self.sequence.machine != machine {
            shared.stop();
            self.active = false;
            return true;
        }
        false
    }
    pub fn beat(&self) -> f64 {
        self.tick / f64::from(PPQ)
    }
    pub fn sample(&mut self, shared: &Shared, tempo: f64, rate: f32, mut emit: impl FnMut(Event)) {
        if !self.active {
            return;
        }
        while self.cursor < self.sequence.count
            && f64::from(self.sequence.events[self.cursor].tick) <= self.tick + 1e-8
        {
            emit(self.sequence.events[self.cursor]);
            self.cursor += 1;
        }
        if self.tick + 1e-8 >= f64::from(self.sequence.end) {
            if shared.looping.load(Ordering::Relaxed) {
                self.tick = (self.tick - f64::from(self.sequence.end)).max(0.0);
                self.cursor = 0;
                while self.cursor < self.sequence.count
                    && f64::from(self.sequence.events[self.cursor].tick) <= self.tick + 1e-8
                {
                    emit(self.sequence.events[self.cursor]);
                    self.cursor += 1;
                }
            } else {
                self.active = false;
                shared.stop();
                return;
            }
        }
        shared
            .step
            .store((self.tick / f64::from(STEP)) as u32, Ordering::Relaxed);
        self.tick += tempo * f64::from(PPQ) / (60.0 * f64::from(rate));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_machine_previews_the_exact_generated_note_events() {
        for machine in 0..4 {
            for steps in [1, 7, 16, 64] {
                let notes = crate::midi_generator::generate(
                    &crate::midi_generator::Options {
                        steps,
                        density: 100,
                        drum_density: 100,
                        ..Default::default()
                    },
                    machine,
                    19,
                );
                let shared = Shared::default();
                shared.looping.store(false, Ordering::Relaxed);
                shared.play(&notes, steps, machine).unwrap();
                let mut player = Player::default();
                player.update(&shared, machine, true);
                let mut actual = Vec::new();
                while player.active {
                    player.sample(&shared, 240.0, 44100.0, |e| actual.push(e));
                }
                let mut expected = Vec::new();
                for n in notes {
                    expected.push(Event {
                        tick: n.start,
                        pitch: n.pitch,
                        velocity: n.velocity,
                    });
                    expected.push(Event {
                        tick: n.end,
                        pitch: n.pitch,
                        velocity: 0,
                    });
                }
                expected.sort_by_key(|e| (e.tick, e.velocity != 0));
                assert_eq!(actual, expected);
            }
        }
    }
    #[test]
    fn preview_events_equal_export_notes_and_repeat_without_allocation() {
        let shared = Shared::default();
        let notes =
            crate::midi_generator::generate(&crate::midi_generator::Options::default(), 0, 9);
        shared.play(&notes, 16, 0).unwrap();
        let mut player = Player::default();
        let mut count = 0;
        let allocations = crate::no_alloc::count(|| {
            assert!(player.update(&shared, 0, true));
            for _ in 0..192001 {
                player.sample(&shared, 120.0, 48000.0, |_| count += 1);
            }
        });
        assert_eq!(allocations, 0);
        // Two complete 2-second cycles plus the first event of cycle three.
        assert_eq!(count, notes.len() * 4 + 1);
        shared.stop();
        assert!(player.update(&shared, 0, true));
        assert!(!player.active);
    }
    #[test]
    fn contention_never_waits_and_machine_change_cancels() {
        let shared = Shared::default();
        shared.play(&[], 64, 2).unwrap();
        let mut player = Player::default();
        let guard = shared.sequence.lock().unwrap();
        assert!(!player.update(&shared, 2, true));
        drop(guard);
        assert!(player.update(&shared, 2, true));
        assert!(player.active);
        assert!(player.update(&shared, 0, true));
        assert!(!player.active);
    }
    #[test]
    fn one_shot_and_tempo_change_preserve_all_note_offs() {
        let shared = Shared::default();
        shared.looping.store(false, Ordering::Relaxed);
        shared
            .play(
                &[Note {
                    start: 0,
                    end: STEP,
                    pitch: 36,
                    velocity: 112,
                }],
                1,
                0,
            )
            .unwrap();
        let mut player = Player::default();
        player.update(&shared, 0, true);
        let mut events = Vec::new();
        for i in 0..12001 {
            player.sample(&shared, if i < 3000 { 60.0 } else { 180.0 }, 48000.0, |e| {
                events.push(e)
            });
        }
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].velocity, 0);
        assert!(!player.active);
        assert_eq!(shared.step.load(Ordering::Relaxed), u32::MAX);
    }
}
