//! Portable, versioned routing files. Device selection and enable state remain local.

use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Binding, Config, Kind, ValueRange, kind};

const FORMAT: &str = "openrb-midi-routing";
const VERSION: u32 = 1;
const MAX_BYTES: usize = 1024 * 1024;

/// Read the old application's settings once, only when the musician requests recovery.
pub(super) fn recover_v1(path: &Path, current: &mut Config) -> Result<usize, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut table: toml::Table = toml::from_str(&text).map_err(|e| format!("Invalid V1 settings: {e}"))?;
    let mut old: Config = table.remove("midi").ok_or("No MIDI settings found in V1")?
        .try_into().map_err(|e| format!("Invalid V1 MIDI settings: {e}"))?;
    old.sanitize();
    let previous_count = current.bindings.len();
    if current.port.is_none() && current.additional_inputs.is_empty() && previous_count == 0 {
        current.port.clone_from(&old.port);
        current.additional_inputs.clone_from(&old.additional_inputs);
        current.minimum_cc = old.minimum_cc;
        current.pickup = old.pickup;
        current.enabled |= old.enabled;
    }
    let old_ports = old.inputs();
    for &(input, name) in &old_ports {
        if !old.bindings.iter().any(|b| b.input == input)
            || current.inputs().iter().any(|(_, n)| *n == name) {
            continue;
        }
        // Append a missing device, preserving existing slot numbers and their bindings.
        let reserved = current.bindings.iter().map(|b| usize::from(b.input)).max().unwrap_or(0);
        let next = current.additional_inputs.len().max(reserved);
        if next < 15 {
            current.additional_inputs.resize_with(next, Default::default);
            current.additional_inputs.push(super::InputSettings {
                port: Some(name.to_owned()), minimum_cc: old.minimum_cc_for(input),
                ..Default::default()
            });
        }
    }
    for original in &old.bindings {
        let mut binding = original.clone();
        if let Some((_, name)) = old_ports.iter().find(|(i, _)| *i == original.input) {
            let Some((index, _)) = current.inputs().into_iter().find(|(_, n)| n == name) else {
                continue;
            };
            binding.input = index;
        }
        if current.bindings.iter().any(|b| b.target == binding.target ||
            (b.input, b.channel, b.controller) == (binding.input, binding.channel, binding.controller)) {
            continue;
        }
        if let Some(range) = old.ranges.get(&binding.target) {
            current.ranges.insert(binding.target.clone(), *range);
        }
        current.assign(binding);
    }
    Ok(current.bindings.len() - previous_count)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingPreset {
    format: String,
    version: u32,
    pickup: bool,
    bindings: Vec<Binding>,
    #[serde(default)]
    ranges: BTreeMap<String, ValueRange>,
}

#[cfg(test)]
mod recovery_tests {
    use super::*;

    #[test]
    fn v1_recovery_preserves_relearned_controls_and_remaps_named_ports() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("ui.toml");
        let settings = r#"[midi]
port = "UC-33e"
bindings = [
  { channel = 1, controller = 10, target = "studio.width" },
  { channel = 1, controller = 11, target = "studio.return" }
]
[midi.ranges."studio.return"]
max = 90
"#;
        std::fs::write(&path, settings).unwrap();
        let mut current = Config { port: Some("Keyboard".into()), ..Config::default() };
        current.additional_inputs.push(super::super::InputSettings {
            port: Some("UC-33e".into()), ..Default::default()
        });
        current.assign(Binding { input: 1, channel: 1, controller: 10, target: "studio.low_cut".into() });
        assert_eq!(recover_v1(&path, &mut current).unwrap(), 1);
        assert_eq!(recover_v1(&path, &mut current).unwrap(), 0);
        assert_eq!(current.bindings[1].input, 1);
        assert_eq!(current.ranges["studio.return"].max, 90);
        assert_eq!(std::fs::read_to_string(path).unwrap(), settings);
    }
}

impl RoutingPreset {
    pub fn from_config(config: &Config) -> Self {
        Self {
            format: FORMAT.into(),
            version: VERSION,
            pickup: config.pickup,
            bindings: config.bindings.clone(),
            ranges: config.ranges.clone(),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT || self.version != VERSION {
            return Err("Not a supported OpenRB MIDI routing file (expected version 1).".into());
        }
        if self.bindings.len() > super::targets().len() {
            return Err("Too many assignments in the routing file.".into());
        }
        let mut sources = HashSet::new();
        let mut targets = HashSet::new();
        for (id, range) in &self.ranges {
            if range.max > 127
                || !matches!(kind(id), Some(Kind::Knob | Kind::Fader | Kind::Number))
                || !self.bindings.iter().any(|b| &b.target == id)
            {
                return Err(format!("Invalid MIDI output range for {id}."));
            }
        }
        for b in &self.bindings {
            if b.input >= 16 || !(1..=16).contains(&b.channel) || (b.controller > 127 && !super::performance::notes_allowed(&b.target)) {
                return Err("A MIDI channel or CC number in the file is invalid.".into());
            }
            if kind(&b.target).is_none() {
                return Err(format!("Unknown MIDI target: {}", b.target));
            }
            if !sources.insert((b.input, b.channel, b.controller))
                || !targets.insert(b.target.as_str())
            {
                return Err("The file contains conflicting MIDI assignments.".into());
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<String, String> {
        self.validate()?;
        toml::to_string_pretty(self).map_err(|e| format!("Cannot encode routing: {e}"))
    }

    pub fn decode(text: &str) -> Result<Self, String> {
        if text.len() > MAX_BYTES {
            return Err("The routing file exceeds the 1 MB size limit.".into());
        }
        let preset: Self =
            toml::from_str(text).map_err(|e| format!("Invalid routing file: {e}"))?;
        preset.validate()?;
        Ok(preset)
    }

    /// Validation happens before modifying anything; ports and activation are not imported.
    pub fn apply(&self, config: &mut Config) -> Result<usize, String> {
        self.validate()?;
        config.bindings.clone_from(&self.bindings);
        config.ranges.clone_from(&self.ranges);
        config.pickup = self.pickup;
        Ok(self.bindings.len())
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|e| format!("Cannot open routing: {e}"))?;
        let mut text = String::new();
        file.take((MAX_BYTES + 1) as u64)
            .read_to_string(&mut text)
            .map_err(|e| format!("Cannot read routing: {e}"))?;
        Self::decode(&text)
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        crate::session::write_file(path, self.encode()?.as_bytes())
    }
}
