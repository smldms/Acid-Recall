//! Per-instrument Studio overrides. Index 0 is the TR accent lane, not a sound.
//! The project stores PCM once per distinct sample, shared by all scene snapshots.
use crate::samples::Sample;
use std::sync::Arc;

pub const INHERIT: u8 = 0;
pub const CLASSIC: u8 = 1;
pub const IRON: u8 = 2;
pub const USER: u8 = 3;
pub const FIRST_IRON: u8 = 4;
pub const LAST_IRON: u8 = FIRST_IRON + super::iron::VOICES.len() as u8 - 1;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Lane {
    pub source: u8,
    pub tune: i8,
    pub decay: u8,
    pub delay_ms: u8,
    /// Per-voice send to the shared, tempo-synced native delay.
    pub delay_send: u8,
    pub name: String,
    pub asset: Option<i64>,
    #[serde(skip)]
    pub sample: Option<Arc<Sample>>,
}

impl Default for Lane {
    fn default() -> Self {
        Self {
            source: INHERIT,
            tune: 0,
            decay: 127,
            delay_ms: 0,
            delay_send: 0,
            name: String::new(),
            asset: None,
            sample: None,
        }
    }
}

impl Lane {
    pub fn import(&mut self, name: String, sample: Arc<Sample>) {
        self.source = USER;
        self.name = name.chars().filter(|c| !c.is_control()).take(96).collect();
        self.asset = Some(sample_id(&sample));
        self.sample = Some(sample);
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.source > LAST_IRON
            || !(-24..=24).contains(&self.tune)
            || self.decay > 127
            || self.delay_ms > 50
            || self.delay_send > 127
            || self.name.chars().count() > 96
            || self.name.chars().any(char::is_control)
            || (self.source == USER && self.asset.is_none())
        {
            return Err("Invalid TR sound, tuning, decay, timing, or delay send".into());
        }
        Ok(())
    }
}

/// Matches the Studio section checksum for little-endian PCM. Identity is
/// checked again against the actual audio when writing and reading a project.
pub fn sample_id(s: &Sample) -> i64 {
    s.audio()
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .fold(0xcbf29ce484222325u64, |h, x| {
            (h ^ u64::from(x)).wrapping_mul(0x100000001b3)
        }) as i64
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Kit {
    pub lanes: [Lane; 12],
    /// BD only. Zero bypasses the transient and body shaper in existing sets.
    #[serde(default)]
    pub impact: u8,
}

pub fn is_empty(kits: &[Arc<Kit>; 2]) -> bool {
    kits.iter()
        .all(|k| k.impact == 0 && k.lanes.iter().all(|l| *l == Lane::default()))
}
