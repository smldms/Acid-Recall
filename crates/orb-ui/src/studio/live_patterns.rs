//! Sparse project banks for the two AcidSynth phrases and all eight sampler lanes.
//! The live sequence always stays in Settings; only dormant sequences go here.
use crate::app::App;
use orb_engine::studio::{
    Settings,
    acid_synth::{MAX_STEPS, PhraseLength, Slot, Step},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Phrase {
    at: u8,
    length: PhraseLength,
    ticks: u16,
    legacy: bool,
    old_bar_grid: bool,
    // Preserve hidden steps beyond a shortened phrase without copying the patch or voices.
    events: Vec<(u16, [u8; 4], u16)>,
}

impl Phrase {
    fn capture(at: u8, s: &Slot) -> Self {
        let events = (0..MAX_STEPS)
            .filter_map(|i| {
                let step = s.step(i);
                (step != Step::default()).then_some((i as u16, step.notes, step.gate_steps))
            })
            .collect();
        Self {
            at,
            length: s.length,
            ticks: s.step_ticks,
            old_bar_grid: matches!(s.length, PhraseLength::Bars(_))
                && s.ticks_per_step() == 48
                && s.step_ticks != 48,
            legacy: s.legacy_128_bars,
            events,
        }
    }

    fn apply(self, s: &mut Slot) {
        let mut next = Slot::default();
        next.preset = s.preset;
        next.user_preset.clone_from(&s.user_preset);
        next.enabled = s.enabled;
        next.tb_enabled = s.tb_enabled;
        next.edit_synth = s.edit_synth;
        next.sequence_enabled = s.sequence_enabled;
        next.patch = s.patch;
        next.gater = s.gater;
        next.macros = s.macros;
        next.steps = [Step::default(); 16];
        next.legacy_128_bars = self.legacy;
        next.set_step_rate(self.ticks);
        next.set_length(self.length);
        for (i, notes, gate_steps) in self.events {
            *next.step_mut(usize::from(i)) = Step { notes, gate_steps };
        }
        if self.old_bar_grid {
            next.migrate_legacy_bar_grid();
        }
        next.sanitize();
        *s = next;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SamplerPattern {
    at: u8,
    bars: [u8; 8],
    // Trim trailing silence on disk. Samples, loops, mutes and sends stay live.
    steps: [Vec<u8>; 8],
}

impl SamplerPattern {
    fn capture(at: u8, s: &Settings) -> Self {
        Self {
            at,
            bars: std::array::from_fn(|i| s.lanes[i].bars),
            steps: std::array::from_fn(|i| {
                let steps = &s.lanes[i].steps;
                steps[..steps.iter().rposition(|v| *v != 0).map_or(0, |j| j + 1)].to_vec()
            }),
        }
    }

    fn apply(self, s: &mut Settings) {
        for ((lane, bars), values) in s.lanes.iter_mut().zip(self.bars).zip(self.steps) {
            lane.bars = bars;
            lane.steps.fill(0);
            lane.steps[..values.len()].copy_from_slice(&values);
        }
    }
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub(crate) struct LivePatterns {
    pub(crate) current: [u8; 3],
    #[serde(skip)]
    bank: [u8; 3],
    synths: [Vec<Phrase>; 2],
    sampler: Vec<SamplerPattern>,
}

impl LivePatterns {
    pub(crate) fn has_short_cycles(&self) -> bool {
        self.synths.iter().flatten().any(|phrase| {
            matches!(phrase.length, PhraseLength::Steps(1..=15))
        })
    }

    pub(crate) fn is_default(&self) -> bool {
        self.current == [0; 3] && self.synths.iter().all(Vec::is_empty) && self.sampler.is_empty()
    }

    pub(crate) fn validate(&mut self) -> Result<(), String> {
        if self.current.iter().any(|&v| v > 31)
            || self.synths.iter().any(|bank| {
                bank.len() > 32
                    || bank.iter().any(|p| {
                        p.at > 31
                            || p.events.len() > MAX_STEPS
                            || p.events
                                .iter()
                                .any(|(i, _, _)| usize::from(*i) >= MAX_STEPS)
                    })
            })
            || self.sampler.len() > 32
            || self.sampler.iter().any(|p| {
                p.at > 31
                    || p.bars.iter().any(|&n| !(1..=64).contains(&n))
                    || p.steps
                        .iter()
                        .any(|steps| steps.len() > 1024 || steps.iter().any(|&v| v > 127))
            })
        {
            return Err("Invalid performance pattern bank".into());
        }
        self.bank = self.current.map(|v| v / 8);
        Ok(())
    }

    fn store(&mut self, row: usize, s: &Settings) {
        let at = self.current[row];
        if row < 2 {
            self.synths[row].retain(|p| p.at != at);
            self.synths[row].push(Phrase::capture(at, &s.synth_slots[row]));
        } else {
            self.sampler.retain(|p| p.at != at);
            self.sampler.push(SamplerPattern::capture(at, s));
        }
    }

    pub(crate) fn stash_switch(&mut self, next: [u8; 3], s: &Settings) {
        for (i, n) in next.into_iter().enumerate() {
            if n == self.current[i] || n >= 32 {
                continue;
            }
            self.store(i, s);
            self.current[i] = n;
            self.bank[i] = n / 8;
            // A recalled sequence supersedes the dormant version, even before editing.
            if i < 2 {
                self.synths[i].retain(|p| p.at != n);
            } else {
                self.sampler.retain(|p| p.at != n);
            }
        }
    }

    fn select(&mut self, row: usize, n: u8, s: &mut Settings) -> bool {
        if self.current[row] == n {
            return false;
        }
        self.store(row, s);
        self.current[row] = n;
        self.bank[row] = n / 8;
        // An unvisited pattern inherits the current groove. Changing to an empty
        // bank can never mute the stage, and edits stay independent from here on.
        if row < 2 {
            let bank = &mut self.synths[row];
            if let Some(k) = bank.iter().position(|p| p.at == n) {
                bank.swap_remove(k).apply(&mut s.synth_slots[row]);
            }
        } else if let Some(k) = self.sampler.iter().position(|p| p.at == n) {
            self.sampler.swap_remove(k).apply(s);
        }
        true
    }
}

impl App {
    pub(crate) fn stage_bank(&self, row: usize) -> (u8, Option<u8>) {
        let s = &self.studio;
        if row == 4 || (row < 2 && s.settings.synth_slots[row].enabled) {
            let i = row.min(2);
            let bank = s.live_patterns.bank[i];
            let pat = s.live_patterns.current[i];
            (bank, (pat / 8 == bank).then_some(pat % 8))
        } else {
            let state = &self.panel.rows[row];
            (state.bank, state.lit_button())
        }
    }

    pub(crate) fn stage_pattern(&mut self, row: usize, key: usize) {
        if row >= 5 || key > 8 {
            return;
        }
        let (bank, _) = self.stage_bank(row);
        let b = if key == 0 { (bank + 1) % 4 } else { bank };
        if row < 4 && (row >= 2 || self.studio.settings.synth_slots[row].tb_active()) {
            if key == 0 || self.panel.rows[row].bank != b {
                self.panel.press(
                    &format!(
                        "pattern{}.bank{}",
                        row + 1,
                        ["A", "B", "C", "D"][usize::from(b)]
                    ),
                    0.,
                );
            }
            if key != 0 {
                self.panel
                    .press(&format!("pattern{}.pattern{}", row + 1, key), 0.);
            }
        }
        if row == 4 || (row < 2 && self.studio.settings.synth_slots[row].enabled) {
            let i = row.min(2);
            self.studio.live_patterns.bank[i] = b;
            if key != 0
                && self.studio.live_patterns.select(
                    i,
                    b * 8 + key as u8 - 1,
                    &mut self.studio.settings,
                )
            {
                if i == 2 {
                    self.studio.bar = 0;
                }
                self.studio.changed();
                self.doc.modified = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;
    #[test]
    fn archived_patterns_stay_in_the_project_and_keep_the_original_bar_grid() {
        use crate::studio::project::Project;
        let mut project =
            Project::decode(include_bytes!("../../../../assets/demos/Low-Orbit.recall")).unwrap();
        let m = &mut project.metadata;
        let slot = &mut m.settings.synth_slots[1];
        slot.set_step_rate(384);
        slot.set_length(PhraseLength::Bars(128));
        slot.migrate_legacy_bar_grid();
        m.live_patterns.select(1, 31, &mut m.settings);
        m.settings.synth_slots[1].set_step_rate(96);
        let bytes = project.encode().unwrap();
        assert_eq!(&bytes[..8], b"ORB338S8");
        let mut m = Project::decode(&bytes).unwrap().metadata;
        assert_eq!(m.live_patterns.current[1], 31);
        m.live_patterns.select(1, 0, &mut m.settings);
        let slot = &mut m.settings.synth_slots[1];
        assert_eq!(slot.ticks_per_step(), 48);
        slot.set_length(PhraseLength::Steps(16));
        assert_eq!(slot.ticks_per_step(), 384);
        m.live_patterns.current[1] = 32;
        assert!(m.live_patterns.validate().is_err());
    }

    #[test]
    fn synth_and_sampler_keep_hidden_steps_and_never_switch_the_patch() {
        let mut a = App::new(Panel::new(), None);
        let slot = &mut a.studio.settings.synth_slots[0];
        slot.enabled = true;
        slot.tb_enabled = Some(false);
        slot.step_mut(112).notes[0] = 59;
        a.studio.settings.lanes[7].steps[1023] = 125;
        a.stage_pattern(0, 0);
        a.stage_pattern(0, 3);
        assert_eq!(a.panel.rows[0].pattern, 0);
        a.studio.settings.synth_slots[0].patch.cutoff = 0.1;
        a.studio.settings.synth_slots[0].step_mut(112).notes[0] = 72;
        a.stage_pattern(4, 4);
        a.studio.settings.lanes[7].steps[1023] = 90;
        let encoded = toml::to_string(&a.studio.live_patterns).unwrap();
        let mut reloaded: LivePatterns = toml::from_str(&encoded).unwrap();
        reloaded.validate().unwrap();
        a.studio.live_patterns = reloaded;
        assert_eq!(a.stage_bank(0), (1, Some(2)));
        for _ in 0..3 {
            a.stage_pattern(0, 0);
        }
        a.stage_pattern(0, 1);
        a.stage_pattern(4, 1);
        assert_eq!(a.studio.settings.synth_slots[0].step(112).notes[0], 59);
        assert_eq!(a.studio.settings.synth_slots[0].patch.cutoff, 0.1);
        assert_eq!(a.studio.settings.lanes[7].steps[1023], 125);
        a.studio.settings.synth_slots[0].tb_enabled = Some(true);
        a.stage_pattern(0, 0);
        a.stage_pattern(0, 3);
        assert_eq!(a.panel.rows[0].pattern, 10);
        a.stage_pattern(4, 4);
        assert_eq!(a.studio.settings.synth_slots[0].step(112).notes[0], 72);
        assert_eq!(a.studio.settings.lanes[7].steps[1023], 90);
    }
}
