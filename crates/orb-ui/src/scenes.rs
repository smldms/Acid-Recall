//! Scene state on the UI thread. Only validated musical data crosses into the renderer.
//! No audio buffers, clock, global output level or performance pad state is captured.
mod evolution;
mod music;
mod view;

use crate::{app::App, snapshot::Snapshot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const QUANT: [i64; 6] = [0, 192, 768, 3072, 6144, 12288];
const BARS: [i64; 6] = [1, 2, 4, 8, 16, 32];
const NAMES: [&str; 8] = ["TB A", "SYN A", "TB B", "SYN B", "808", "909", "SMP", "FX"];
const ROWS: [usize; 5] = [0, 2, 4, 5, 6];
const RECALL: u8 = 1;
const MUTATE: u8 = 2;
const MORPH: u8 = 4;
const ALL: u8 = RECALL | MUTATE | MORPH;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    slot: usize,
    scene: Box<Snapshot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Bank {
    entries: Vec<Entry>,
    names: [String; 8],
    quant: usize,
    targets: [bool; 8],
    locks: [u8; 8],
    protected: BTreeMap<String, u8>,
    guards: Guard,
    seed: u32,
    mode: Mode,
    ends: [usize; 2],
    bars: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Guard {
    kick: bool,
    root: bool,
    scale: bool,
    register: bool,
    density: bool,
    groove: bool,
}

impl Default for Guard {
    fn default() -> Self {
        Self {
            kick: true,
            root: true,
            scale: true,
            register: true,
            density: false,
            groove: false,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
enum Mode {
    Sound,
    Pattern,
    #[default]
    Full,
}

impl Default for Bank {
    fn default() -> Self {
        Self {
            entries: vec![],
            names: Default::default(),
            quant: 2,
            targets: [true; 8],
            locks: [0; 8],
            protected: BTreeMap::new(),
            guards: Guard::default(),
            seed: 24791,
            mode: Mode::Full,
            ends: [0, 1],
            bars: 2,
        }
    }
}

impl Bank {
    pub(crate) fn has_names(&self) -> bool {
        self.names.iter().any(|name| !name.is_empty())
    }

    pub(crate) fn set_name(&mut self, index: usize, name: &str) {
        if let Some(label) = self.names.get_mut(index) {
            *label = name.chars().filter(|c| !c.is_control()).take(18).collect();
        }
    }

    pub(crate) fn snapshots_mut(&mut self) -> impl Iterator<Item = &mut Snapshot> {
        self.entries.iter_mut().map(|e| e.scene.as_mut())
    }

    pub(crate) fn snapshots(&self) -> impl Iterator<Item = &Snapshot> {
        self.entries.iter().map(|e| e.scene.as_ref())
    }

    pub(crate) fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub(crate) fn sanitize(&mut self) {
        let mut used = [false; 8];
        self.entries.retain_mut(|e| {
            if e.slot >= 8 || used[e.slot] {
                return false;
            }
            used[e.slot] = true;
            e.scene.sanitize();
            true
        });
        for i in 0..self.names.len() {
            let name = std::mem::take(&mut self.names[i]);
            self.set_name(i, &name);
        }
        self.quant = self.quant.min(5);
        self.bars = self.bars.min(5);
        self.ends = self.ends.map(|n| n.min(7));
        self.locks = self.locks.map(|v| v & ALL);
        self.protected.retain(|k, v| {
            *v &= ALL;
            k.len() <= 128 && *v != 0
        });
    }

    fn slot(&self, n: usize) -> Option<&Snapshot> {
        self.entries
            .iter()
            .find(|e| e.slot == n)
            .map(|e| e.scene.as_ref())
    }

    fn write(&mut self, n: usize, scene: Box<Snapshot>) -> Option<Box<Snapshot>> {
        if let Some(e) = self.entries.iter_mut().find(|e| e.slot == n) {
            Some(std::mem::replace(&mut e.scene, scene))
        } else {
            self.entries.push(Entry { slot: n, scene });
            None
        }
    }

    fn allows(&self, group: usize, op: u8) -> bool {
        self.targets[group] && self.locks[group] & op == 0
    }

    fn locked(&self, id: &str, op: u8) -> bool {
        self.protected.get(id).is_some_and(|mask| mask & op != 0)
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Store {
    #[default]
    Idle,
    Armed,
    Replace(usize),
}

struct Pending {
    source: Box<Snapshot>,
    assets: [u64; 9],
    due: i64,
    scene: Box<Snapshot>,
    slot: Option<usize>,
    temp: bool,
    before: Option<(Box<Snapshot>, Option<usize>)>,
    restore: bool,
}

struct Auto {
    start: i64,
    length: i64,
    from: u16,
    to: u16,
}

#[derive(Default)]
pub(crate) struct Scenes {
    pub(crate) bank: Bank,
    evolution: evolution::Evolution,
    selected: usize,
    active: Option<usize>,
    modified: bool,
    last_check: f64,
    store: Store,
    undo_store: Option<(usize, Box<Snapshot>)>,
    pending: Option<Pending>,
    temp: Option<(Box<Snapshot>, Option<usize>)>,
    temp_down: bool,
    morph: u16,
    amount: u16,
    auto: Option<Auto>,
    reference: Option<Box<Snapshot>>,
    chaos: Option<([Vec<u8>; 2], u16)>,
    undo_keep: Option<Box<Snapshot>>,
    change_due: Option<i64>,
    phrase_due: Option<i64>,
    needs_morph: bool,
    // A performer's edits ride on top of the next interpolated base. Never
    // store this transient layer in the project or replay it on Recall.
    rides: [Option<f32>; 16],
    notice: String,
    options: bool,
    target_group: usize,
}

fn next_tick(now: i64, division: i64, playing: bool) -> i64 {
    if !playing || division == 0 {
        now
    } else {
        now + division - now.rem_euclid(division)
    }
}

impl Scenes {
    pub(crate) fn reset(&mut self, bank: Bank) {
        *self = Self {
            bank,
            ..Self::default()
        };
    }

    fn mark(app: &mut App) {
        app.doc.modified = true;
        app.studio.changed();
    }

    fn select(&mut self, app: &mut App, n: usize) {
        self.selected = n;
        self.notice.clear();
        match self.store {
            Store::Idle => return,
            Store::Replace(slot) if slot == n => (),
            _ if self.bank.slot(n).is_some() => {
                self.store = Store::Replace(n);
                self.notice = format!("Confirm overwrite • press {} again", n + 1);
                return;
            }
            _ => (),
        }
        let scene = Box::new(self.evolution.capture(app));
        self.undo_store = self.bank.write(n, scene).map(|s| (n, s));
        self.active = Some(n);
        self.store = Store::Idle;
        self.modified = false;
        Self::mark(app);
    }

    fn cancel(&mut self, app: &mut App) {
        self.stop_evolution(app, false);
        self.store = Store::Idle;
        self.auto = None;
        self.notice.clear();
        if self.pending.take().is_some() {
            app.cancel_scene();
        }
        if self.temp.is_some() {
            self.temp_down = false;
            self.return_temp(app);
        }
    }

    fn request(&mut self, app: &mut App, temp: bool) {
        self.store = Store::Idle;
        let Some(scene) = self.bank.slot(self.selected) else {
            self.notice = "Empty memory".into();
            return;
        };
        self.schedule(
            app,
            Box::new(scene.clone()),
            Some(self.selected),
            temp,
            false,
        );
    }

    fn return_temp(&mut self, app: &mut App) {
        if self.pending.as_ref().is_some_and(|p| p.temp) {
            self.pending = None;
            app.cancel_scene();
            return;
        }
        if let Some((scene, slot)) = self.temp.take() {
            self.schedule(app, scene, slot, false, true);
        }
    }

    fn schedule(
        &mut self,
        app: &mut App,
        source: Box<Snapshot>,
        slot: Option<usize>,
        temp: bool,
        restore: bool,
    ) {
        self.stop_evolution(app, false);
        if self.pending.take().is_some() {
            app.cancel_scene();
        }
        self.notice.clear();
        let live = app.capture_scene();
        let scene = Box::new(self.bank.mask(&live, &source, Mode::Full, RECALL));
        let now = app.scene_ticks();
        let due = next_tick(now, QUANT[self.bank.quant], app.panel.transport.playing);
        if due > now
            && let Err(error) = app.arm_scene(&scene, due)
        {
            self.notice = error;
            return;
        }
        self.auto = None;
        self.change_due = None;
        self.phrase_due = None;
        self.needs_morph = false;
        self.pending = Some(Pending {
            due,
            source,
            assets: live.resources,
            scene,
            slot,
            temp,
            before: temp.then(|| (Box::new(live), self.active)),
            restore,
        });
        self.commit_pending(app, now);
    }

    // Refresh queued destinations while transport runs. A target deselected before
    // the beat is never allowed to jump back to its value when RECALL was pressed.
    fn remask(&mut self, app: &mut App) {
        let Some(p) = self.pending.as_mut() else {
            return;
        };
        let now = app.scene_ticks();
        if now >= p.due {
            return;
        }
        let live = app.capture_scene();
        if let Some(i) = p
            .assets
            .iter()
            .zip(live.resources)
            .position(|(a, b)| *a != b)
        {
            app.cancel_scene();
            self.pending = None;
            self.notice = if i < 8 {
                format!("Sample {} changed. Recall cancelled", i + 1)
            } else {
                "Space IR changed. Recall cancelled".into()
            };
            return;
        }
        let masked = self.bank.mask(&live, &p.source, Mode::Full, RECALL);
        if p.temp {
            p.before = Some((Box::new(live), self.active));
        }
        if masked != *p.scene {
            app.cancel_scene();
            if let Err(message) = app.arm_scene(&masked, p.due) {
                self.pending = None;
                self.notice = message;
                return;
            }
            *p.scene = masked;
        }
    }

    fn commit_pending(&mut self, app: &mut App, now: i64) {
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.due <= now || !app.panel.transport.playing)
            && let Some(p) = self.pending.take()
        {
            if p.due > now {
                app.cancel_scene();
            }
            let was = p.before;
            match app.apply_scene(&p.scene) {
                Ok(()) => {
                    self.temp = was;
                    self.rides = [None; 16];
                    if !p.temp && !p.restore {
                        if p.slot == Some(self.bank.ends[0]) {
                            self.morph = 0;
                        } else if p.slot == Some(self.bank.ends[1]) {
                            self.morph = 1000;
                        }
                    }
                    self.active = p.slot;
                    self.modified = p.restore;
                    self.reference = None;
                    self.undo_keep = None;
                    self.chaos = None;
                    self.amount = 0;
                    self.auto = None;
                    self.change_due = None;
                    self.phrase_due = None;
                    self.needs_morph = false;
                    app.rearm_performance_pickup();
                    Self::mark(app);
                }
                Err(error) => self.notice = error,
            }
        }
    }

    fn ready(&mut self) -> bool {
        let [a, b] = self.bank.ends;
        if a == b || self.bank.slot(a).is_none() || self.bank.slot(b).is_none() {
            self.notice = "Choose two filled memories".into();
            false
        } else {
            self.notice.clear();
            true
        }
    }

    pub(crate) fn touch_macro(&mut self, index: usize, value: f32) {
        if self.auto.is_some()
            || self.needs_morph
            || self.morph > 0 && self.morph < 1000
            || self.rides[index].is_some()
        {
            self.rides[index] = Some(value.clamp(0., 1.));
        }
    }

    fn move_fader(&mut self, app: &mut App, value: u16) {
        self.auto = None;
        if !self.ready() {
            return;
        }
        self.stop_evolution(app, false);
        self.evolution.classic = true;
        self.morph = value.min(1000);
        self.needs_morph = true;
        self.defer_change(app);
    }

    fn change_amount(&mut self, app: &mut App, value: u16) {
        if self.evolution.active() && value == 0 {
            return;
        }
        self.stop_evolution(app, false);
        if self.reference.is_none() && value != 0 {
            let mut base = app.capture_scene();
            if let Some((drums, _)) = &self.chaos {
                base.patterns[2..].clone_from_slice(drums);
            }
            self.reference = Some(Box::new(base));
        }
        self.amount = value.min(1000);
        self.defer_change(app);
    }

    fn defer_change(&mut self, app: &App) {
        let tick = app.scene_ticks();
        self.change_due
            .get_or_insert_with(|| next_tick(tick, 48, app.panel.transport.playing));
    }

    fn keep(&mut self, app: &mut App) {
        if self.reference.is_none() {
            return;
        }
        if self.change_due.is_some() {
            self.transform(app, true);
        }
        self.undo_keep = self.reference.take();
        self.amount = 0;
        self.change_due = None;
        Self::mark(app);
    }

    fn flip(&mut self, app: &mut App) {
        self.bank.ends.swap(0, 1);
        self.morph = 1000 - self.morph;
        if let Some(a) = &mut self.auto {
            a.from = 1000 - a.from;
            a.to = 1000 - a.to;
        }
        Self::mark(app);
    }

    fn transform(&mut self, app: &mut App, phrase: bool) {
        let current = app.capture_scene();
        let mut dest = current.clone();
        if self.needs_morph {
            let [a, b] = self.bank.ends;
            if let (Some(left), Some(right)) = (self.bank.slot(a.min(b)), self.bank.slot(a.max(b)))
            {
                let t = if a < b { self.morph } else { 1000 - self.morph };
                let blend = music::morph(left, right, t);
                let mut merged = self.bank.mask(&current, &blend, self.bank.mode, MORPH);
                if !phrase && music::defer_discrete(&mut merged, &current) {
                    self.phrase_due
                        .get_or_insert_with(|| next_tick(app.scene_ticks(), 768, true));
                } else {
                    self.phrase_due = None;
                }
                dest = merged;
                if self.amount != 0 && self.bank.mode != Mode::Sound {
                    self.reference = Some(Box::new(dest.clone()));
                }
            }
        }
        if let Some(base) = &self.reference {
            let mutation = music::mutate(base, &self.bank, self.amount, &app.generator.options);
            dest = self.bank.mask(&dest, &mutation, Mode::Pattern, MUTATE);
        }
        if let Some((base, amount)) = &mut self.chaos {
            if self.reference.is_some() || self.needs_morph && self.bank.mode != Mode::Sound {
                base.clone_from_slice(&dest.patterns[2..]);
            }
            for (i, p) in base.iter().enumerate() {
                if self.bank.allows(i + 4, MUTATE)
                    && !self.bank.locked(&format!("pattern{}.steps", i + 3), MUTATE)
                {
                    dest.patterns[i + 2] = music::chaos(p, *amount, &self.bank, i);
                }
            }
            if *amount == 0 {
                self.chaos = None;
            }
        }
        if current != dest {
            match app.apply_scene(&dest) {
                Ok(()) => {
                    if self.needs_morph
                        && self.bank.mode != Mode::Pattern
                        && self.bank.allows(7, MORPH)
                        && self.rides.iter().any(Option::is_some)
                    {
                        // Read the new Studio values, not the previous display frame.
                        app.studio_mirror();
                        for (slot, gesture) in self.rides.iter().enumerate() {
                            if let Some(value) = gesture {
                                app.drive_macro(slot, *value, Some(&self.bank));
                            }
                        }
                    }
                    Self::mark(app);
                    self.modified = true;
                }
                Err(error) => {
                    self.notice = error;
                    self.auto = None;
                }
            }
        }
        self.needs_morph = self.phrase_due.is_some();
        if self.amount == 0 {
            self.reference = None;
        }
    }

    fn update(&mut self, app: &mut App, ui: &eframe::egui::Ui) {
        let now = app.scene_ticks();
        let playing = app.panel.transport.playing;
        self.commit_pending(app, now);
        if let Some(auto) = &self.auto {
            let t = ((now - auto.start) as f64 / auto.length as f64).clamp(0.0, 1.0);
            let f = (auto.from as f64 + (auto.to as f64 - auto.from as f64) * t).round() as u16;
            if self.morph != f {
                self.morph = f;
                self.needs_morph = true;
                self.change_due.get_or_insert(now);
            }
            if t >= 1.0 {
                self.auto = None;
            }
        }
        let phrase = !playing || self.phrase_due.is_some_and(|due| due <= now);
        if self.change_due.is_some_and(|due| !playing || due <= now)
            || (phrase && self.phrase_due.is_some())
        {
            self.change_due = None;
            self.transform(app, phrase);
            if self.auto.is_some() {
                self.defer_change(app);
            }
        }
        if self.evolution.active()
            || self.pending.is_some()
            || self.auto.is_some()
            || self.change_due.is_some()
            || self.phrase_due.is_some()
        {
            ui.ctx().request_repaint();
        }
        let time = ui.input(|i| i.time);
        if time - self.last_check > 0.25
            && let Some(scene) = self.active.and_then(|n| self.bank.slot(n))
        {
            self.modified = self.evolution.capture(app) != *scene;
            self.last_check = time;
        }
    }

    fn action(&mut self, app: &mut App, id: &str, value: f32) {
        let n = (value.clamp(0.0, 1.0) * 1000.0).round() as u16;
        match id {
            "scene.depth" => self.evolution.depth = n,
            "scene.morph" => self.move_fader(app, n),
            "scene.mutate" => self.change_amount(app, n),
            _ if value < 0.5 => (),
            "scene.evolve" => self.toggle_evolution(app),
            "scene.rate" => self.evolution.step_rate(app),
            "scene.store" => {
                self.store = if self.store == Store::Idle {
                    Store::Armed
                } else {
                    Store::Idle
                };
                self.notice.clear();
            }
            "scene.recall" => self.request(app, false),
            "scene.new" => {
                self.bank.seed = self
                    .bank
                    .seed
                    .wrapping_mul(1664525)
                    .wrapping_add(1013904223);
                if self.amount > 0 {
                    self.defer_change(app);
                }
                Self::mark(app);
            }
            "scene.keep" if self.evolution.active() => self.stop_evolution(app, true),
            "scene.reset" if self.evolution.active() => self.stop_evolution(app, false),
            "scene.keep" => self.keep(app),
            "scene.reset" => self.change_amount(app, 0),
            _ => {
                if let Some(index) = id
                    .strip_prefix("scene.")
                    .and_then(|s| s.parse::<usize>().ok())
                    && (1..=8).contains(&index)
                {
                    self.select(app, index - 1);
                }
            }
        }
    }
}

impl Bank {
    pub(crate) fn performance_locked(&self, id: &str) -> bool {
        self.locked(id, ALL) || self.locks[music::group(id)] != 0
    }
}

impl App {
    pub(crate) fn performance_locked(&self, id: &str) -> bool {
        self.scenes.bank.performance_locked(id)
    }

    pub(crate) fn scene_chaos(&mut self, amount: f32) {
        let n = (amount.clamp(0., 1.) * 1000.).round() as u16;
        if self.scenes.evolution.active() {
            if n == 0 {
                return;
            }
            let mut scenes = std::mem::take(&mut self.scenes);
            scenes.stop_evolution(self, false);
            self.scenes = scenes;
        }
        if let Some((_, v)) = &mut self.scenes.chaos {
            *v = n;
        } else if n != 0 {
            self.scenes.chaos = Some((
                std::array::from_fn(|i| {
                    self.drum_pattern_bytes(i + 2, self.panel.rows[i + 2].pattern)
                }),
                n,
            ));
        }
        let due = next_tick(self.scene_ticks(), 48, self.panel.transport.playing);
        self.scenes.change_due.get_or_insert(due);
    }

    pub(crate) fn scene_midi(&mut self, id: &str, value: f32) {
        let mut scenes = std::mem::take(&mut self.scenes);
        scenes.action(self, id, value);
        self.scenes = scenes;
    }

    pub(crate) fn scene_midi_value(&self, id: &str) -> f32 {
        match id {
            "scene.depth" => self.scenes.evolution.depth as f32 / 1000.0,
            "scene.morph" => self.scenes.morph as f32 / 1000.0,
            "scene.mutate" => self.scenes.amount as f32 / 1000.0,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;
    fn scene() -> Snapshot {
        App::new(Panel::new(), None).capture_scene()
    }

    #[test]
    fn custom_tr_voices_follow_sound_and_machine_locks_and_morph_their_trims() {
        let live = scene();
        let mut next = live.clone();
        for kit in &mut next.settings.kits {
            let kit = std::sync::Arc::make_mut(kit);
            kit.impact = 110;
            let lane = &mut kit.lanes[8];
            lane.delay_ms = 24;
            lane.delay_send = 94;
            lane.tune = -12;
            lane.decay = 81;
            lane.source = 4;
        }
        let mut bank = Bank::default();
        bank.targets[4] = false;
        bank.protected.insert("studio.tr909.8.delay".into(), RECALL);
        let full = bank.mask(&live, &next, Mode::Full, RECALL);
        assert_eq!(full.settings.kits[0], live.settings.kits[0]);
        let lane = &full.settings.kits[1].lanes[8];
        assert_eq!((lane.delay_ms, lane.tune, lane.source), (0, -12, 4));
        assert_eq!(lane.delay_send, 94);
        assert_eq!(full.settings.kits[1].impact, 110);
        bank.protected.insert("studio.tr909.8.delay_send".into(), RECALL);
        bank.protected.insert("studio.tr909.1.impact".into(), RECALL);
        let full = bank.mask(&live, &next, Mode::Full, RECALL);
        assert_eq!(full.settings.kits[1].lanes[8].delay_send, 0);
        assert_eq!(full.settings.kits[1].impact, 0);
        let pattern = bank.mask(&live, &next, Mode::Pattern, RECALL);
        assert_eq!(pattern.settings.kits, live.settings.kits);
        let half = music::morph(&live, &next, 500);
        let lane = &half.settings.kits[1].lanes[8];
        assert_eq!((lane.delay_ms, lane.tune, lane.decay), (12, -6, 104));
        assert_eq!(lane.delay_send, 47);
        assert_eq!(half.settings.kits[1].impact, 55);
    }

    #[test]
    fn iron_scene_only_changes_targeted_voices_and_requires_a_new_reader() {
        use crate::studio::project::Project;
        let live = scene();
        let mut other = live.clone();
        // The legacy fixture predates factory level trims.
        for slot in &mut other.settings.synth_slots { slot.patch.trim_db = 0.0; }
        other.settings.iron = [true; 2];
        other.settings.hat_tail = [3, 55];
        other.settings.drive_model = 2;
        let mut bank = Bank::default();
        bank.targets[4] = false;
        bank.protected.insert("studio.ride909".into(), RECALL);
        let result = bank.mask(&live, &other, Mode::Full, RECALL);
        assert_eq!(result.settings.iron, [false, true]);
        assert_eq!(result.settings.hat_tail, [127; 2]);
        assert_eq!(result.settings.drive_model, 2);
        let mut project =
            Project::decode(include_bytes!("../../../assets/demos/Foundry-Live-137.recall")).unwrap();
        assert_eq!(project.metadata.settings.iron, [false; 2]);
        assert_eq!(project.metadata.settings.hat_tail, [127; 2]);
        assert_eq!(project.metadata.settings.drive_model, 0);
        bank.write(0, Box::new(other));
        project.metadata.scenes = bank;
        let portable = project.encode().unwrap();
        assert!(portable.starts_with(b"ORB338SA"));
        assert_eq!(Project::decode(&portable).unwrap().metadata.scenes, project.metadata.scenes);
    }

    #[test]
    fn eight_memories_keep_seed_resources_macro_and_notes_on_disk() {
        let mut bank = Bank::default();
        for n in 0..8 {
            let mut s = scene();
            // The legacy fixture predates factory level trims.
            for slot in &mut s.settings.synth_slots { slot.patch.trim_db = 0.0; }
            s.seed = u64::MAX - n as u64;
            s.resources[n] = 123;
            s.macros.values[n] = 0.32;
            s.patterns[1][2] = n as u8;
            s.settings.rumble.enabled = n % 2 == 0;
            s.settings.synth_slots[0].step_mut(3).notes = [35, 42, 0, 0];
            bank.write(n, Box::new(s));
        }
        bank.set_name(2, "Souterrain");
        let text = toml::to_string(&bank).unwrap();
        assert!(text.len() < 4 * 1024 * 1024);
        let restored: Bank = toml::from_str(&text).unwrap();
        assert_eq!(restored, bank);
        assert!(restored.snapshots().all(|s| s.validate().is_ok()));

        use crate::studio::project::Project;
        let mut project =
            Project::decode(include_bytes!("../../../assets/demos/Low-Orbit.recall")).unwrap();
        project.metadata.scenes = bank;
        let portable = project.encode().unwrap();
        assert!(portable.starts_with(b"ORB338S9"));
        let loaded = Project::decode(&portable).unwrap();
        assert_eq!(loaded.metadata.scenes, restored);
        assert_eq!(loaded.song, project.song);
    }

    #[test]
    fn no_recall_of_transport_or_master_and_overwrite_needs_confirmation() {
        let mut app = App::new(Panel::new(), None);
        let mut s = Scenes::default();
        app.panel.transport.tempo = 145_000;
        app.panel.adopt("master.fader", 70);
        app.studio.settings.synth_slots[0].set_synth_active(true);
        s.action(&mut app, "scene.store", 1.);
        s.select(&mut app, 1);
        app.studio.settings.synth_slots[0].set_synth_active(false);
        s.action(&mut app, "scene.store", 1.);
        s.select(&mut app, 1);
        assert!(s.bank.slot(1).unwrap().settings.synth_slots[0].enabled);
        s.cancel(&mut app);
        app.panel.transport.tempo = 158_000;
        app.panel.adopt("master.fader", 21);
        let master = app.panel.value("master.fader");
        app.panel.transport.playing = true;
        app.panel.transport.position = 732;
        s.request(&mut app, false);
        assert_eq!(s.pending.as_ref().unwrap().due, 768);
        s.commit_pending(&mut app, 767);
        assert!(!app.studio.settings.synth_slots[0].enabled);
        s.commit_pending(&mut app, 768);
        assert!(app.studio.settings.synth_slots[0].enabled);
        assert_eq!(app.panel.transport.tempo, 158_000);
        assert_eq!(app.panel.value("master.fader"), master);
    }

    #[test]
    fn temp_cancels_before_bar_or_restores_unsaved_work_on_release() {
        let mut app = App::new(Panel::new(), None);
        let mut s = Scenes::default();
        app.studio.settings.return_gain = 0.23;
        s.bank.write(0, Box::new(app.capture_scene()));
        app.studio.settings.return_gain = 0.72;
        app.panel.transport.playing = true;
        s.request(&mut app, true);
        s.return_temp(&mut app);
        assert!(s.pending.is_none());
        s.request(&mut app, true);
        s.commit_pending(&mut app, 768);
        assert_eq!(app.studio.settings.return_gain, 0.23);
        app.panel.press("master.comp", 0.);
        app.panel.transport.position = 770;
        s.return_temp(&mut app);
        assert_eq!(s.pending.as_ref().unwrap().due, 1536);
        s.commit_pending(&mut app, 1536);
        assert_eq!(app.studio.settings.return_gain, 0.72);
        assert!(app.panel.toggle_on("master.comp"));
    }

    #[test]
    fn missing_wave_never_partially_applies_a_scene() {
        let mut app = App::new(Panel::new(), None);
        let original = app.capture_scene();
        let mut dest = original.clone();
        dest.resources[0] = 4321;
        dest.settings.return_gain = 0.001;
        let mut s = Scenes::default();
        s.bank.write(0, Box::new(dest));
        s.request(&mut app, false);
        assert!(!s.notice.is_empty());
        assert_eq!(app.capture_scene(), original);
    }

    #[test]
    fn locks_override_target_including_joint_tb_and_syn_channels() {
        let live = scene();
        let mut other = live.clone();
        other.settings.synth_slots[0].set_synth_active(true);
        other.settings.synth_slots[0].tb_enabled = Some(false);
        other.settings.synth_slots[0].patch.cutoff = 0.86;
        other.settings.rumble.enabled = true;
        other.settings.lanes[1].gain = 0.001;
        other.patterns[0][2] = 6;
        let mut b = Bank::default();
        b.locks[0] = ALL;
        b.protected.insert("acidsynth1.cutoff".into(), RECALL);
        b.protected.insert("sampler2.level".into(), RECALL);
        let r = b.mask(&live, &other, Mode::Full, RECALL);
        assert!(r.settings.synth_slots[0].enabled && r.settings.synth_slots[0].tb_active());
        assert_eq!(r.patterns[0], live.patterns[0]);
        assert_eq!(
            r.settings.synth_slots[0].patch.cutoff,
            live.settings.synth_slots[0].patch.cutoff
        );
        assert_eq!(r.settings.lanes[1].gain, live.settings.lanes[1].gain);
        assert!(r.settings.rumble.enabled);
        let r = b.mask(&live, &other, Mode::Full, MORPH);
        assert_eq!(r.settings.synth_slots[0].patch.cutoff, 0.86);
    }

    #[test]
    fn mutate_is_reversible_and_never_steals_a_locked_kick_or_its_accent() {
        let mut s = scene();
        s.patterns[3][1] = 64;
        for (i, p) in s.patterns[3][2..].chunks_exact_mut(12).enumerate() {
            p[1] = if i % 4 == 0 { 2 } else { 0 };
            p[0] = 1;
            p[9] = 1;
        }
        let b = Bank::default();
        let options = crate::generator::Options::default();
        let change = |n| music::mutate(&s, &b, n, &options);
        let a = change(200);
        let mid = change(700);
        assert_ne!(mid.patterns[3], a.patterns[3]);
        assert_eq!(a, change(200));
        assert_eq!(change(0), s);
        let full = change(1000);
        for (x, y) in s.patterns[3][2..]
            .chunks_exact(12)
            .zip(full.patterns[3][2..].chunks_exact(12))
        {
            assert_eq!(x[1], y[1]);
            if x[1] != 0 {
                assert_eq!(x[0], y[0]);
            }
        }
    }

    #[test]
    fn split_morph_exact_endpoints_log_frequency_and_flip() {
        let mut a = scene();
        a.settings.low_cut = 20.;
        let mut b = a.clone();
        b.settings.low_cut = 2000.;
        b.patterns[0][2] = 9;
        b.settings.rumble.values[0] = 0.99;
        assert_eq!(music::morph(&a, &b, 0), a);
        assert_eq!(music::morph(&a, &b, 1000), b);
        assert!((music::morph(&a, &b, 500).settings.low_cut - 200.).abs() < 1e-6);
        let bank = Bank::default();
        assert_eq!(
            bank.mask(&a, &b, Mode::Sound, MORPH).patterns[0],
            a.patterns[0]
        );
        assert_eq!(
            bank.mask(&a, &b, Mode::Pattern, MORPH).settings.low_cut,
            20.
        );
        let mut app = App::new(Panel::new(), None);
        let mut s = Scenes::default();
        s.bank.write(0, Box::new(a));
        s.bank.write(1, Box::new(b));
        s.move_fader(&mut app, 420);
        s.transform(&mut app, true);
        let before = app.capture_scene();
        s.flip(&mut app);
        s.move_fader(&mut app, 580);
        s.transform(&mut app, true);
        assert_eq!(app.capture_scene(), before);
    }

    #[test]
    fn recheck_targets_and_resources_before_a_quantized_recall() {
        let mut app = App::new(Panel::new(), None);
        let mut s = Scenes::default();
        let mut dest = app.capture_scene();
        dest.settings.return_gain = 0.85;
        s.bank.write(0, Box::new(dest));
        app.panel.transport.playing = true;
        s.request(&mut app, false);
        s.bank.locks[7] = ALL;
        app.studio.settings.return_gain = 0.42;
        s.remask(&mut app);
        s.commit_pending(&mut app, 768);
        assert_eq!(app.studio.settings.return_gain, 0.42);
        s.request(&mut app, false);
        app.studio.waves[0] = Some(std::sync::Arc::new(orb_engine::studio::audio_file::Wave {
            frames: vec![[0.12, 0.04]],
        }));
        s.remask(&mut app);
        assert!(s.pending.is_none());
        assert!(s.notice.contains("changed"));
    }

    #[test]
    fn chaos_only_changes_percussion_and_recovers_the_original() {
        let mut app = App::new(Panel::new(), None);
        app.panel.steps808[1][0] = true;
        app.panel.steps909[1][4] = 2;
        let before = app.capture_scene();
        app.scene_chaos(1.0);
        let mut s = std::mem::take(&mut app.scenes);
        s.transform(&mut app, true);
        let after = app.capture_scene();
        assert_eq!(before.patterns[..2], after.patterns[..2]);
        assert_ne!(before.patterns[2..], after.patterns[2..]);
        assert!(app.panel.steps808[1][0]);
        assert_eq!(app.panel.steps909[1][4], 2);
        app.scenes = s;
        app.scene_chaos(0.0);
        std::mem::take(&mut app.scenes).transform(&mut app, true);
        assert_eq!(app.capture_scene().patterns, before.patterns);
    }

    #[test]
    fn pressure_and_space_survive_auto_without_stacking_and_recall_releases_them() {
        let mut app = App::new(Panel::new(), None);
        app.studio_mirror();
        let base = app.capture_scene();
        let mut b = base.clone();
        b.settings.rumble.values[0] = 0.6;
        b.settings.width = 0.5;
        app.scenes.bank.write(0, Box::new(base.clone()));
        app.scenes.bank.write(1, Box::new(b.clone()));
        app.scenes.auto = Some(Auto {
            start: 0,
            length: 16 * 768,
            from: 0,
            to: 1000,
        });
        app.set_live_macro(0, 0.5);
        app.set_live_macro(7, 0.7);
        app.studio_midi();
        app.panel.events.clear();
        let mut scenes = std::mem::take(&mut app.scenes);
        for f in [420, 470, 420, 999, 1000] {
            scenes.morph = f;
            scenes.needs_morph = true;
            scenes.transform(&mut app, true);
            app.studio_midi();
            app.panel.events.clear();
            let plain = music::morph(&base, &b, f);
            let extra = app.studio.settings.rumble.values[0] - plain.settings.rumble.values[0];
            assert!((extra - 0.1).abs() < 0.012, "{f} {extra}");
            assert_eq!(app.studio.performance_macros.values[7], 0.7);
            assert_eq!(app.studio.performance_macros.values[0], 0.5);
        }
        scenes.request(&mut app, false);
        assert!(scenes.rides.iter().all(Option::is_none));
        assert_eq!(scenes.morph, 0);
        assert_eq!(app.studio.performance_macros, base.macros);
        assert_eq!(app.studio.settings.rumble, base.settings.rumble);
    }

    #[test]
    fn quantized_drop_after_16_bar_auto_returns_bunker_without_changing_transport() {
        let mut app = App::new(Panel::new(), None);
        let mut s = Scenes::default();
        app.panel.transport.tempo = 150_000;
        app.panel.transport.playing = true;
        app.studio.settings.rumble.enabled = true;
        app.panel.steps909[1][0] = 2;
        let groove = app.capture_scene();
        s.bank.write(0, Box::new(groove.clone()));
        let mut layer = groove.clone();
        layer.settings.synth_slots[1].set_synth_active(true);
        layer.settings.synth_slots[1].select_factory_preset(37);
        layer.live_patterns[1] = 5;
        layer.settings.rumble.values[1] = 0.94;
        let next = music::mutate(&layer, &s.bank, 350, &app.generator.options);
        s.bank.write(1, Box::new(next));
        s.auto = Some(Auto {
            start: 32 * 768,
            length: 16 * 768,
            from: 0,
            to: 1000,
        });
        let ctx = eframe::egui::Context::default();
        for bar in 32..=48 {
            app.panel.transport.position = bar * 768;
            let mut output = ctx.run_ui(Default::default(), |ui| s.update(&mut app, ui));
            output.textures_delta.clear();
        }
        assert!(app.studio.settings.synth_slots[1].enabled);
        assert!(s.auto.is_none());
        assert_eq!(app.studio.settings.rumble.values[1], 0.94);
        app.panel.steps909[1][0] = 0;
        app.panel.transport.position = 63 * 768 + 128;
        s.request(&mut app, false);
        assert_eq!(s.pending.as_ref().unwrap().due, 64 * 768);
        s.commit_pending(&mut app, 64 * 768);
        assert_eq!(app.panel.steps909[1][0], 2);
        assert_eq!(app.studio.settings.rumble, groove.settings.rumble);
        assert_eq!(app.panel.transport.tempo, 150_000);
        assert!(app.panel.transport.playing);
    }
}
