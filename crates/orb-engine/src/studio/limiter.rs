//! Zero-latency, stereo-linked sample peak limiter at the Studio master.
//! The ceiling leaves 1 dB of headroom. There is no makeup gain. Holding
//! the gain between adjacent sub-bass crests avoids modulating the kick.

pub const CEILING: f32 = 0.891_250_9; // -1 dBFS

pub struct Limiter {
    enabled: bool,
    gain: f64,
    hold: u32,
    hold_frames: u32,
    release: f64,
}

impl Default for Limiter {
    fn default() -> Self {
        Self::at_rate(44_100)
    }
}

impl Limiter {
    pub fn at_rate(rate: u32) -> Self {
        let hz = f64::from(rate.max(1));
        Self {
            enabled: true,
            gain: 1.0,
            hold: 0,
            hold_frames: (hz * 0.016).ceil() as u32,
            release: 1.0 - (-1.0 / (0.065 * hz)).exp(),
        }
    }

    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.gain = 1.0;
            self.hold = 0;
        }
    }

    pub fn gain(&self) -> f32 {
        self.gain as f32
    }

    #[inline]
    pub fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let [l, r] = frame.map(|x| if x.is_finite() { x } else { 0.0 });
        if !self.enabled {
            return [l, r];
        }
        let peak = l.abs().max(r.abs());
        if self.hold > 0 {
            self.hold -= 1;
        } else if self.gain < 1.0 {
            self.gain += (1.0 - self.gain) * self.release;
            if self.gain >= 0.999999 {
                self.gain = 1.0;
            }
        }
        if peak > CEILING {
            let safe = f64::from(CEILING) / f64::from(peak);
            if safe <= self.gain {
                self.gain = safe;
                self.hold = self.hold_frames;
            }
        }
        // Fence the last ULP after division/multiplication.
        [l, r].map(|x| (x * self.gain()).clamp(-CEILING, CEILING))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_below_ceiling_and_linked_on_first_too_loud_sample() {
        let mut limiter = Limiter::default();
        for dry in [[0.08, -0.75], [0.0, 0.0], [-CEILING, CEILING]] {
            assert_eq!(limiter.process(dry), dry);
        }
        let [l, r] = limiter.process([0.75, -3.0]);
        assert!((r + CEILING).abs() < 1e-6);
        assert!((l + r * 0.25).abs() < 1e-6);
        assert_eq!(limiter.process([-3.0, 0.75]), [r, l]);
        limiter.set_enabled(false);
        assert_eq!(limiter.gain(), 1.0);
        assert_eq!(limiter.process([-2.0, 1.0]), [-2.0, 1.0]);
        limiter.set_enabled(true);
        assert_eq!(limiter.process([0.5, 0.0]), [0.5, 0.0]);
    }

    #[test]
    fn gain_stays_flat_between_bass_crests_then_recovers_smoothly_at_each_rate() {
        for hz in [44_100, 48_000, 96_000] {
            let mut limiter = Limiter::at_rate(hz);
            limiter.process([2.0, 0.0]);
            let gain = limiter.gain();
            for i in 0..hz {
                let x = if i % (hz / 70) == 0 { 2.0 } else { 0.25 };
                limiter.process([x; 2]);
                assert_eq!(limiter.gain(), gain);
            }
            for _ in 0..hz {
                let before = limiter.gain();
                limiter.process([0.2; 2]);
                assert!((0.0..0.001).contains(&(limiter.gain() - before)));
            }
            assert_eq!(limiter.gain(), 1.0);
        }
    }

    #[test]
    fn rejects_nonfinite_values_without_poisoning_both_channels() {
        let mut limiter = Limiter::default();
        assert_eq!(limiter.process([f32::NAN, 0.125]), [0.0, 0.125]);
        for x in [f32::INFINITY, -f32::MAX, 1e20, 1.05, 0.5] {
            let out = limiter.process([x, -x]);
            assert!(out.iter().all(|v| v.is_finite() && v.abs() <= CEILING));
        }
    }
}
