//! Non-destructive, bar-synchronised preview. Only KEEP writes the editor's
//! pattern banks. Normal project saves and pattern switches see the originals.
mod pattern;
#[cfg(test)]
mod tests;

use super::{App, Bank, MUTATE, Scenes, Snapshot, next_tick};
use crate::{generator::Scale, link::ROW_DEVICES};
use orb_engine::studio::Settings;
use orb_player::Command;

const BAR: i64 = 768;
const RATES: [i64; 5] = [1, 2, 4, 8, 16];
const LAYERS: [&str; 14] = [
    "pattern1.steps",
    "pattern2.steps",
    "pattern3.steps",
    "pattern4.steps",
    "acidsynth1.steps",
    "acidsynth2.steps",
    "sampler1.steps",
    "sampler2.steps",
    "sampler3.steps",
    "sampler4.steps",
    "sampler5.steps",
    "sampler6.steps",
    "sampler7.steps",
    "sampler8.steps",
];

pub(super) struct Evolution {
    pub classic: bool,
    pub depth: u16,
    rate: usize,
    preview: Option<Box<Preview>>,
}

impl Default for Evolution {
    fn default() -> Self {
        Self {
            classic: false,
            depth: 420,
            rate: 1,
            preview: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Plan {
    cycle: u64,
    seed: u32,
    depth: u16,
    root: u8,
    scale: Scale,
    enabled: [bool; 14],
}

impl Plan {
    fn new(app: &App, bank: &Bank, depth: u16, cycle: u64) -> Self {
        Self {
            depth,
            cycle,
            seed: bank.seed,
            scale: app.generator.options.scale,
            root: app.generator.options.root,
            enabled: LAYERS
                .map(|id| bank.allows(super::music::group(id), MUTATE) && !bank.locked(id, MUTATE)),
        }
    }
}

// Rows touched by an overlay. Also send rows leaving the overlay, to let the
// unedited pattern through again without retriggering or changing selection.
#[derive(Clone, Copy, Default)]
struct Changes {
    native: [bool; 4],
    synth: [bool; 2],
    tails: [bool; 2],
    sampler: bool,
}

impl Changes {
    fn between(live: &Snapshot, out: &Snapshot) -> Self {
        Self {
            native: std::array::from_fn(|r| live.native(r) != out.native(r)),
            synth: std::array::from_fn(|i| {
                live.settings.synth_slots[i] != out.settings.synth_slots[i]
            }),
            tails: std::array::from_fn(|i| {
                live.patterns[i + 2][194..] != out.patterns[i + 2][194..]
            }),
            sampler: live.settings.lanes != out.settings.lanes,
        }
    }

    fn studio(self) -> bool {
        self.sampler || self.synth.contains(&true) || self.tails.contains(&true)
    }

    fn layers(self) -> [bool; 8] {
        [
            self.native[0],
            self.synth[0],
            self.native[1],
            self.synth[1],
            self.native[2] || self.tails[0],
            self.native[3] || self.tails[1],
            self.sampler,
            false,
        ]
    }

    fn commands(self, next: Self, out: &Snapshot, settings: &Settings) -> Vec<Command> {
        let mut commands = Vec::new();
        if self.studio() || next.studio() {
            commands.push(Command::StudioSettings(Box::new(
                out.audio_settings(settings),
            )));
        }
        for (i, device) in ROW_DEVICES.into_iter().enumerate() {
            if self.native[i] || next.native[i] {
                commands.push(Command::Pattern {
                    device,
                    pattern: out.selected[i],
                    bytes: out.native(i).into_boxed_slice(),
                });
            }
        }
        commands
    }
}

struct Preview {
    base: Snapshot,
    // These are the editor's latest values, not the overlay. Update the preview
    // and its queued destination when a live gesture arrives, even mid-phrase.
    seen: Settings,
    resources: [u64; 9],
    native: [Vec<u8>; 4],
    heard: Plan,
    changes: Changes,
    armed: Option<(Plan, Changes)>,
    due: i64,
    previous_tick: i64,
}

impl Preview {
    fn audible(&self, app: &App) -> Plan {
        if app.scene_ticks() >= self.due
            && let Some((next, _)) = self.armed
        {
            next
        } else {
            self.heard
        }
    }

    fn same_pattern(&self, app: &App) -> bool {
        self.base.live_patterns == app.studio.live_patterns.current
            && self.base.selected == app.panel.rows.each_ref().map(|r| r.pattern)
    }

    fn moved(&mut self, app: &App) -> bool {
        // A sound-only AcidSound update does not replace live phrase data.
        // Keep that fast path while there is no queued Settings to refresh.
        if self.armed.is_none() {
            for (known, live) in self
                .seen
                .synth_slots
                .iter_mut()
                .zip(&app.studio.settings.synth_slots)
            {
                known.patch = live.patch;
                known.gater = live.gater;
                known.macros = live.macros;
                known.preset = live.preset;
            }
        }
        self.resources != app.resources()
            || self.seen != app.studio.settings
            || self.native.iter().enumerate().any(|(i, bytes)| {
                if let Some(link) = &app.link {
                    let at = usize::from(self.base.selected[i]) * bytes.len();
                    link.patterns()[i].get(at..at + bytes.len()) != Some(bytes.as_slice())
                } else {
                    *bytes != app.panel.pattern_bytes(i)
                }
            })
    }

    fn advance(&mut self, app: &mut App, now: i64, mut next: Plan, bars: i64) -> bool {
        let mut refresh = self.moved(app) || self.heard.enabled != next.enabled;
        if now >= self.due {
            // If the UI skipped over the scheduling window, pick up the current
            // phrase once. Never replay a burst of missed transitions.
            let elapsed = (now - self.due) / (bars * BAR);
            self.due += (elapsed + 1) * bars * BAR;
            if let Some((heard, changed)) = self.armed.take() {
                self.heard = heard;
                self.changes = changed;
            } else {
                self.heard = next;
                refresh = true;
            }
            if elapsed > 0 {
                self.heard.cycle += elapsed as u64;
                refresh = true;
            }
            next.cycle = self.heard.cycle + 1;
        }
        self.previous_tick = now;
        self.heard.enabled = next.enabled;
        let mut live = None;
        if refresh {
            let input = app.capture_scene();
            self.native = std::array::from_fn(|i| app.panel.pattern_bytes(i));
            self.seen.clone_from(&app.studio.settings);
            self.resources = input.resources;
            if self.heard.cycle != 0 {
                let out = self.heard.render(&self.base, &input);
                let changed = Changes::between(&input, &out);
                if let Some(link) = &mut app.link {
                    for command in self.changes.commands(changed, &out, &app.studio.settings) {
                        link.effect_command(command);
                    }
                }
                self.changes = changed;
            }
            live = Some(input);
        }
        // Prepare in the last beat, then let the audio clock cross the boundary.
        // This transaction never contains tempo, pattern selection or mixer commands.
        if self.due - now <= 192 && (refresh || self.armed.is_none_or(|(p, _)| p != next)) {
            let input = live.unwrap_or_else(|| app.capture_scene());
            let out = next.render(&self.base, &input);
            let changed = Changes::between(&input, &out);
            if let Some(link) = &mut app.link {
                let commands = self.changes.commands(changed, &out, &app.studio.settings);
                if !link.player().schedule_scene(self.due as u64, commands) {
                    return false;
                }
            }
            self.armed = Some((next, changed));
        }
        true
    }

    fn finish(&self, app: &mut App, keep: bool) -> bool {
        if self.armed.is_some() {
            app.cancel_scene();
        }
        let armed = self.armed.map(|(_, c)| c).unwrap_or_default();
        let same = self.same_pattern(app);
        let live = app.capture_scene();
        let kept = (keep && same).then(|| self.audible(app).render(&self.base, &live));
        let out = kept.as_ref().unwrap_or(&live);
        // A bank switch can arrive between queuing the variation and the UI
        // hearing it. Restore the *old* native slot from Link's unmodified bank.
        if let Some(link) = &mut app.link {
            for (i, device) in ROW_DEVICES.into_iter().enumerate() {
                if !self.changes.native[i] && !armed.native[i] {
                    continue;
                }
                let pattern = self.base.selected[i];
                let bytes = if pattern == live.selected[i] {
                    out.native(i)
                } else {
                    let len = if i < 2 { 98 } else { 194 };
                    let at = usize::from(pattern) * len;
                    let Some(old) = link.patterns()[i].get(at..at + len) else {
                        continue;
                    };
                    old.to_vec()
                };
                link.effect_command(Command::Pattern {
                    device,
                    pattern,
                    bytes: bytes.into_boxed_slice(),
                });
            }
            if self.changes.studio() || armed.studio() {
                let restored = if kept.is_some() {
                    out.audio_settings(&app.studio.settings)
                } else {
                    app.studio.settings.clone()
                };
                link.effect_command(Command::StudioSettings(Box::new(restored)));
            }
        }
        if kept.is_none() || live == *out {
            return false;
        }
        for r in 0..4 {
            if live.native(r) != out.native(r) {
                app.panel
                    .replace_pattern(r, live.selected[r], out.native(r));
            }
        }
        if Changes::between(&live, out).studio() {
            app.studio.settings = out.audio_settings(&app.studio.settings);
        }
        true
    }
}

impl Evolution {
    pub(super) fn bars(&self) -> i64 {
        RATES[self.rate]
    }
    pub(super) fn active(&self) -> bool {
        self.preview.is_some()
    }
    pub(super) fn layers(&self) -> [bool; 8] {
        self.preview
            .as_ref()
            .map_or([false; 8], |p| p.changes.layers())
    }
    pub(super) fn status(&self, now: i64) -> String {
        if let Some(p) = &self.preview {
            let phase = if p.heard.cycle == 0 {
                "ARMED"
            } else {
                ["BASE", "BUILD", "PEAK", "ANSWER"][(p.heard.cycle % 4) as usize]
            };
            let beats = (p.due - now).max(0) as f64 / 192.;
            format!("{phase}   ·   {beats:.1} beats")
        } else {
            "Preview  ·  KEEP to write".into()
        }
    }
    pub(super) fn step_rate(&mut self, app: &mut App) {
        self.rate = (self.rate + 1) % RATES.len();
        // An armed boundary is already the next downbeat, and may even
        // have crossed on the audio thread just ahead of this frame.
        if let Some(p) = &mut self.preview
            && p.armed.is_none()
        {
            p.due = next_tick(app.scene_ticks(), BAR, true);
        }
    }

    pub(super) fn capture(&self, app: &App) -> Snapshot {
        let live = app.capture_scene();
        if let Some(p) = &self.preview {
            p.audible(app).render(&p.base, &live)
        } else {
            live
        }
    }
}

impl Scenes {
    pub(super) fn stop_evolution(&mut self, app: &mut App, keep: bool) {
        if let Some(preview) = self.evolution.preview.take() {
            self.notice.clear();
            if preview.finish(app, keep) {
                self.undo_keep = None;
                self.modified = true;
                Self::mark(app);
                self.notice = "Variation kept in the current patterns".into();
            } else if keep {
                self.notice = "No variation to keep".into();
            }
        }
    }

    pub(super) fn toggle_evolution(&mut self, app: &mut App) {
        self.evolution.classic = false;
        if self.evolution.active() {
            self.stop_evolution(app, false);
        } else if !app.panel.transport.playing {
            self.notice = "Start playback for EVOLVE".into();
        } else if self.pending.is_some()
            || self.temp.is_some()
            || self.auto.is_some()
            || self.change_due.is_some()
            || self.phrase_due.is_some()
        {
            self.notice = "Finish Recall / Morph first".into();
        } else if self.reference.is_some() || self.chaos.is_some() {
            self.notice = "Keep or reset Mutate / Chaos first".into();
        } else {
            let now = app.scene_ticks();
            let base = app.capture_scene();
            if let Err(message) = base.validate() {
                self.notice = message;
                return;
            }
            self.notice.clear();
            self.evolution.preview = Some(Box::new(Preview {
                native: std::array::from_fn(|i| app.panel.pattern_bytes(i)),
                seen: app.studio.settings.clone(),
                resources: base.resources,
                base,
                heard: Plan::new(app, &self.bank, self.evolution.depth, 0),
                changes: Changes::default(),
                armed: None,
                previous_tick: now,
                due: next_tick(now, BAR, true),
            }));
        }
    }
}

impl App {
    // At the end of the editor frame, after MIDI, pattern selection, Link sync
    // and Studio settings. A stale selection must never enter a new bank.
    pub(crate) fn update_evolution(&mut self) {
        if !self.scenes.evolution.active() {
            return;
        }
        let mut scenes = std::mem::take(&mut self.scenes);
        let now = self.scene_ticks();
        let bars = scenes.evolution.bars();
        let p = scenes.evolution.preview.as_mut().unwrap();
        if !self.panel.transport.playing || now < p.previous_tick || !p.same_pattern(self) {
            scenes.stop_evolution(self, false);
        } else {
            let next = Plan::new(
                self,
                &scenes.bank,
                scenes.evolution.depth,
                p.heard.cycle + 1,
            );
            if !p.advance(self, now, next, bars) {
                scenes.stop_evolution(self, false);
                scenes.notice = "Preview stopped. Queue busy".into();
            }
        }
        self.scenes = scenes;
    }
}
