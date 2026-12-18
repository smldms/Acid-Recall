//! Single pending musical transaction, prepared on the control thread. Queue ownership
//! and all old storage return through the normal garbage ring after the boundary.
use super::{Audio, Command, Garbage, PatternShape, Player, Queued};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

#[derive(Default)]
pub(super) struct Monitor {
    tick: AtomicU64,
    load: AtomicU32,
    peak: AtomicU32,
    counts: [AtomicU64; 21],
    late: AtomicU64,
}
impl Monitor {
    pub(super) fn record(&self, frames: usize, rate: u32, elapsed: std::time::Duration) {
        if frames == 0 {
            return;
        }
        let fraction = elapsed.as_secs_f64() * rate as f64 / frames as f64;
        let load = (fraction * 10000.).round() as u32;
        self.load.store(load, Relaxed);
        self.peak.fetch_max(load, Relaxed);
        self.counts[((fraction * 20.).ceil() as usize).min(20)].fetch_add(1, Relaxed);
        if fraction > 1. {
            self.late.fetch_add(1, Relaxed);
        }
    }
}
pub struct Scene {
    at: u64,
    actions: std::collections::VecDeque<Queued>,
}
impl Player {
    pub fn scene_tick(&self) -> u64 {
        self.monitor.tick.load(Relaxed)
    }
    pub fn audio_load(&self) -> f32 {
        self.monitor.load.load(Relaxed) as f32 / 100.
    }
    /// Peak and upper edge of the p99 bin (% of device budget), deadline misses.
    pub fn audio_metrics(&self) -> (f32, f32, u64) {
        let counts = self.monitor.counts.each_ref().map(|n| n.load(Relaxed));
        let mut remain = counts.iter().sum::<u64>() * 99;
        let mut p99 = 0.;
        let peak = self.monitor.peak.load(Relaxed) as f32 / 100.;
        for (i, n) in counts.iter().enumerate() {
            remain = remain.saturating_sub(n * 100);
            if remain == 0 {
                p99 = if i == 20 { peak } else { i as f32 * 5. };
                break;
            }
        }
        (peak, p99, self.monitor.late.load(Relaxed))
    }
    pub fn cancel_scene(&mut self) -> bool {
        self.collect_garbage();
        self.commands.push(Queued::Scene(None)).is_ok()
    }
    pub fn schedule_scene(&mut self, at: u64, commands: Vec<Command>) -> bool {
        self.collect_garbage();
        let mut storage = 1;
        for cmd in &commands {
            match cmd {
                Command::DeviceParam { .. }
                | Command::MixerChannel { .. }
                | Command::MixerGlobal { id: 1 | 2, .. }
                | Command::Sidechain(_)
                | Command::ClosedHatLevel(_) => (),
                Command::Pattern {
                    device,
                    bytes,
                    pattern,
                } if *pattern < 32
                    && PatternShape::of(*device).map(|p| p.len) == Some(bytes.len()) =>
                {
                    storage += 1
                }
                Command::StudioSettings(s) if s.lanes.iter().all(|l| l.steps.len() == 1024) => {
                    storage += 1
                }
                _ => return false,
            }
        }
        if storage > 6 || commands.len() > 192 {
            return false;
        }
        let actions = commands.into_iter().map(Queued::from_command).collect();
        self.commands
            .push(Queued::Scene(Some(Box::new(Scene { at, actions }))))
            .is_ok()
    }
}
impl Audio {
    pub(super) fn stage_scene(&mut self, next: Option<Box<Scene>>) {
        if let Some(old) = std::mem::replace(&mut self.armed_scene, next) {
            self.throw(Garbage::Scene(old))
        }
    }
    pub(super) fn render_scene_blocks(&mut self, count: usize, offset: usize) {
        use orb_engine::frame::BLOCK;
        let running = self.current.playing();
        let delta = f64::from(self.current.frame.seq.globals.tempo) * orb_engine::seq::TEMPO_STEP;
        if !running || !self.was_running {
            self.live_tick = self.current.frame.seq.pos.max(0.);
        }
        self.was_running = running;
        let end = if running {
            self.live_tick + delta * (count / BLOCK) as f64
        } else {
            self.live_tick
        };
        let mut split = count;
        if let Some(pending) = self.armed_scene.as_ref()
            && pending.at as f64 <= end
            && self.garbage.slots() >= 6
        {
            // Apply ahead of the block that crosses the boundary, before device latches.
            split = (((pending.at as f64 - self.live_tick) / delta.max(1e-10))
                .ceil()
                .max(1.) as usize
                - 1)
            .min(count / BLOCK - 1)
                * BLOCK;
        }
        if split > 0 {
            self.current
                .render_device_blocks(&mut self.buf[..2 * split], split, offset);
        }
        if split < count {
            if let Some(mut pending) = self.armed_scene.take() {
                while let Some(action) = pending.actions.pop_front() {
                    self.apply_queued(action);
                }
                self.throw(Garbage::Scene(pending));
            }
            self.current.render_device_blocks(
                &mut self.buf[2 * split..2 * count],
                count - split,
                offset + split,
            );
        }
        self.live_tick = end;
        self.monitor.tick.store(end as u64, Relaxed);
    }
}
