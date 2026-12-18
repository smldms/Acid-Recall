//! Live-stage assignments. Notes and CC retain independent address spaces: the high
//! bit in a saved button binding denotes a note. WinMM never sees this encoding.
use super::{App, Cc, Config, Kind, Midi, Pickup, backend, continuous_value, kind};
use crate::live_macros::ProjectMidi;
use eframe::egui;
use std::collections::BTreeMap;

const PADS: [&str; 15] = [
    "Roll 1/4",
    "Roll 1/8",
    "Roll 1/16",
    "Roll 1/32",
    "Reverse",
    "Brake",
    "Freeze",
    "Gate 332",
    "HP Filter",
    "LP Filter",
    "Dub Echo",
    "Iron Hall",
    "Ghost 5",
    "Metal",
    "Furnace",
];

fn index(id: &str, prefix: &str, n: usize) -> Option<usize> {
    id.strip_prefix(prefix)?
        .parse::<usize>()
        .ok()
        .filter(|i| *i < n)
}

fn pattern(id: &str) -> Option<(usize, usize)> {
    let (a, b) = id.strip_prefix("performance.pattern")?.split_once('.')?;
    let (row, key) = (a.parse::<usize>().ok()?, b.parse::<usize>().ok()?);
    (row < 5 && key < 9).then_some((row, key))
}

pub(super) fn extend_targets(out: &mut Vec<(String, Kind)>) {
    for row in 0..5 {
        for key in 0..9 {
            out.push((format!("performance.pattern{row}.{key}"), Kind::Button));
        }
    }
    for bank in 0..2 {
        out.push((format!("performance.bank{bank}"), Kind::Button));
    }
    for i in 0..8 {
        out.push((format!("performance.macro{i}"), Kind::Knob));
        out.push((format!("scene.{}", i + 1), Kind::Button));
    }
    for i in 0..15 {
        out.push((format!("performance.pad{i}"), Kind::Button));
    }
    for i in 0..5 {
        out.push((format!("performance.solo{i}"), Kind::Button));
    }
    for action in ["store", "recall", "new", "keep", "reset", "evolve", "rate"] {
        out.push((format!("scene.{action}"), Kind::Button));
    }
    for id in ["scene.morph", "scene.mutate", "scene.depth"] {
        out.push((id.into(), Kind::Knob));
    }
}

pub(super) fn title(id: &str) -> Option<String> {
    if let Some((row, key)) = pattern(id) {
        let key = if key == 0 {
            "Next bank".to_string()
        } else {
            format!("Pattern {key}")
        };
        return Some(format!("Machine {} / {key}", row + 1));
    }
    if let Some(i) = index(id, "performance.bank", 2) {
        return Some(format!("Macro bank {}", ["A", "B"][i]));
    }
    if let Some(i) = index(id, "performance.pad", 15) {
        return Some(format!("FX Pad / {}", PADS[i]));
    }
    if let Some(i) = index(id, "performance.macro", 8) {
        return Some(format!("Macro {} / Active bank", i + 1));
    }
    if let Some(i) = index(id, "performance.solo", 5) {
        return Some(format!("Machine {} / Solo", i + 1));
    }
    if let Some(action) = id.strip_prefix("scene.") {
        return Some(format!("Recall Unit / {}", action.to_uppercase()));
    }
    None
}

fn live(id: &str) -> bool {
    id.starts_with("performance.") || id.starts_with("scene.")
}
pub(super) fn project_target(id: &str) -> bool {
    (live(id) || id.starts_with("studio.rumble.") || id.starts_with("studio.filter"))
        && kind(id).is_some()
}
pub(super) fn notes_allowed(id: &str) -> bool {
    live(id) && kind(id) == Some(Kind::Button)
}

pub(super) fn source_label(n: u8) -> String {
    if n < 128 {
        format!("CC {n}")
    } else {
        format!("Note {}", n & 127)
    }
}

#[derive(Default)]
pub(super) struct StageMidi {
    pub(super) learning: bool,
    kill: Option<(u8, u8, u8)>,
    kill_down: bool,
    waiting_for_release: bool,
    last_poll: f64,
    pub(super) pickup: BTreeMap<String, Pickup>,
}

impl Midi {
    pub(crate) fn macro_pickup_hint(&self, id: &str, value: f32) -> &'static str {
        match self.stage.pickup.get(id) {
            Some(p) if !p.caught && p.previous.is_some() => {
                if f32::from(p.previous.unwrap_or_default()) < 127. * value {
                    "↑"
                } else {
                    "↓"
                }
            }
            _ => "",
        }
    }
}

fn note(word: u32) -> Option<Cc> {
    let [status, n, v, _] = word.to_le_bytes();
    if n > 127 || v > 127 || !matches!(status >> 4, 8 | 9) {
        return None;
    }
    Some(Cc {
        channel: (status & 15) + 1,
        controller: n | 128,
        value: if status >> 4 == 9 && v != 0 { 127 } else { 0 },
    })
}

impl ProjectMidi {
    pub fn is_default(&self) -> bool {
        self.bindings.is_empty() && self.ranges.is_empty()
    }
    pub fn sanitize(&mut self) {
        let mut cfg = Config {
            bindings: std::mem::take(&mut self.bindings),
            ranges: std::mem::take(&mut self.ranges),
            ..Default::default()
        };
        cfg.bindings.retain(|b| project_target(&b.target));
        cfg.sanitize();
        self.bindings = cfg.bindings;
        self.ranges = cfg.ranges;
    }
}

impl App {
    pub(crate) fn project_midi(&self) -> ProjectMidi {
        let cfg = &self.settings.midi;
        ProjectMidi {
            bindings: cfg
                .bindings
                .iter()
                .filter(|b| project_target(&b.target))
                .cloned()
                .collect(),
            ranges: cfg
                .ranges
                .iter()
                .filter(|(k, _)| project_target(k))
                .map(|(k, v)| (k.clone(), *v))
                .collect(),
        }
    }

    pub(crate) fn set_project_midi(&mut self, mut data: ProjectMidi) {
        data.sanitize();
        self.clear_pads();
        self.midi.stage = Default::default();
        self.midi.router.reset();
        self.midi.macro_editor = None;
        self.midi.macro_page = 0;
        // A project may suggest stage links. Never take over an already mapped device control.
        let cfg = &mut self.settings.midi;
        for previous in self.settings.project_links.drain(..) {
            if cfg.bindings.contains(&previous) {
                cfg.bindings.retain(|b| b != &previous);
                cfg.ranges.remove(&previous.target);
            }
        }
        for binding in data.bindings {
            if cfg.bindings.iter().any(|b| {
                b.target == binding.target
                    || (b.input, b.channel, b.controller)
                        == (binding.input, binding.channel, binding.controller)
            }) {
                if !cfg.bindings.contains(&binding) {
                    self.midi.notice = Some(
                        "Conflicting project mappings skipped. Local assignments kept.".into(),
                    );
                }
                continue;
            }
            if let Some(v) = data.ranges.get(&binding.target) {
                cfg.ranges.insert(binding.target.clone(), *v);
            }
            self.settings.project_links.push(binding.clone());
            cfg.assign(binding);
        }
        self.restore_crush();
    }

    pub(crate) fn rearm_performance_pickup(&mut self) {
        self.midi.stage.pickup.clear();
        // Keep held button edges. Releasing or repeating a held button must not trigger it again.
        self.midi.router.pickup.clear();
        self.restore_crush();
    }

    pub(crate) fn learn_silence(&mut self) {
        self.forget_silence();
        if self.midi.inputs.is_empty() {
            self.midi.open = true;
            self.midi.notice = Some("Connect an input, then choose SILENCE Learn.".into());
            return;
        }
        self.midi.learning = None;
        self.midi.stage.learning = true;
    }
    pub(crate) fn silence_binding(&self) -> Option<String> {
        if self.midi.stage.learning {
            return Some("Press then release an unused button".into());
        }
        let (input, ch, n) = self.midi.stage.kill?;
        let state = if self.midi.stage.waiting_for_release {
            " / release to confirm"
        } else {
            ""
        };
        Some(format!(
            "Input {} / Ch {ch} / {}{state}",
            input + 1,
            source_label(n)
        ))
    }
    pub(crate) fn forget_silence(&mut self) {
        self.pad_midi(15, false);
        self.midi.stage.learning = false;
        self.midi.stage.kill_down = false;
        self.midi.stage.waiting_for_release = false;
        self.midi.stage.kill = None;
    }

    pub(super) fn poll_stage_midi(&mut self, ctx: &egui::Context) {
        if !self.silence_midi_enabled()
            && (self.midi.stage.kill.is_some() || self.midi.stage.learning)
        {
            self.forget_silence();
        }
        let now = ctx.input(|i| i.time);
        if self.midi.inputs.is_empty() || now - self.midi.stage.last_poll < 0.25 {
            return;
        }
        self.midi.stage.last_poll = now;
        if let Ok(ports) = backend::ports()
            && self
                .midi
                .inputs
                .iter()
                .any(|a| !ports.iter().any(|p| p.name == a.name))
        {
            self.release_keyboard();
            self.midi
                .inputs
                .retain(|a| ports.iter().any(|p| p.name == a.name));
            self.midi.router.reset();
            self.midi.error = Some("Disconnected MIDI input. Held notes and pads released.".into());
        }
    }

    /// Returns true only for MIDI Learn edits that require a preferences save.
    pub(super) fn midi_word(&mut self, input: u8, word: u32, now: f64) -> bool {
        let Some(cc) = Cc::decode(word).or_else(|| note(word)) else {
            return false;
        };
        let key = (input, cc.channel, cc.controller);
        let down = cc.value >= 64;
        let binding = self
            .settings
            .midi
            .bindings
            .iter()
            .find(|b| (b.input, b.channel, b.controller) == key);
        if self.silence_midi_enabled()
            && self.midi.stage.learning
            && cc.value == 127
            && binding.is_none()
        {
            self.midi.stage.kill = Some(key);
            self.midi.stage.waiting_for_release = true;
            self.midi.stage.learning = false;
            return false;
        }
        if self.midi.stage.kill == Some(key) {
            // Reject sliding CC values. Only an unambiguous full press and release
            // may operate the protected mute, even after the initial handshake.
            if self.midi.learning.is_some()
                || !self.silence_midi_enabled()
                || !matches!(cc.value, 0 | 127)
            {
                self.forget_silence();
                return false;
            }
            if self.midi.stage.waiting_for_release {
                if !down {
                    self.midi.stage.waiting_for_release = false;
                }
            } else if down != self.midi.stage.kill_down {
                self.midi.stage.kill_down = down;
                self.pad_midi(15, down);
            }
            return false;
        }
        let learned_button = self.midi.learning.as_deref().is_some_and(notes_allowed);
        if cc.controller >= 128 && !learned_button && binding.is_none() {
            self.acid_keyboard_word(input, word);
            return false;
        }
        if self.midi.learning.is_some() {
            // Learning another command must not eat the release of a held effect.
            if !down && let Some(i) = binding.and_then(|b| index(&b.target, "performance.pad", 15))
            {
                self.midi.router.buttons.insert(key, false);
                self.pad_midi(i, false);
                return false;
            }
            if cc.controller >= 128 && !learned_button || learned_button && !down {
                if cc.controller >= 128 && !down {
                    self.acid_keyboard_word(input, word);
                }
                return false;
            }
            if learned_button || binding.is_some_and(|b| live(&b.target)) {
                self.clear_pads();
            }
            self.midi.stage.pickup.clear();
        } else if let Some(b) = binding
            && live(&b.target)
        {
            let id = b.target.clone();
            if notes_allowed(&id) {
                let prior = self.midi.router.buttons.insert(key, down);
                if prior == Some(down) {
                    return false;
                }
                if let Some(i) = index(&id, "performance.pad", 15) {
                    self.pad_midi(i, down);
                } else if down {
                    if let Some((row, key)) = pattern(&id) {
                        self.stage_pattern(row, key);
                    } else if let Some(i) = index(&id, "performance.bank", 2) {
                        self.midi.macro_page = i;
                        self.rearm_performance_pickup();
                    } else if let Some(i) = index(&id, "performance.solo", 5) {
                        self.performance_solo(i);
                    } else {
                        self.scene_midi(&id, 1.);
                    }
                }
            } else {
                let slot = index(&id, "performance.macro", 8).map(|i| self.midi.macro_page * 8 + i);
                let current = slot.map_or_else(
                    || self.scene_midi_value(&id),
                    |i| self.studio.performance_macros.values[i],
                );
                let cfg = &self.settings.midi;
                let range = cfg.ranges.get(&id).copied().unwrap_or_default();
                let raw = range.map(continuous_value(cc.value, cfg.minimum_cc_for(input)));
                let state = self.midi.stage.pickup.entry(id.clone()).or_default();
                if state.accepts(
                    raw,
                    ((current * 127.).round() as u8).min(range.max),
                    cfg.pickup,
                ) {
                    state.sent = Some(raw);
                    let value = f32::from(raw) / 127.;
                    if let Some(i) = slot {
                        self.set_live_macro(i, value);
                    } else {
                        self.scene_midi(&id, value);
                    }
                }
            }
            return false;
        }
        let learned =
            self.midi
                .handle_cc_from(input, cc, &mut self.settings.midi, &mut self.panel, now);
        if learned {
            self.settings
                .project_links
                .retain(|b| (b.input, b.channel, b.controller) != key);
            if learned_button {
                self.midi.router.buttons.insert(key, true);
            }
        }
        learned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        midi::{Binding, preset::RoutingPreset},
        model::Panel,
    };

    fn word(status: u8, number: u8, value: u8) -> u32 {
        u32::from_le_bytes([status, number, value, 0])
    }

    #[test]
    fn button_notes_and_cc_do_not_collide_or_leave_a_pad_down() {
        let mut app = App::new(Panel::new(), None);
        app.settings.midi.assign(Binding {
            input: 1,
            channel: 1,
            controller: 64,
            target: "performance.pad3".into(),
        });
        app.midi.learning = Some("performance.pad2".into());
        assert!(app.midi_word(1, word(0x90, 64, 10), 0.));
        assert_eq!(app.settings.midi.bindings.len(), 2);
        let text = RoutingPreset::from_config(&app.settings.midi)
            .encode()
            .unwrap();
        RoutingPreset::decode(&text).unwrap();
        assert!(!app.pad_active(2));
        app.midi_word(1, word(0x80, 64, 64), 0.);
        app.midi_word(1, word(0x90, 64, 1), 0.);
        assert!(app.pad_active(2));
        app.midi_word(1, word(0x90, 64, 0), 0.);
        assert!(!app.pad_active(2));
        app.midi_word(1, word(0xb0, 64, 127), 0.);
        assert!(app.pad_active(3));
        app.pause_midi_for_audio_change();
        assert!(!app.pad_active(3));
    }

    #[test]
    fn active_bank_switch_rearms_pickup_in_both_directions() {
        let mut app = App::new(Panel::new(), None);
        app.settings.midi.assign(Binding {
            input: 0,
            channel: 1,
            controller: 23,
            target: "performance.macro0".into(),
        });
        app.studio.performance_macros.values[8] = 0.8;
        app.midi_word(0, word(0xb0, 23, 0), 0.);
        app.midi_word(0, word(0xb0, 23, 13), 0.);
        app.midi.macro_page = 1;
        app.rearm_performance_pickup();
        app.midi_word(0, word(0xb0, 23, 14), 0.);
        assert_eq!(app.studio.performance_macros.values[8], 0.8);
        assert_eq!(app.midi.macro_pickup_hint("performance.macro0", 0.8), "↑");
        app.midi_word(0, word(0xb0, 23, 106), 0.);
        assert_eq!(app.studio.performance_macros.values[8], 106. / 127.);
        assert_eq!(app.studio.performance_macros.values[0], 13. / 127.);
        app.midi.macro_page = 0;
        app.rearm_performance_pickup();
        app.midi_word(0, word(0xb0, 23, 107), 0.);
        assert_eq!(app.studio.performance_macros.values[0], 13. / 127.);
        assert_eq!(
            app.midi.macro_pickup_hint("performance.macro0", 13. / 127.),
            "↓"
        );
    }

    #[test]
    fn project_bindings_reject_silence_master_and_conflicts_with_existing_controls() {
        let mut app = App::new(Panel::new(), None);
        assert!(kind("performance.pad15").is_none());
        let make = |n, id: &str| Binding {
            input: 0,
            channel: 1,
            controller: n,
            target: id.into(),
        };
        app.settings.midi.assign(make(10, "tb303_1.cutoff"));
        let mut data = ProjectMidi::default();
        data.bindings.extend([
            make(10, "scene.store"),
            make(11, "scene.recall"),
            make(12, "master.fader"),
            make(13, "performance.pad15"),
        ]);
        app.set_project_midi(data);
        assert_eq!(app.project_midi().bindings, vec![make(11, "scene.recall")]);
        assert!(
            app.settings
                .midi
                .bindings
                .contains(&make(10, "tb303_1.cutoff"))
        );
    }

    #[test]
    fn project_only_controls_never_leak_into_preferences_or_another_set() {
        let mut app = App::new(Panel::new(), None);
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("non-global.toml");
        app.settings.file = Some(file.clone());
        let local = Binding {
            input: 0,
            channel: 1,
            controller: 43,
            target: "studio.filter2".into(),
        };
        let imported = Binding {
            input: 0,
            channel: 1,
            controller: 44,
            target: "performance.pad12".into(),
        };
        app.settings.midi.assign(local.clone());
        let mut project = ProjectMidi::default();
        project.bindings.push(imported.clone());
        app.set_project_midi(project);
        assert!(app.project_midi().bindings.contains(&imported));
        app.settings.save().unwrap();
        let read = crate::settings::Settings::load_from(&file);
        assert_eq!(read.midi.bindings, vec![local.clone()]);
        app.set_project_midi(ProjectMidi::default());
        assert_eq!(app.settings.midi.bindings, vec![local]);
    }

    #[test]
    fn mapped_banks_ignore_repeated_note_on_and_rearm_without_audio_edits() {
        let mut app = App::new(Panel::new(), None);
        app.midi.learning = Some("performance.bank1".into());
        app.midi_word(0, word(0x90, 50, 110), 0.);
        app.midi_word(0, word(0x90, 50, 110), 0.);
        assert_eq!(app.midi.macro_page, 0);
        app.midi_word(0, word(0x90, 50, 0), 0.);
        let before = app.studio.performance_macros.clone();
        app.midi_word(0, word(0x90, 50, 110), 0.);
        assert_eq!(app.midi.macro_page, 1);
        assert_eq!(app.studio.performance_macros, before);
    }
}
