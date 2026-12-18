//! Portable, versioned Studio container. Samples and IR are embedded, never external paths.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use orb_engine::studio::audio_file::{MAX_AUDIO_BYTES, MAX_FRAMES, Wave};
use orb_engine::studio::{Settings, Studio, convolution::Convolver};
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 8] = b"ORB338S2";
const SYNTH_MAGIC: &[u8; 8] = b"ORB338S3";
const EXTENDED_SYNTH_MAGIC: &[u8; 8] = b"ORB338S4";
const HYBRID_SYNTH_MAGIC: &[u8; 8] = b"ORB338S5";
const BAR_RATE_MAGIC: &[u8; 8] = b"ORB338S6";
const MODULAR_RACK_MAGIC: &[u8; 8] = b"ORB338S7";
const PERFORMANCE_MAGIC: &[u8;8]=b"ORB338S8";
const CYCLES_MAGIC: &[u8; 8] = b"ORB338S9";
// Hex A keeps the eight-byte signature. Old readers must not silently
// substitute classic drums and the old saturation when opening an IRON set.
const IRON_MAGIC: &[u8; 8] = b"ORB338SA";
const KIT_MAGIC: &[u8; 8] = b"ORB338SB";
const VOICE_MAGIC: &[u8; 8] = b"ORB338SD";
const ALLOY_MAGIC: &[u8; 8] = b"ORB338SC";
const MAX_BYTES: usize = 256 * 1024 * 1024;
const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;

/// New projects use .recall; the original Studio extension remains fully supported.
pub fn is_project_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("recall") || extension.eq_ignore_ascii_case("orb338")
    })
}

pub fn save_path(path: &Path) -> PathBuf {
    if is_project_path(path) {
        path.to_path_buf()
    } else {
        path.with_extension("recall")
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Metadata {
    /// Older projects used bypass as their default. The song still holds
    /// the routing and device parameters, this only marks intentional bypass.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) preserve_comp_bypass: bool,
    #[serde(default, skip_serializing_if="super::live_patterns::LivePatterns::is_default")]
    pub(crate) live_patterns: super::live_patterns::LivePatterns,
    #[serde(default,skip_serializing_if="crate::scenes::Bank::is_default")]
    pub(crate) scenes:crate::scenes::Bank,
    #[serde(default,skip_serializing_if="crate::live_macros::MacroBank::is_default")]
    pub(crate) macros:crate::live_macros::MacroBank,
    #[serde(default)]
    pub(crate) midi:crate::live_macros::ProjectMidi,
    pub names: [String; 8],
    pub ir_name: String,
    pub closed_hat: Option<u8>,
    pub sidechain: crate::sidechain::Settings,
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "super::midi::acid::MainPanel::is_default")]
    pub main_panel: super::midi::acid::MainPanel,
}

impl Metadata {
    fn needs_voice(&self) -> bool {
        use orb_engine::studio::acid_presets::VOICE_START;
        std::iter::once(&self.settings)
            .chain(self.scenes.snapshots().map(|s| &s.settings))
            .flat_map(|s| &s.synth_slots)
            .any(|slot| {
                slot.patch.trim_db != 0.0
                    || slot.gater != Default::default()
                    || usize::from(slot.preset) >= VOICE_START
            })
    }

    /// Earlier readers would silently drop a send, bypass impact or replace an
    /// Alloy oscillator. Check dormant scenes and the active set alike.
    fn needs_alloy(&self) -> Result<bool, String> {
        use orb_engine::studio::acid_presets::ALLOY_START;
        let mut needed = false;
        for settings in std::iter::once(&self.settings)
            .chain(self.scenes.snapshots().map(|s| &s.settings))
        {
            needed |= settings.synth_slots.iter().any(|slot| {
                slot.patch.osc_mode >= 5 || usize::from(slot.preset) >= ALLOY_START
            });
            for kit in &settings.kits {
                if kit.impact > 127 {
                    return Err("Invalid TR kick impact".into());
                }
                needed |= kit.impact > 0 || kit.lanes.iter().any(|lane| lane.delay_send > 0);
            }
        }
        Ok(needed)
    }
}

#[derive(Clone)]
pub struct Project {
    pub metadata: Metadata,
    pub song: Vec<u8>,
    pub waves: [Option<Arc<Wave>>; 8],
    pub ir: Arc<Wave>,
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &x| {
        (h ^ u64::from(x)).wrapping_mul(0x100000001b3)
    })
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    if out.len() + bytes.len() + 12 > MAX_BYTES {
        return Err("Studio project exceeds 256 MiB".into());
    }
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&checksum(bytes).to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn take<'a>(bytes: &mut &'a [u8], limit: usize) -> Result<&'a [u8], String> {
    let header = bytes.get(..12).ok_or("Truncated Studio project")?;
    let len = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    let hash = u64::from_le_bytes(header[4..12].try_into().unwrap());
    if len > limit {
        return Err("Studio project section exceeds its size limit".into());
    }
    let payload = bytes
        .get(12..12 + len)
        .ok_or("Truncated Studio project section")?;
    if checksum(payload) != hash {
        return Err("Studio project checksum mismatch".into());
    }
    *bytes = &bytes[12 + len..];
    Ok(payload)
}

mod tr_audio;

impl Project {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        validate_bank(self.waves.iter().flatten().map(|w| w.frames.len()))?;
        if self.ir.frames.len() > 6 * 44100 {
            return Err("Impulse response exceeds six seconds".into());
        }
        // Older readers ignore unknown TOML fields. Refuse that lossy round trip
        // once either instrument slot contains music or a customised dormant patch.
        let mut legacy_slot = orb_engine::studio::acid_synth::Slot::default();
        legacy_slot.patch.trim_db = 0.0;
        let has_synth_data = self.metadata.settings.synth_slots.iter().any(|slot| *slot != legacy_slot);
        let needs_hybrid = self.metadata.settings.synth_slots.iter().any(|slot| {
            use orb_engine::studio::{acid_presets::EXPERIMENTAL_START, acid_synth::Patch};
            let patch = &slot.patch;
            usize::from(slot.preset) >= EXPERIMENTAL_START || patch.osc_mode > 2
                || patch.fm_algorithm != Patch::INIT.fm_algorithm || patch.fm_ratios != Patch::INIT.fm_ratios
                || patch.fm_index != Patch::INIT.fm_index || patch.fm_feedback != Patch::INIT.fm_feedback
                || patch.fold != Patch::INIT.fold || patch.sync != Patch::INIT.sync
        });
        let uses_bar_grid = self.metadata.settings.synth_slots.iter().any(|slot| {
            slot.legacy_128_bars || matches!(slot.length, orb_engine::studio::acid_synth::PhraseLength::Bars(_))
        });
        let modular_rack = !self.metadata.main_panel.is_default() || self.metadata.settings.synth_slots.iter().any(|slot| {
            let init = orb_engine::studio::acid_synth::Patch::INIT;
            !slot.user_preset.is_empty() || slot.tb_enabled.is_some() || slot.edit_synth.is_some()
                || slot.patch.lfo_sync != init.lfo_sync || slot.patch.lfo_division != init.lfo_division
        });
        let performance=!self.metadata.live_patterns.is_default() || !self.metadata.scenes.is_default() || !self.metadata.macros.is_default()
            || self.metadata.midi!=Default::default()
            || self.metadata.settings.filters != [500;5]
            || !self.metadata.settings.rumble.is_default()
            || self.metadata.settings.synth_slots.iter().any(|slot| {
                let p=slot.patch;
                slot.preset>=36 || p.mono || p.compensated || p.glide!=0. || p.macro_ranges!=orb_engine::studio::acid_synth::Patch::INIT.macro_ranges
            });
        // Older players silently turn short cycles into 16 steps, drop scene
        // names and replace the rhythmic return with the legacy rumble.
        let requires_cycles = |s: &Settings| {
            use orb_engine::studio::{acid_presets::RAW_START, acid_synth::PhraseLength};
            s.rumble.cadence != 0 && !s.rumble.is_default()
                || s.synth_slots.iter().any(|slot| {
                    usize::from(slot.preset) >= RAW_START
                        || matches!(slot.length, PhraseLength::Steps(1..=15))
                })
        };
        let cycles = requires_cycles(&self.metadata.settings)
            || self.metadata.live_patterns.has_short_cycles()
            || self.metadata.scenes.has_names()
            || self.metadata.scenes.snapshots().any(|s| requires_cycles(&s.settings));
        let uses_iron = |s: &Settings| {
            s.iron.iter().any(|&v| v) || s.hat_tail != [127; 2] || s.drive_model != 0
        };
        let iron = uses_iron(&self.metadata.settings)
            || self.metadata.scenes.snapshots().any(|s| uses_iron(&s.settings));
        let custom = tr_audio::has_kits(&self.metadata);
        let alloy = self.metadata.needs_alloy()?;
        let version = if self.metadata.needs_voice() {
            VOICE_MAGIC
        } else if alloy {
            ALLOY_MAGIC
        } else if custom {
            KIT_MAGIC
        } else if iron {
            IRON_MAGIC
        } else if cycles {
            CYCLES_MAGIC
        } else if performance {
            PERFORMANCE_MAGIC
        } else if modular_rack {
            MODULAR_RACK_MAGIC
        } else if uses_bar_grid {
            BAR_RATE_MAGIC
        } else if needs_hybrid {
            HYBRID_SYNTH_MAGIC
        } else if has_synth_data {
            EXTENDED_SYNTH_MAGIC
        } else {
            MAGIC
        };
        let mut out = version.to_vec();
        let metadata = toml::to_string(&self.metadata).map_err(|e| e.to_string())?;
        if metadata.len() > MAX_METADATA_BYTES {
            return Err("Studio project metadata exceeds its size limit".into());
        }
        put(&mut out, metadata.as_bytes())?;
        put(&mut out, &self.song)?;
        for wave in self
            .waves
            .iter()
            .map(Option::as_ref)
            .chain([Some(&self.ir)])
        {
            let mut bytes = Vec::new();
            if let Some(wave) = wave {
                bytes.reserve(wave.frames.len() * 8);
                for &x in wave.frames.iter().flatten() {
                    bytes.extend_from_slice(&x.to_le_bytes());
                }
            }
            put(&mut out, &bytes)?;
        }
        if custom {
            tr_audio::append(self, &mut out)?;
        }
        if out.len()>MAX_BYTES{return Err("Studio project exceeds 256 MiB".into())}
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let versions = [
            MAGIC, SYNTH_MAGIC, EXTENDED_SYNTH_MAGIC, HYBRID_SYNTH_MAGIC, BAR_RATE_MAGIC,
            MODULAR_RACK_MAGIC, PERFORMANCE_MAGIC, CYCLES_MAGIC, IRON_MAGIC, KIT_MAGIC, ALLOY_MAGIC, VOICE_MAGIC,
        ];
        if bytes.len() > MAX_BYTES || !versions.iter().any(|v| bytes.starts_with(&v[..])) {
            return Err("Not a supported Studio project (expected ORB338S2 through ORB338SD)".into());
        }
        let voice = bytes.starts_with(VOICE_MAGIC);
        let alloy = voice || bytes.starts_with(ALLOY_MAGIC);
        let custom = bytes.starts_with(KIT_MAGIC) || alloy;
        let legacy_bar_grid = !custom && !bytes.starts_with(BAR_RATE_MAGIC) && !bytes.starts_with(MODULAR_RACK_MAGIC) && !bytes.starts_with(PERFORMANCE_MAGIC) && !bytes.starts_with(CYCLES_MAGIC) && !bytes.starts_with(IRON_MAGIC);
        let mut bytes = &bytes[8..];
        let mut metadata: Metadata = toml::from_str(
            std::str::from_utf8(take(&mut bytes, MAX_METADATA_BYTES)?).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if metadata.needs_voice() && !voice {
            return Err("Gater, Voice and patch trim require a Studio SD project".into());
        }
        if metadata.needs_alloy()? && !alloy {
            return Err("TR sends, kick impact and Alloy sounds require a Studio SC project".into());
        }
        metadata.main_panel.sanitize();
        metadata.live_patterns.validate()?;
        for scene in metadata.scenes.snapshots(){ scene.validate()?; }
        metadata.scenes.sanitize();
        metadata.macros.sanitize();
        if legacy_bar_grid {
            for slot in &mut metadata.settings.synth_slots {
                slot.migrate_legacy_bar_grid();
            }
        }
        if metadata
            .settings
            .lanes
            .iter()
            .any(|l| l.steps.len() != 1024)
        {
            return Err("Each Studio lane must contain exactly 1024 steps".into());
        }
        metadata.settings.sanitize();
        for bank in &mut metadata.settings.drum_patterns {
            Arc::make_mut(bank).sanitize();
        }
        metadata.sidechain.sanitize();
        metadata.closed_hat = metadata.closed_hat.map(|x| x.min(127));
        let song = take(&mut bytes, 16 * 1024 * 1024)?.to_vec();
        rbs::Song::parse(&song).map_err(|e| format!("Invalid embedded song: {e}"))?;
        let mut assets: [Option<Arc<Wave>>; 9] = std::array::from_fn(|_| None);
        let mut bank_frames = 0;
        for (i, slot) in assets.iter_mut().enumerate() {
            let raw = take(
                &mut bytes,
                if i == 8 {
                    6 * 44100 * 8
                } else {
                    MAX_FRAMES * 8
                },
            )?;
            if !raw.len().is_multiple_of(8) {
                return Err("Invalid embedded audio length".into());
            }
            if raw.is_empty() {
                continue;
            }
            if i < 8 {
                bank_frames += raw.len() / 8;
                validate_bank([bank_frames])?;
            }
            let mut frames = Vec::with_capacity(raw.len() / 8);
            for chunk in raw.as_chunks::<8>().0 {
                let frame = [
                    f32::from_le_bytes(chunk[..4].try_into().unwrap()),
                    f32::from_le_bytes(chunk[4..].try_into().unwrap()),
                ];
                if frame.iter().any(|x| !x.is_finite() || x.abs() > 8.0) {
                    return Err("Invalid embedded audio value".into());
                }
                frames.push(frame.map(|x| if x.abs() < 1e-20 { 0.0 } else { x }));
            }
            *slot = Some(Arc::new(Wave { frames }));
        }
        if custom {
            tr_audio::restore(&mut metadata, &mut bytes, bank_frames * 8)?;
        } else if tr_audio::has_kits(&metadata) {
            return Err("TR voices require Studio SB or newer".into());
        }
        if !bytes.is_empty() {
            return Err("Unexpected trailing Studio project data".into());
        }
        let ir = assets[8].take().ok_or("Project has no impulse response")?;
        Ok(Self {
            metadata,
            song,
            waves: std::array::from_fn(|i| assets[i].take()),
            ir,
        })
    }

    pub fn prepare(&self) -> Result<Box<Studio>, String> {
        let mut studio = Box::new(Studio::new(Box::new(Convolver::new(&self.ir.frames)?)));
        studio.settings = Box::new(self.metadata.settings.clone());
        for i in 0..8 {
            studio.sampler.waves[i] = self.waves[i].as_ref().map(|w| Box::new((**w).clone()));
        }
        Ok(studio)
    }
}

fn validate_bank(lengths: impl IntoIterator<Item = usize>) -> Result<(), String> {
    let frames = lengths.into_iter().try_fold(0usize, usize::checked_add);
    if frames.is_none_or(|n| n > MAX_AUDIO_BYTES / 8) {
        return Err("Sampler bank exceeds the 240 MiB decoded-audio memory budget".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gater_and_trim_survive_even_when_only_used_in_a_stored_scene() {
        let mut p = Project::decode(include_bytes!(
            "../../../../assets/demos/Foundry-ALLOY-137.recall"
        )).unwrap();
        assert!(p.encode().unwrap().starts_with(ALLOY_MAGIC));
        let scene = p.metadata.scenes.snapshots_mut().next().unwrap();
        let s = &mut scene.settings.synth_slots[1];
        s.gater.enabled = true;
        s.gater.source = 3;
        s.gater.instrument = 11;
        s.gater.depth = 0.75;
        s.patch.trim_db = -4.5;
        let mut bytes = p.encode().unwrap();
        assert!(bytes.starts_with(VOICE_MAGIC));
        let copy = Project::decode(&bytes).unwrap();
        assert_eq!(copy.metadata.scenes, p.metadata.scenes);
        assert_eq!(copy.metadata.settings, p.metadata.settings);
        bytes[..8].copy_from_slice(ALLOY_MAGIC);
        assert!(Project::decode(&bytes).is_err());
    }

    #[test]
    fn alloy_header_preserves_tr_sends_kick_impact_and_scene_only_oscillators() {
        let mut p = Project::decode(include_bytes!(
            "../../../../assets/demos/Foundry-FORGE-137.recall"
        ))
        .unwrap();
        assert!(p.encode().unwrap().starts_with(KIT_MAGIC));
        let send = &mut Arc::make_mut(&mut p.metadata.settings.kits[1]).lanes[8];
        send.delay_send = 74;
        let mut bytes = p.encode().unwrap();
        assert!(bytes.starts_with(ALLOY_MAGIC));
        let reopened = Project::decode(&bytes).unwrap();
        assert_eq!(reopened.metadata.settings, p.metadata.settings);
        assert_eq!(reopened.metadata.scenes, p.metadata.scenes);
        bytes[..8].copy_from_slice(KIT_MAGIC);
        assert!(Project::decode(&bytes).is_err());
        Arc::make_mut(&mut p.metadata.settings.kits[1]).lanes[8].delay_send = 0;
        Arc::make_mut(&mut p.metadata.settings.kits[0]).impact = 101;
        let bytes = p.encode().unwrap();
        assert!(bytes.starts_with(ALLOY_MAGIC));
        assert_eq!(Project::decode(&bytes).unwrap().metadata.settings.kits[0].impact, 101);
        Arc::make_mut(&mut p.metadata.settings.kits[0]).impact = 128;
        assert!(p.encode().is_err());

        // Older projects with no kits still need SC for a single dormant Alloy sound.
        let mut p = Project::decode(include_bytes!(
            "../../../../assets/demos/Foundry-Live-137.recall"
        ))
        .unwrap();
        let slot = &mut p.metadata.scenes.snapshots_mut().next().unwrap().settings.synth_slots[0];
        slot.select_factory_preset(orb_engine::studio::acid_presets::ALLOY_START);
        slot.patch.trim_db = 0.0; // Original untrimmed SC patch.
        let bytes = p.encode().unwrap();
        assert!(bytes.starts_with(ALLOY_MAGIC));
        assert_eq!(Project::decode(&bytes).unwrap().metadata.scenes, p.metadata.scenes);
    }

    #[test]
    fn foundry_stores_a_break_and_a_drop_on_the_same_patterns() {
        let bytes = include_bytes!("../../../../assets/demos/Foundry-140.recall");
        assert!(bytes.starts_with(CYCLES_MAGIC));
        let project = Project::decode(bytes).unwrap();
        assert_eq!(project.waves.iter().flatten().count(), 3);
        let reopened = Project::decode(&project.encode().unwrap()).unwrap();
        let bank = &reopened.metadata.scenes;
        assert!(bank.has_names());
        let scenes: Vec<_> = bank.snapshots().collect();
        assert_eq!(scenes.len(), 8);
        for (i, scene) in scenes.iter().enumerate() {
            assert_eq!(scene.patterns[3][1], 16);
            for beat in 0..4 {
                assert_ne!(scene.patterns[3][3 + 48 * beat], 0);
            }
            assert_eq!(scene.settings.synth_slots[1].step_count(), [7,7,5,13,13,13,7,16][i]);
            assert_eq!(scene.controls["mixer4.mute"], i32::from(i != 4));
            assert_eq!(scene.settings.rumble.enabled, i != 4);
        }
        let (a, b) = (scenes[4], scenes[5]);
        assert_eq!(a.patterns, b.patterns);
        assert_eq!(a.selected, b.selected);
        assert_eq!(a.live_patterns, b.live_patterns);
        assert_eq!(a.settings.synth_slots[1].steps, b.settings.synth_slots[1].steps);
        for (x, y) in a.settings.lanes.iter().zip(&b.settings.lanes) {
            assert_eq!(x.steps, y.steps);
        }
        assert!(a.settings.return_gain > b.settings.return_gain);
    }

    #[test]
    fn bunker_demo_keeps_its_kick_and_two_performance_memories() {
        let bytes = include_bytes!("../../../../assets/demos/Bunker-150.recall");
        let project = Project::decode(bytes).unwrap();
        let runtime = project.prepare().unwrap();
        assert!(runtime.settings.rumble.enabled && runtime.settings.rumble.sync);
        assert_eq!(runtime.settings.rumble.source, 1);
        let saved = project.encode().unwrap();
        assert!(saved.starts_with(PERFORMANCE_MAGIC));
        let reopened = Project::decode(&saved).unwrap();
        let pair: Vec<_> = reopened.metadata.scenes.snapshots().collect();
        assert_eq!(pair.len(), 2);
        assert!(!pair[0].settings.synth_slots[1].enabled);
        assert!(pair[1].settings.synth_slots[1].enabled);
        assert_eq!(pair[1].settings.synth_slots[1].preset, 37);
        assert_eq!(pair[0].controls["mixer3.mute"], 1);
        assert_eq!(pair[1].controls["mixer3.mute"], 0);
        for scene in pair {
            assert_eq!(scene.controls["mixer4.mute"], 1);
            for step in (0..16).step_by(4) {
                assert_eq!(scene.patterns[3][3 + step * 12], 2);
            }
        }
    }

    #[test]
    fn low_orbit_demo_loads_its_four_bar_chord_into_the_runtime() {
        let project = Project::decode(include_bytes!("../../../../assets/demos/Low-Orbit.recall"))
            .unwrap();
        let runtime = project.prepare().unwrap();
        let [bass, pad] = &runtime.settings.synth_slots;
        assert!(!bass.enabled && pad.enabled);
        assert_eq!(pad.steps[0].notes, [50, 57, 65, 76]);
        assert_eq!(pad.steps[0].gate_steps * pad.step_ticks, 4 * 768);
        assert_eq!(pad.step_count(), 16);
    }

    #[test]
    fn experimental_patch_survives_a_project_round_trip_while_its_slot_is_dormant() {
        use orb_engine::studio::acid_presets::EXPERIMENTAL_START;
        let mut project = Project::decode(include_bytes!("../../../../assets/demos/Low-Orbit.recall")).unwrap();
        project.metadata.settings.synth_slots[0].select_factory_preset(EXPERIMENTAL_START);
        project.metadata.settings.synth_slots[0].patch.trim_db = 0.0;
        let encoded = project.encode().unwrap();
        assert!(encoded.starts_with(HYBRID_SYNTH_MAGIC));
        let decoded = Project::decode(&encoded).unwrap();
        assert_eq!(decoded.metadata.settings.synth_slots, project.metadata.settings.synth_slots);
    }

    #[test]
    fn layered_rack_restores_independent_routing_and_grid_without_legacy_conversion() {
        use orb_engine::studio::acid_synth::PhraseLength;
        let mut project = Project::decode(include_bytes!("../../../../assets/demos/Low-Orbit.recall")).unwrap();
        let slot = &mut project.metadata.settings.synth_slots[1];
        assert!(slot.enabled && !slot.tb_active());
        slot.tb_enabled = Some(true);
        slot.edit_synth = Some(false);
        slot.set_length(PhraseLength::Bars(4));
        slot.set_step_rate(192);
        let bytes = project.encode().unwrap();
        assert!(bytes.starts_with(MODULAR_RACK_MAGIC));
        let loaded = Project::decode(&bytes).unwrap();
        let slot = &loaded.metadata.settings.synth_slots[1];
        assert!(slot.enabled && slot.tb_active() && !slot.editing_synth());
        assert_eq!((slot.step_count(), slot.ticks_per_step()), (16, 192));
    }

    #[test]
    fn main_panel_pins_roundtrip_in_order_per_slot_without_changing_audio() {
        use crate::studio::midi::acid::target;
        let mut project = Project::decode(include_bytes!("../../../../assets/demos/Low-Orbit.recall")).unwrap();
        assert!(project.metadata.main_panel.is_default());
        let original = project.metadata.settings.clone();
        for key in ["acidsynth2.route2.amount", "acidsynth1.cutoff", "acidsynth2.fm_ratio4"] {
            let (slot, field) = target(key).unwrap();
            assert!(project.metadata.main_panel.update(slot, field, true));
        }
        let bytes = project.encode().unwrap();
        assert!(bytes.starts_with(MODULAR_RACK_MAGIC));
        let saved = Project::decode(&bytes).unwrap();
        assert_eq!(saved.metadata.main_panel, project.metadata.main_panel);
        let pins: Vec<_> = saved.metadata.main_panel.fields(1).map(|field| field.id).collect();
        assert_eq!(pins, ["route2.amount", "fm_ratio4"]);
        assert_eq!(saved.metadata.settings, original);
    }

    #[test]
    fn old_bar_projects_reopen_on_the_original_grid_and_keep_all_hidden_steps() {
        use orb_engine::studio::acid_synth::PhraseLength;
        let mut project = Project::decode(include_bytes!("../../../../assets/demos/Low-Orbit.recall")).unwrap();
        let slot = &mut project.metadata.settings.synth_slots[1];
        slot.set_length(PhraseLength::Bars(128));
        slot.set_step_rate(384); // Older releases stored this Steps-mode rate but played bars at 48.
        slot.step_mut(2047).notes = [50, 57, 60, 65];
        let mut bytes = project.encode().unwrap();
        for magic in [EXTENDED_SYNTH_MAGIC, HYBRID_SYNTH_MAGIC] {
            bytes[..8].copy_from_slice(magic);
            let legacy = Project::decode(&bytes).unwrap();
            let mut restored = Project::decode(&legacy.encode().unwrap()).unwrap();
            let slot = &mut restored.metadata.settings.synth_slots[1];
            assert_eq!((slot.step_count(), slot.ticks_per_step()), (2048, 48));
            assert_eq!(slot.step(2047).notes, [50, 57, 60, 65]);
            slot.set_length(PhraseLength::Steps(16));
            assert_eq!(slot.ticks_per_step(), 384);
            slot.set_length(PhraseLength::Bars(2));
            assert_eq!((slot.step_count(), slot.ticks_per_step()), (4, 384));
            assert!(slot.legacy_128_bars);
            let encoded = restored.encode().unwrap();
            assert!(encoded.starts_with(BAR_RATE_MAGIC));
            let new = Project::decode(&encoded).unwrap();
            assert_eq!(new.metadata.settings.synth_slots, restored.metadata.settings.synth_slots);
        }
    }

    #[test]
    fn bank_budget_counts_all_lanes_without_imposing_a_duration_limit() {
        assert!(validate_bank([44100 * 181, 44100 * 181]).is_ok());
        assert!(validate_bank([MAX_FRAMES]).is_ok());
        assert!(validate_bank([MAX_FRAMES, 1]).is_err());
        assert!(validate_bank([usize::MAX, 1]).is_err());
    }

    #[test]
    fn portable_roundtrip_retains_last_step_and_embedded_audio_and_rejects_corruption() {
        let mut settings = Settings::default();
        // The legacy fixture predates factory level trims.
        for slot in &mut settings.synth_slots { slot.patch.trim_db = 0.0; }
        settings.lanes[7].bars = 64;
        settings.lanes[7].steps[1023] = 109;
        for (i, bank) in settings.drum_patterns.iter_mut().enumerate() {
            let bank = Arc::make_mut(bank);
            bank.patterns[31].length = if i == 0 { 32 } else { 64 };
            bank.patterns[31].steps[47][11] = 4;
        }
        let project = Project {
            metadata: Metadata {
                preserve_comp_bypass: false,
                live_patterns: Default::default(),
                scenes:Default::default(), macros:Default::default(),midi:Default::default(),
                settings,
                main_panel: Default::default(),
                names: std::array::from_fn(|i| format!("Lane {i}")),
                ir_name: "Test".into(),
                sidechain: Default::default(),
                closed_hat: Some(37),
            },
            song: rbs::Song::empty().write().unwrap(),
            waves: std::array::from_fn(|_| None),
            ir: Arc::new(Wave {
                frames: vec![[0.5, -0.25]; 64],
            }),
        };
        let bytes = project.encode().unwrap();
        assert!(bytes.starts_with(MAGIC));
        let loaded = Project::decode(&bytes).unwrap();
        assert_eq!(loaded.metadata.settings, project.metadata.settings);
        assert_eq!(loaded.ir.frames, project.ir.frames);
        assert_eq!(loaded.metadata.closed_hat, Some(37));
        // Reconstruct the older checksummed container, whose settings predate rack slots.
        let mut sections = &bytes[MAGIC.len()..];
        let mut old_metadata: toml::Table =
            toml::from_str(std::str::from_utf8(take(&mut sections, MAX_BYTES).unwrap()).unwrap())
                .unwrap();
        let old_settings = old_metadata
            .get_mut("settings")
            .unwrap()
            .as_table_mut()
            .unwrap();
        old_settings.remove("synth_slots");
        let mut legacy_bytes = MAGIC.to_vec();
        put(
            &mut legacy_bytes,
            toml::to_string(&old_metadata).unwrap().as_bytes(),
        )
        .unwrap();
        legacy_bytes.extend_from_slice(sections);
        let legacy = Project::decode(&legacy_bytes).unwrap();
        assert!(
            legacy
                .metadata
                .settings
                .synth_slots
                .iter()
                .all(|slot| !slot.enabled)
        );
        assert_eq!(legacy.metadata.settings, project.metadata.settings);
        let mut broken = bytes.clone();
        *broken.last_mut().unwrap() ^= 1;
        assert!(Project::decode(&broken).is_err());
        for len in [0, 7, 8, 19, bytes.len() - 1] {
            assert!(Project::decode(&bytes[..len]).is_err());
        }
    }
}
