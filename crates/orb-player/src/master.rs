//! Studio keeps the song, preview and pad bus in float until the shared master.
//! Session controls and envelope state live outside the recalled song and scenes.

use super::{Audio, CALL_FRAMES, Player, RATE};
use orb_engine::{
    frame::{BLOCK, to_i16},
    studio::{limiter::Limiter, meter::Meter},
};
use std::sync::atomic::Ordering::Relaxed;

const AUTO: u32 = 0; // bare-engine playback retains its original int16 path
const ON: u32 = 1;
const BYPASS: u32 = 2;

impl Player {
    /// Explicitly select Studio master processing, even while the Studio
    /// assets are being prepared in the background.
    pub fn set_master_limiter(&self, on: bool) {
        self.monitor
            .limiter_mode
            .store(if on { ON } else { BYPASS }, Relaxed);
    }

    /// Positive gain reduction in dB. The meter holds short transients.
    pub fn limiter_reduction_db(&self) -> f32 {
        let loss = f32::from_bits(self.monitor.limiter_loss.load(Relaxed));
        if loss > 0.0 {
            -20.0 * (1.0 - loss).max(0.000_001).log10()
        } else {
            0.0
        }
    }
}

pub(super) struct Master {
    pub(super) mix: Box<[f32; 2 * CALL_FRAMES]>,
    pub(super) modern: bool,
    pub(super) enabled: bool,
    pub(super) meters: [Meter; 2],
    limiter: Limiter,
    meter_gain: f32,
    meter_hold: usize,
}

impl Default for Master {
    fn default() -> Self {
        Self {
            mix: Box::new([0.0; 2 * CALL_FRAMES]),
            modern: false,
            enabled: false,
            meters: Default::default(),
            limiter: Limiter::default(),
            meter_gain: 1.0,
            meter_hold: 0,
        }
    }
}

impl Audio {
    pub(super) fn begin_master(&mut self, count: usize) {
        let mode = self.monitor.limiter_mode.load(Relaxed);
        let master = &mut self.master;
        master.modern = mode != AUTO || self.current.frame.studio.is_some();
        master.enabled = master.modern && mode != BYPASS;
        master.limiter.set_enabled(master.enabled);
        if !master.enabled {
            master.meter_gain = 1.0;
            master.meter_hold = 0;
            self.monitor.limiter_loss.store(0, Relaxed);
        }
        if master.modern {
            master.mix[..2 * count].fill(0.0);
        }
    }

    pub(super) fn render_mix(&mut self, from: usize, to: usize, offset: usize) {
        if self.master.modern {
            self.current.render_device_f32(
                &mut self.master.mix[2 * from..2 * to],
                to - from,
                offset,
            );
        } else {
            self.current
                .render_device_blocks(&mut self.buf[2 * from..2 * to], to - from, offset);
        }
    }

    pub(super) fn finish_master(&mut self, count: usize, tempo: u32, start: f64) {
        let master = &mut self.master;
        let mix = &mut master.mix[..2 * count];
        if self.preview_on
            && let Some(p) = &self.preview
        {
            let audio = p.sample.audio();
            let rest = &audio[self.preview_pos..];
            for (&sample, frame) in rest.iter().zip(mix.as_chunks_mut::<2>().0) {
                let half = f32::from(sample / 2) / 32768.0;
                frame[0] += half;
                frame[1] += half;
            }
            self.preview_pos += rest.len().min(count);
            self.preview_on = self.preview_pos < audio.len();
        }
        self.pad_bus
            .process_samples(mix, tempo, start, self.was_running);

        for (i, &frame) in mix.as_chunks::<2>().0.iter().enumerate() {
            let [l, r] = master.limiter.process(frame);
            self.buf[i * 2] = to_i16(l);
            self.buf[i * 2 + 1] = to_i16(r);
            master.meters[0].sample(f64::from(l));
            master.meters[1].sample(f64::from(r));
            if (i + 1).is_multiple_of(BLOCK) {
                for meter in &mut master.meters {
                    meter.finish();
                }
            }

            let gain = master.limiter.gain();
            if gain < master.meter_gain {
                master.meter_gain = gain;
                master.meter_hold = RATE as usize / 8;
            } else if master.meter_hold > 0 {
                master.meter_hold -= 1;
            } else if (i + 1).is_multiple_of(BLOCK) {
                // Ease the display back after the hold (~55 ms). Audio gain
                // remains independent of the meter's slower visual response.
                let difference = gain - master.meter_gain;
                if difference < 0.0001 {
                    master.meter_gain = gain;
                } else {
                    master.meter_gain += difference * 0.026;
                }
            }
        }
        self.monitor
            .limiter_loss
            .store((1.0 - master.meter_gain).to_bits(), Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orb_engine::studio::{Studio, audio_file::Wave, convolution::Convolver, limiter::CEILING};
    use orb_engine::tables::Tables;
    use std::sync::Arc;

    #[test]
    fn studio_export_and_live_limiter_match_without_preclipping_the_louder_channel() {
        let session = || {
            let (player, mut audio) = Player::new(Arc::new(Tables::new()), None);
            let mut studio = Box::new(Studio::new(Box::new(
                Convolver::new(&[[0.0; 2]; 64]).unwrap(),
            )));
            studio.settings.sampler_bus.gain = 2.0;
            studio.settings.lanes[0].gain = 2.0;
            studio.sampler.replace(
                0,
                Some(Box::new(Wave {
                    frames: vec![[1.0, -0.25]; 8192],
                })),
            );
            studio.sampler.audition(0);
            audio.current.frame.studio = Some(studio);
            (player, audio)
        };
        let (player, mut audio) = session();
        assert_eq!(player.limiter_reduction_db().to_bits(), 0.0f32.to_bits());
        let mut live = [0; 4 * CALL_FRAMES];
        audio.render_i16(&mut live);
        let last = &live[live.len() - 2..];
        assert!(player.limiter_reduction_db() > 1.0);
        assert!(live.contains(&to_i16(CEILING)));
        assert!(last[0] > 24_000);
        assert!((i32::from(last[0]) + 4 * i32::from(last[1])).abs() < 5);

        let (_, mut offline) = session();
        let mut export = [0; 4 * CALL_FRAMES];
        offline.current.render(&mut export, 2 * CALL_FRAMES);
        assert_eq!(live, export);

        player.set_master_limiter(false);
        audio.render_i16(&mut live);
        assert!(live.contains(&i16::MAX));
        assert_eq!(player.limiter_reduction_db(), 0.0);
        player.set_master_limiter(true);
        audio.render_i16(&mut live);
        assert!(
            live.iter()
                .all(|s| s.unsigned_abs() <= to_i16(CEILING) as u16)
        );
        assert!(player.limiter_reduction_db() > 1.0);
    }
}
