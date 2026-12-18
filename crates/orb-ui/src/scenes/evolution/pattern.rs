//! A four-part phrase. Grow a figure from a stable ranking of the source's
//! weak beats, answer it, then expose the unmodified loop before a new figure.
//! An edit made after START always wins, including in an inactive tail.
use super::{Plan, Snapshot};
use crate::scenes::music::rank;

impl Plan {
    fn choose(&self, layer: usize, candidates: impl Iterator<Item = usize>) -> Vec<usize> {
        let mut steps = candidates.collect::<Vec<_>>();
        let count = steps.len();
        if count == 0 {
            return steps;
        }
        let seed = rank(self.seed, layer, ((self.cycle - 1) / 4) as usize);
        steps.sort_unstable_by_key(|&i| rank(seed, layer, i));
        // At most three weak beats per layer, fewer with sparse material.
        let limit = count.div_ceil(3).min(3);
        let budget = (1 + usize::from(self.depth) / 380).min(limit);
        match self.cycle % 4 {
            1 => steps.truncate(1),
            2 => {
                if budget == 1 && count > 1 {
                    steps.rotate_left(1);
                }
                steps.truncate(budget);
            }
            _ => {
                // A related answer instead of a fresh shuffle.
                let shift = budget.min(count - 1);
                steps.rotate_left(shift);
                steps.truncate(budget.min(2));
            }
        }
        steps
    }

    fn neighbour(&self, note: u8, pool: impl Iterator<Item = u8>) -> Option<u8> {
        let root = self.root % 12;
        if self.depth < 620 || self.cycle % 4 != 2 || note % 12 == root {
            return None;
        }
        // Only borrow a note the player already used. No new pitch class,
        // octave jump or change of key, even at maximum depth.
        pool.filter(|&n| {
            n / 12 == note / 12
                && (1..=4).contains(&note.abs_diff(n))
                && self
                    .scale
                    .intervals()
                    .contains(&((n % 12 + 12 - root) % 12))
        })
        .min_by_key(|&n| n.abs_diff(note))
    }

    pub(super) fn render(&self, base: &Snapshot, live: &Snapshot) -> Snapshot {
        let mut out = live.clone();
        if self.cycle.is_multiple_of(4)
            || self.depth == 0
            || base.selected != live.selected
            || base.live_patterns != live.live_patterns
        {
            return out;
        }
        for row in 0..4 {
            let from = &base.patterns[row];
            let to = &mut out.patterns[row];
            if !self.enabled[row]
                || from.len() < 2
                || from.len() != to.len()
                || from[..2] != to[..2]
                || (row < 2 && !live.settings.synth_slots[row].tb_active())
            {
                continue;
            }
            let width = if row < 2 { 6 } else { 12 };
            let n = usize::from(from[1]).min((from.len() - 2) / width);
            let steps = || from[2..].chunks_exact(width).take(n);
            let sounding = |s: &[u8]| {
                if row < 2 {
                    s[5] == 0
                } else {
                    s[1..].iter().any(|&v| v != 0)
                }
            };
            let Some(first) = steps().position(sounding) else {
                continue;
            };
            let choices = self.choose(
                row,
                steps().enumerate().filter_map(|(i, s)| {
                    (i != first && i % 4 != 0 && sounding(s) && (row < 2 || s[1] == 0)).then_some(i)
                }),
            );
            for i in choices {
                let at = 2 + i * width;
                let step = &mut to[at..at + width];
                if step != &from[at..at + width] {
                    continue;
                }
                if row < 2 {
                    let pool = steps()
                        .filter(|s| sounding(s) && s[3..5] == step[3..5])
                        .map(|s| s[0]);
                    if let Some(note) = self.neighbour(step[0], pool) {
                        step[0] = note;
                    } else {
                        step[2] ^= 1;
                    }
                } else if row == 3
                    && let Some(v) = step[2..].iter_mut().rev().find(|v| matches!(**v, 1 | 2))
                {
                    *v = 3 - *v;
                } else {
                    step[0] = if step[0] != 0 {
                        0
                    } else if row == 2 {
                        1
                    } else {
                        2
                    };
                }
            }
        }
        for row in 0..2 {
            let from = &base.settings.synth_slots[row];
            let to = &mut out.settings.synth_slots[row];
            if !self.enabled[row + 4]
                || !to.enabled
                || !to.sequence_enabled
                || from.length != to.length
                || from.ticks_per_step() != to.ticks_per_step()
            {
                continue;
            }
            let n = from.step_count();
            let sounding = |i| from.step(i).notes != [0; 4];
            let Some(first) = (0..n).find(|&i| sounding(i)) else {
                continue;
            };
            let ticks = usize::from(from.ticks_per_step());
            let strong_beat = if ticks >= 192 { 768 } else { 192 };
            let choices = self.choose(
                4 + row,
                (0..n).filter(|&i| {
                    i != first && !(i * ticks).is_multiple_of(strong_beat) && sounding(i)
                }),
            );
            for i in choices {
                let mut step = from.step(i);
                if step != to.step(i) {
                    continue;
                }
                if step.notes[0] != 0
                    && step.notes[1..] == [0; 3]
                    && let Some(note) = self.neighbour(
                        step.notes[0],
                        (0..n).map(|j| from.step(j).notes[0]).filter(|&v| v != 0),
                    )
                {
                    step.notes[0] = note;
                } else if step.gate_steps > 1 {
                    step.gate_steps -= 1;
                } else if !sounding((i + 1) % n) && to.step((i + 1) % n).notes == [0; 4] {
                    step.gate_steps = 2;
                }
                if step != from.step(i) {
                    *to.step_mut(i) = step;
                }
            }
        }
        // Limit the whole sampler as one instrument. No new triggers and no
        // changes to the first hit, downbeats or sample identity.
        let mut candidates = Vec::new();
        for (i, from) in base.settings.lanes.iter().enumerate() {
            let to = &live.settings.lanes[i];
            if !self.enabled[i + 6]
                || to.muted
                || (live.settings.rumble.enabled
                    && usize::from(live.settings.rumble.source) == i + 3)
                || from.bars != to.bars
                || base.resources[i] != live.resources[i]
            {
                continue;
            }
            let n = (usize::from(from.bars) * 16).min(1024);
            let mut hits = from
                .steps
                .iter()
                .take(n)
                .enumerate()
                .filter(|(_, a)| **a > 0);
            hits.next();
            candidates.extend(hits.filter_map(|(j, _)| (j % 4 != 0).then_some(i * 1024 + j)));
        }
        for at in self.choose(6, candidates.into_iter()) {
            let Some(velocity) = out.settings.lanes[at / 1024].steps.get_mut(at % 1024) else {
                continue;
            };
            if *velocity != base.settings.lanes[at / 1024].steps[at % 1024] {
                continue;
            }
            let delta = 3 + (self.depth / 85) as u8;
            *velocity = if *velocity <= 100 && self.cycle % 4 != 3 || *velocity <= delta {
                velocity.saturating_add(delta).min(127)
            } else {
                *velocity - delta
            };
        }
        out
    }
}
