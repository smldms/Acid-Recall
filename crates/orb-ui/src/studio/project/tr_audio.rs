//! SB extension. The active set and all scenes may share the same one-shot.
//! Payloads follow the original nine audio sections, in signed ID order.
use super::{MAX_AUDIO_BYTES, Metadata, Project, put, take};
use orb_engine::{samples::Sample, studio::kit};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(super) fn has_kits(m: &Metadata) -> bool {
    !kit::is_empty(&m.settings.kits)
        || m.scenes
            .snapshots()
            .any(|s| !kit::is_empty(&s.settings.kits))
}

fn pool(m: &Metadata) -> Result<BTreeMap<i64, &Arc<Sample>>, String> {
    let mut samples = BTreeMap::new();
    for settings in std::iter::once(&m.settings).chain(m.scenes.snapshots().map(|s| &s.settings)) {
        for lane in settings.kits.iter().flat_map(|k| &k.lanes) {
            lane.validate()?;
            match (&lane.asset, &lane.sample) {
                (Some(id), Some(sample)) if sample.frames() != 0 => {
                    let stored = samples.entry(*id).or_insert(sample);
                    if stored != &sample {
                        return Err("Conflicting TR samples".into());
                    }
                }
                (None, None) => {}
                _ => return Err("Missing TR sample".into()),
            }
        }
    }
    Ok(samples)
}

pub(super) fn append(project: &Project, out: &mut Vec<u8>) -> Result<(), String> {
    let mut used: usize = project
        .waves
        .iter()
        .flatten()
        .map(|w| w.frames.len() * 8)
        .sum();
    for (id, sample) in pool(&project.metadata)? {
        used += sample.frames() * 2;
        if used > MAX_AUDIO_BYTES {
            return Err("Sampler and TR kits exceed 240 MiB".into());
        }
        let pcm: Vec<_> = sample
            .audio()
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        if super::checksum(&pcm) as i64 != id {
            return Err("Invalid TR sample identity".into());
        }
        put(out, &pcm)?;
    }
    Ok(())
}

pub(super) fn restore(m: &mut Metadata, bytes: &mut &[u8], mut used: usize) -> Result<(), String> {
    let mut pool = BTreeMap::new();
    for settings in std::iter::once(&m.settings).chain(m.scenes.snapshots().map(|s| &s.settings)) {
        for lane in settings.kits.iter().flat_map(|k| &k.lanes) {
            lane.validate()?;
            if let Some(id) = lane.asset {
                pool.insert(id, None);
            }
        }
    }
    for (id, slot) in &mut pool {
        let raw = take(bytes, MAX_AUDIO_BYTES.saturating_sub(used))?;
        if raw.is_empty() || !raw.len().is_multiple_of(2) || super::checksum(raw) as i64 != *id {
            return Err("Invalid embedded TR sample".into());
        }
        used += raw.len();
        let pcm: Vec<_> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| i16::from_le_bytes(*x))
            .collect();
        *slot = Some(Arc::new(Sample::from_audio(&pcm)));
    }
    for settings in
        std::iter::once(&mut m.settings).chain(m.scenes.snapshots_mut().map(|s| &mut s.settings))
    {
        for lane in settings
            .kits
            .iter_mut()
            .flat_map(|k| &mut Arc::make_mut(k).lanes)
        {
            if let Some(id) = lane.asset {
                lane.sample = pool[&id].clone();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_shots_share_storage_and_survive_overwrite_in_later_scenes() {
        let mut p = Project::decode(include_bytes!(
            "../../../../../assets/demos/Foundry-IRON-137.recall"
        ))
        .unwrap();
        let drums = Arc::new(Sample::from_audio(&[0, -3000, 1192, 50, 0]));
        for scene in p.metadata.scenes.snapshots_mut() {
            let lane = &mut Arc::make_mut(&mut scene.settings.kits[1]).lanes[11];
            lane.import("Tôle".into(), drums.clone());
            lane.delay_ms = 15;
            lane.tune = -5;
            lane.decay = 80;
        }
        let scene_only = p.encode().unwrap();
        assert!(scene_only.starts_with(b"ORB338SB"));
        let scene_bank = Project::decode(&scene_only).unwrap().metadata.scenes;
        assert_eq!(scene_bank, p.metadata.scenes);
        Arc::make_mut(&mut p.metadata.settings.kits[1]).lanes[11]
            .import("NEW".into(), Arc::new(Sample::from_audio(&[0, 500, 0])));
        assert_eq!(pool(&p.metadata).unwrap().len(), 2);
        let mut data = p.encode().unwrap();
        let reopened = Project::decode(&data).unwrap();
        assert_eq!(reopened.metadata.settings, p.metadata.settings);
        let mut scenes = reopened.metadata.scenes.snapshots();
        let first = &scenes.next().unwrap().settings.kits[1].lanes[11];
        for s in scenes {
            assert!(Arc::ptr_eq(
                first.sample.as_ref().unwrap(),
                s.settings.kits[1].lanes[11].sample.as_ref().unwrap()
            ));
        }
        *data.last_mut().unwrap() ^= 1;
        assert!(Project::decode(&data).is_err());
        data.truncate(data.len() - 3);
        assert!(Project::decode(&data).is_err());
    }
}
