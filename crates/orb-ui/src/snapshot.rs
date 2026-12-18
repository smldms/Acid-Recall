//! Musical state only. Audio samples and impulse responses stay in the shared project pool.
use crate::{
    app::App,
    link::{self, MixerTarget, ROW_DEVICES},
    model::Event,
};
use orb_engine::{
    song::Device,
    studio::{Settings, audio_file::Wave},
};
use orb_player::Command;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{Arc, Weak},
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Snapshot {
    pub settings: Settings,
    pub controls: BTreeMap<String, i32>,
    pub patterns: [Vec<u8>; 4],
    pub selected: [u8; 4],
    pub live_patterns: [u8; 3],
    pub macros: crate::live_macros::MacroBank,
    pub sidechain: crate::sidechain::Settings,
    pub resources: [u64; 9],
    #[serde(with = "unsigned")]
    pub seed: u64,
    pub solo: Option<[bool; 5]>,
    pub solo_mask: [bool; 5],
    pub closed_hat: Option<u8>,
}
mod unsigned {
    use serde::*;
    pub fn serialize<S: Serializer>(x: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(*x as i64)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        i64::deserialize(d).map(|n| n as u64)
    }
}

#[derive(Default)]
pub(crate) struct Assets(RefCell<[(Weak<Wave>, u64); 9]>);
impl Assets {
    fn fingerprint(&self, i: usize, wave: Option<&Arc<Wave>>) -> u64 {
        let Some(w) = wave else { return 0 };
        let mut cache = self.0.borrow_mut();
        let entry = &mut cache[i];
        if entry.0.as_ptr() != Arc::as_ptr(w) {
            let hash = w
                .frames
                .iter()
                .flatten()
                .fold(0xcbf29ce484222325u64, |h, x| {
                    (h ^ u64::from(x.to_bits())).wrapping_mul(0x100000001b3)
                });
            *entry = (Arc::downgrade(w), (hash & i64::MAX as u64).max(1));
        }
        entry.1
    }
}
// The output level and compressor (including insert routing) belong to the
// live mixer. Never enqueue their current values either: the performer may
// change them between arming a scene and hitting its quantized boundary.
fn controls() -> &'static std::collections::HashMap<String, (Device, u8)> {
    static IDS: std::sync::OnceLock<std::collections::HashMap<String, (Device, u8)>> =
        std::sync::OnceLock::new();
    IDS.get_or_init(|| {
        let mut ids = link::controls();
        ids.retain(|_, (device, _)| *device != Device::Compressor);
        ids
    })
}
fn scene_mixer_target(id: &str) -> Option<MixerTarget> {
    link::mixer_target(id)
        .filter(|t| matches!(t, MixerTarget::Global(2) | MixerTarget::Channel(..)))
}
fn limit(id: &str) -> i32 {
    match id {
        "mixer.pcf_id" => 4,
        "delay.steps" => 32,
        "pcf.pattern" => 54,
        _ if id.ends_with(".on")
            || id.ends_with(".mute")
            || id.ends_with(".dist")
            || id.ends_with(".wave")
            || id.ends_with("_switch")
            || id.ends_with(".triplet") =>
        {
            1
        }
        _ => 127,
    }
}
fn empty_tails() -> [Arc<orb_engine::studio::drums::Bank>; 2] {
    std::array::from_fn(|_| {
        Arc::new(orb_engine::studio::drums::Bank {
            patterns: Vec::new(),
        })
    })
}
impl Snapshot {
    pub fn sanitize(&mut self) {
        self.settings.sanitize();
        self.live_patterns = self.live_patterns.map(|v| v.min(31));
        self.sidechain.sanitize();
        self.macros.sanitize();
        self.closed_hat = self.closed_hat.map(|v| v.min(127));
        self.controls.retain(|id, v| {
            *v = (*v).clamp(0, limit(id));
            controls().contains_key(id) || scene_mixer_target(id).is_some()
        });
        self.settings.drum_patterns = empty_tails();
        for (i, p) in self.patterns.iter_mut().enumerate() {
            if i < 2 && p.len() == 98 {
                for step in p[2..].chunks_exact_mut(6) {
                    step[0] = step[0].min(12);
                    for flag in &mut step[1..] {
                        *flag = (*flag).min(1);
                    }
                }
            }
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.selected.iter().any(|&v| v >= 32)
            || self.settings.lanes.iter().any(|l| l.steps.len() != 1024)
        {
            return Err("Invalid scene pattern or sampler lane".into());
        }
        for (i, p) in self.patterns.iter().enumerate() {
            if p.len() != if i < 2 { 98 } else { 770 }
                || !((1..=16).contains(&p[1]) || (i >= 2 && matches!(p[1], 32 | 64)))
            {
                return Err(format!("Invalid scene row {}", i + 1));
            }
        }
        Ok(())
    }
    pub(crate) fn audio_settings(&self, live: &Settings) -> Settings {
        let mut s = self.settings.clone();
        s.drum_patterns = live.drum_patterns.clone();
        for row in 2..4 {
            let data = &self.patterns[row];
            let bank = Arc::make_mut(&mut s.drum_patterns[row - 2]);
            bank.sanitize();
            let p = &mut bank.patterns[self.selected[row] as usize];
            p.length = if data[1] > 16 { data[1] } else { 0 };
            for (dest, src) in p.steps.iter_mut().zip(data[194..].chunks_exact(12)) {
                dest.copy_from_slice(src);
            }
        }
        s
    }
    pub(crate) fn native(&self, row: usize) -> Vec<u8> {
        let mut p = self.patterns[row][..if row < 2 { 98 } else { 194 }].to_vec();
        p[1] = p[1].min(16);
        p
    }
}
impl App {
    pub(crate) fn audio_load_percent(&self) -> Option<f32> {
        self.link.as_ref().map(|l| l.audio_load())
    }
    pub(crate) fn performance_filter(
        &mut self,
        ui: &mut eframe::egui::Ui,
        row: usize,
        rect: eframe::egui::Rect,
    ) {
        let mut value = i32::from(self.studio.settings.filters[row]);
        let id = format!("studio.filter{}", row + 1);
        let r = crate::graphite_rack::mix_knob(ui, 1., &id, "", rect, &mut value);
        if r.double_clicked() {
            value = 500
        }
        if r.changed() || r.double_clicked() {
            self.studio.settings.filters[row] = value as u16;
            self.studio.changed();
            self.doc.modified = true;
        }
    }
    pub(crate) fn scene_ticks(&self) -> i64 {
        self.link
            .as_ref()
            .filter(|_| self.panel.transport.playing)
            .map_or(i64::from(self.panel.transport.position), |l| {
                l.live_tick() as i64
            })
    }
    pub(crate) fn resources(&self) -> [u64; 9] {
        std::array::from_fn(|i| {
            self.assets_cache.fingerprint(
                i,
                if i == 8 {
                    self.studio.ir.as_ref()
                } else {
                    self.studio.waves[i].as_ref()
                },
            )
        })
    }
    pub(crate) fn capture_scene(&self) -> Snapshot {
        let mut map = BTreeMap::new();
        for id in controls().keys() {
            if let Some(v) = self.panel.value(id) {
                map.insert(id.clone(), i32::from(v));
            }
        }
        for i in 1..=4 {
            for field in ["mute", "level", "pan", "delay", "dist"] {
                let key = format!("mixer{i}.{field}");
                if let Some(v) = self.panel.value(&key) {
                    map.insert(key, i32::from(v));
                }
            }
        }
        map.insert("mixer.pcf_id".into(), self.panel.pcf_id.into());
        Snapshot {
            settings: Settings {
                drum_patterns: empty_tails(),
                ..self.studio.settings.clone()
            },
            controls: map,
            live_patterns: self.studio.live_patterns.current,
            selected: std::array::from_fn(|i| self.panel.rows[i].pattern),
            patterns: std::array::from_fn(|i| {
                if i < 2 {
                    self.panel.pattern_bytes(i)
                } else {
                    self.drum_pattern_bytes(i, self.panel.rows[i].pattern)
                }
            }),
            seed: self.generator.seed,
            resources: self.resources(),
            sidechain: self.settings.sidechain.clone(),
            macros: self.studio.performance_macros.clone(),
            solo: self.stage.solo,
            solo_mask: self.stage.solo_mask,
            closed_hat: self.settings.closed_hat_level,
        }
    }
    fn check_scene(&self, s: &Snapshot) -> Result<(), String> {
        s.validate()?;
        for (i, (a, b)) in s.resources.iter().zip(self.resources()).enumerate() {
            if *a != 0 && *a != b {
                return Err(format!(
                    "Missing or changed audio: {}",
                    if i < 8 {
                        format!("sample lane {}", i + 1)
                    } else {
                        "Space IR".to_owned()
                    }
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn cancel_scene(&mut self) {
        if let Some(link) = &mut self.link {
            link.player().cancel_scene();
        }
    }
    pub(crate) fn arm_scene(&mut self, s: &Snapshot, due: i64) -> Result<(), String> {
        self.check_scene(s)?;
        let at = due.max(0) as u64;
        let mut commands = vec![
            Command::StudioSettings(Box::new(s.audio_settings(&self.studio.settings))),
            Command::Sidechain(s.sidechain.engine_config()),
            Command::ClosedHatLevel(s.closed_hat),
        ];
        for (i, device) in ROW_DEVICES.into_iter().enumerate() {
            let pattern = s.selected[i];
            commands.push(Command::Pattern {
                device,
                pattern,
                bytes: s.native(i).into_boxed_slice(),
            });
            commands.push(Command::DeviceParam {
                device,
                ctrl: 1,
                value: pattern,
            });
        }
        for (id, &v) in &s.controls {
            let value = v.clamp(0, limit(id)) as u8;
            if let Some(&(device, ctrl)) = controls().get(id) {
                commands.push(Command::DeviceParam {
                    device,
                    ctrl,
                    value,
                });
            } else if let Some(t) = scene_mixer_target(id) {
                match t {
                    MixerTarget::Global(id) => {
                        commands.push(Command::MixerGlobal { id, value })
                    }
                    MixerTarget::Channel(channel, field) => commands.push(Command::MixerChannel {
                        channel,
                        field,
                        value,
                    }),
                }
            }
        }
        if let Some(l) = &mut self.link
            && !l.player().schedule_scene(at, commands)
        {
            return Err("Recall queue busy".into());
        }
        Ok(())
    }
    pub(crate) fn apply_scene(&mut self, s: &Snapshot) -> Result<(), String> {
        self.check_scene(s)?;
        self.studio
            .live_patterns
            .stash_switch(s.live_patterns, &self.studio.settings);
        self.studio.settings = s.audio_settings(&self.studio.settings);
        self.settings.sidechain = s.sidechain.clone();
        self.settings.closed_hat_level = s.closed_hat;
        self.stage.solo = s.solo;
        self.stage.solo_mask = s.solo_mask;
        self.generator.seed = s.seed;
        self.studio.performance_macros = s.macros.clone();
        self.restore_crush();
        for (id, &value) in &s.controls {
            if !controls().contains_key(id) && scene_mixer_target(id).is_none() {
                continue;
            }
            let value = value.clamp(0, limit(id));
            if self.panel.value(id).map(i32::from) != Some(value) {
                self.panel.adopt(id, value);
                self.panel.events.push(Event::Set {
                    id: id.clone(),
                    value,
                });
            }
        }
        for (row, &pattern) in s.selected.iter().enumerate() {
            let change = self.panel.rows[row].pattern != pattern;
            let data = s.native(row);
            if change {
                self.panel.adopt_pattern(row, pattern);
                self.panel.events.push(Event::Pattern { row, pattern });
            }
            if change || data != self.panel.pattern_bytes(row) {
                self.panel.replace_pattern(row, pattern, data);
            }
        }
        self.studio.changed();
        self.doc.modified = true;
        Ok(())
    }
}
