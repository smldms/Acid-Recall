//! Dedicated parallel kick return. All delay memory is prepared with Studio, never on a hit.
use crate::frame::Block;

pub const PRESETS: [(&str, [f32; 6]); 8] = [
    ("Basement", [0.42, 0.26, 0.18, 0.23, 0.60, 0.12]),
    ("Bunker", [0.55, 0.42, 0.24, 0.48, 0.84, 0.18]),
    ("Warehouse", [0.42, 0.90, 0.55, 0.19, 0.65, 0.91]),
    ("Factory", [0.45, 0.46, 0.88, 0.82, 0.64, 0.56]),
    ("Concrete", [0.54, 0.14, 0.48, 0.69, 0.86, 0.13]),
    ("Underground", [0.51, 0.81, 0.12, 0.33, 0.70, 0.35]),
    ("Freetek", [0.57, 0.23, 0.62, 0.76, 0.92, 0.28]),
    ("Apocalypse", [0.62, 0.85, 0.70, 1.0, 0.90, 0.82]),
];
pub const KNOBS: [&str; 6] = ["depth", "length", "tone", "dirt", "pump", "width"];
pub const DIVISIONS: [&str; 4] = ["1/4", "1/2", "1", "2"];

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Rumble {
    pub enabled: bool,
    /// 0/1 = TR-808/TR-909, 2 = both, 3..=10 = isolated sampler lane.
    pub source: u8,
    pub sync: bool,
    pub values: [f32; 6],
}

impl Default for Rumble {
    fn default() -> Self {
        Self {
            enabled: false,
            source: 1,
            sync: false,
            values: PRESETS[1].1,
        }
    }
}

impl Rumble {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn sanitize(&mut self) {
        self.source = self.source.min(10);
        for x in &mut self.values {
            *x = if x.is_finite() {
                x.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }

    pub fn division(&self) -> usize {
        (self.values[1].clamp(0.0, 1.0) * 3.0).round() as usize
    }

    pub fn length_ms(&self, bpm: f32) -> f32 {
        if self.sync {
            [0.25, 0.5, 1.0, 2.0][self.division()] * 60_000.0 / bpm.clamp(20.0, 500.0)
        } else {
            120.0 + self.values[1] * 2280.0
        }
    }
}

const LENGTHS: [usize; 4] = [1061, 1429, 1879, 2371];

pub(super) struct Return {
    // Buffers have disjoint fixed lengths. Feedback is an orthogonal reflection
    // followed by a strictly contracting gain per delay line and a damping pole.
    lines: [Box<[f32]>; 4],
    index: [usize; 4],
    damp: [f32; 4],
    feedback: [f32; 4],
    pub(super) bd: [Block; 2],
    pub(super) bpm: f32,
    send: [f32; 10],
    hp: f32,
    lp: f32,
    side_low: [f32; 2],
    controls: [f32; 6],
    envelope: f32,
    release: f32,
    tail: usize,
}

impl Default for Return {
    fn default() -> Self {
        Self {
            lines: LENGTHS.map(|n| vec![0.0; n].into_boxed_slice()),
            index: [0; 4],
            damp: [0.0; 4],
            feedback: [0.0; 4],
            bd: [[0.0; 64]; 2],
            bpm: 120.0,
            send: [0.0; 10],
            hp: 0.0,
            lp: 0.0,
            side_low: [0.0; 2],
            controls: [0.0; 6],
            envelope: 0.0,
            release: 0.0,
            tail: 0,
        }
    }
}

fn smooth(x: &mut f32, target: f32) {
    *x += 0.005 * (target - *x);
    if (*x - target).abs() < 0.00001 {
        *x = target;
    }
}

impl Return {
    pub(super) fn mix(
        &mut self,
        settings: &Rumble,
        samples: &[Block; 8],
        sampler_gain: f32,
        left: &mut Block,
        right: &mut Block,
    ) {
        let active = settings.enabled && settings.values[0] > 0.0;
        if !active && self.tail == 0 {
            return;
        }
        let mut target = settings.values;
        let mut sends = [0.0; 10];
        if active {
            self.tail = 44_100 * 8;
            match settings.source {
                0 | 1 => sends[settings.source as usize] = 1.0,
                2 => {
                    sends[0] = 0.5;
                    sends[1] = 0.5;
                }
                3..=10 => sends[settings.source as usize - 1] = sampler_gain,
                _ => {}
            }
        } else {
            target[0] = 0.0;
            self.tail = self.tail.saturating_sub(64);
        }
        let decay = settings.length_ms(self.bpm).clamp(40.0, 6000.0);
        let feedback = LENGTHS.map(|n| (-6.907755 * n as f32 / (decay * 44.1)).exp().min(0.97));
        let release = (-1.0 / (44.1 * (decay * 0.20).clamp(30.0, 290.0))).exp();
        for j in 0..64 {
            for (x, to) in self.controls.iter_mut().zip(target) {
                smooth(x, to);
            }
            let [depth, _, tone, dirt, pump, width] = self.controls;
            let mut dry = 0.0;
            for (i, (s, to)) in self.send.iter_mut().zip(sends).enumerate() {
                if *s != 0.0 || to != 0.0 {
                    smooth(s, to);
                    let x = if i < 2 {
                        self.bd[i][j]
                    } else {
                        samples[i - 2][j]
                    };
                    if x.is_finite() {
                        dry += x.clamp(-2.0, 2.0) * *s;
                    }
                }
            }
            smooth(&mut self.release, release);
            self.envelope = (self.envelope * self.release).max((dry.abs() * 4.0).min(1.0));
            if self.envelope < 1e-16 {
                self.envelope = 0.0;
            }
            let taps: [f32; 4] = std::array::from_fn(|i| self.lines[i][self.index[i]]);
            let half_sum = 0.5 * taps.iter().sum::<f32>();
            for i in 0..4 {
                smooth(&mut self.feedback[i], feedback[i]);
                let reflected = taps[i] - half_sum;
                self.damp[i] += (0.10 + tone * 0.25) * (reflected - self.damp[i]);
                if self.damp[i].abs() < 1e-16 {
                    self.damp[i] = 0.0;
                }
                self.lines[i][self.index[i]] = dry * 0.5 + self.damp[i] * self.feedback[i];
                self.index[i] += 1;
                if self.index[i] == LENGTHS[i] {
                    self.index[i] = 0;
                }
            }
            // DC rejection, tone and compensated soft clipping are outside the feedback path.
            self.hp += 0.00356 * (half_sum - self.hp);
            self.lp += (0.013 + 0.128 * tone * tone) * (half_sum - self.hp - self.lp);
            if self.hp.abs() < 1e-16 {
                self.hp = 0.0;
            }
            if self.lp.abs() < 1e-16 {
                self.lp = 0.0;
            }
            let push = self.lp * (1.0 + 14.0 * dirt);
            let mid = push / ((1.0 + push.abs()) * (1.0 + 1.5 * dirt));
            let mut side = (taps[0] - taps[1] + taps[2] - taps[3]) * 0.35;
            for low in &mut self.side_low {
                *low += 0.01695 * (side - *low);
                if low.abs() < 1e-16 {
                    *low = 0.0;
                }
                side -= *low;
            }
            let side = width * side / (1.0 + 2.0 * side.abs());
            let wet = depth * (1.0 - pump * self.envelope) * 0.75;
            if wet > 0.0 {
                for (out, add) in [(&mut left[j], mid + side), (&mut right[j], mid - side)] {
                    // Leave the direct signal untouched, only spend the available headroom.
                    let headroom = (1.0 - out.abs()).max(0.0);
                    *out += (add * wet).clamp(-headroom, headroom);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synced_decay_and_invalid_project_values() {
        let mut r = Rumble {
            enabled: true,
            sync: true,
            source: 255,
            values: [f32::NAN; 6],
        };
        r.sanitize();
        assert_eq!(r.source, 10);
        assert_eq!(r.values, [0.; 6]);
        for i in 0..4 {
            r.values[1] = i as f32 / 3.0;
            assert_eq!(r.length_ms(150.0), 100.0 * (1 << i) as f32);
        }
    }

    fn render(source: u8, feeding: u8, depth: f32) -> Vec<f32> {
        let mut dsp = Return::default();
        let mut r = Rumble {
            enabled: true,
            source,
            ..Default::default()
        };
        r.values[0] = depth;
        let mut out = Vec::new();
        for b in 0..130 {
            let kick = if b < 4 { [0.7; 64] } else { [0.0; 64] };
            let mut taps = [[0.0; 64]; 8];
            if feeding == 2 {
                dsp.bd = [kick; 2];
            } else if feeding < 2 {
                dsp.bd[feeding as usize] = kick;
            } else {
                taps[feeding as usize - 3] = kick;
            }
            let mut l = [0.0; 64];
            let mut right = l;
            dsp.mix(&r, &taps, 1.0, &mut l, &mut right);
            out.extend(l);
        }
        out
    }

    #[test]
    fn both_balances_inputs_and_no_unselected_lane_bleeds() {
        let selected = render(1, 1, 1.);
        assert!(selected.iter().any(|x| x.abs() > 1e-4));
        assert_eq!(render(2, 2, 1.), selected);
        assert_eq!(render(10, 10, 1.), selected);
        for dry in [
            render(0, 1, 1.),
            render(1, 0, 1.),
            render(9, 10, 1.),
            render(10, 1, 1.),
            render(1, 1, 0.),
        ] {
            assert!(dry.iter().all(|&x| x == 0.0));
        }
    }

    #[test]
    fn switching_while_rolling_stays_finite_decays_and_bypass_recovers_dry() {
        let mut dsp = Return::default();
        let mut r = Rumble {
            enabled: true,
            ..Default::default()
        };
        let mut peak = 0.0f32;
        for i in 0..5000 {
            if i < 1000 {
                r.values = PRESETS[(i / 10) % 8].1;
                r.source = (i % 3) as u8;
                dsp.bpm = [135., 150., 160.][i % 3];
                r.sync = i % 2 == 0;
            } else if i == 4900 {
                r.enabled = false;
            }
            dsp.bd = if i < 1000 && i % 10 == 0 {
                [[2.; 64]; 2]
            } else {
                [[0.; 64]; 2]
            };
            let mut l = [0.1; 64];
            let mut right = l;
            dsp.mix(&r, &[[0.; 64]; 8], 1.0, &mut l, &mut right);
            for s in l.into_iter().chain(right) {
                assert!(s.is_finite() && s.abs() <= 1.);
                if i < 1000 {
                    peak = peak.max((s - 0.1).abs());
                }
                if i > 4800 {
                    assert!((s - 0.1).abs() < 0.0001);
                }
                if i > 4990 {
                    assert_eq!(s, 0.1);
                }
            }
        }
        assert!(peak > 1e-3);
    }
}
