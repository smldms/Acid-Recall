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
/// Index 0 on the cadence selector is the original diffuse return.
/// The four rhythm settings can also be used with any of the legacy patches.
pub const GROOVES: [(&str, [f32; 6]); 4] = [
    ("Gallop", [0.23, 0.68, 0.26, 0.52, 0.90, 0.16]),
    ("Triplet", [0.23, 0.67, 0.29, 0.45, 0.82, 0.22]),
    ("Offbeat", [0.71, 0.40, 0.18, 0.39, 0.86, 0.10]),
    ("Forge", [0.72, 0.88, 0.51, 0.86, 0.92, 0.30]),
];
pub const KNOBS: [&str; 6] = ["depth", "length", "tone", "dirt", "pump", "width"];
pub const DIVISIONS: [&str; 4] = ["1/4", "1/2", "1", "2"];

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Rumble {
    pub enabled: bool,
    /// 0/1 = TR-808/TR-909, 2 = both, 3..=10 = isolated sampler lane.
    pub source: u8,
    // Explicit field defaults keep existing projects and USER entries on their
    // original free/synced diffuse return when deserializing pre-groove data.
    #[serde(default)]
    pub sync: bool,
    #[serde(default)]
    pub cadence: u8,
    pub values: [f32; 6],
}

impl Default for Rumble {
    fn default() -> Self {
        Self {
            enabled: false,
            source: 1,
            sync: true,
            cadence: 1,
            values: GROOVES[0].1,
        }
    }
}

impl Rumble {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    /// Choose a factory sound without changing the source or bypass state.
    pub fn apply_groove(&mut self, cadence: u8) {
        if let Some(index) = cadence.checked_sub(1)
            && let Some((_, values)) = GROOVES.get(usize::from(index))
        {
            self.cadence = cadence;
            self.sync = true;
            self.values = *values;
        }
    }

    pub fn sanitize(&mut self) {
        self.source = self.source.min(10);
        if self.cadence as usize > GROOVES.len() {
            self.cadence = 0;
        }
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

// Three sixteenth positions and a pair of eighth triplets relative to the
// actual BD attack. 3/4 beat at the minimum 20 BPM is 99,225 samples.
const DELAY_SIZE: usize = 1 << 17;
const WEIGHTS: [[f32; 5]; GROOVES.len() + 1] = [
    // 1/4  1/3  1/2   2/3   3/4 beat
    [0.0; 5],
    [0.58, 0.0, 1.00, 0.0, 0.69],
    [0.0, 0.88, 0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0, 0.0, 0.0],
    [0.96, 0.0, 0.0, 0.76, 0.0],
];

/// Feed-forward only. No oscillator, free-running trigger or feedback path.
/// The same filtered kick drives all five taps, so changing groove does not
/// clear the tail, restart the clock or allocate in the audio callback.
struct Roll {
    line: Box<[f32]>,
    cursor: usize,
    offsets: [usize; 5],
    previous: [usize; 5],
    fade: f32,
    gains: [f32; 5],
    amount: f32,
    follower: f32,
    pulse: f32,
    duck: f32,
    hp: f32,
    lp: f32,
}

impl Default for Roll {
    fn default() -> Self {
        Self {
            line: vec![0.0; DELAY_SIZE].into_boxed_slice(),
            cursor: 0,
            offsets: [0; 5],
            previous: [0; 5],
            fade: 1.0,
            gains: [0.0; 5],
            amount: 0.0,
            follower: 0.0,
            pulse: 0.0,
            duck: 0.0,
            hp: 0.0,
            lp: 0.0,
        }
    }
}

impl Roll {
    fn prepare(&mut self, bpm: f32) -> f32 {
        let beat = 44_100.0 * 60.0 / bpm.clamp(20.0, 500.0);
        // Keep both read heads stationary during a tempo edit to avoid a pitch sweep.
        let offsets = [3., 4., 6., 8., 9.].map(|n| (beat * n / 12.0).round() as usize);
        if self.fade >= 1.0 && self.offsets != offsets {
            if self.offsets[0] != 0 {
                self.previous = self.offsets;
                self.fade = 0.0;
            }
            self.offsets = offsets;
        }
        (-1.0 / (0.145 * beat).clamp(800.0, 4900.0)).exp()
    }

    fn sample(&mut self, dry: f32, cadence: usize, release: f32, tone: f32, dirt: f32) -> f32 {
        // Compare the rectified signal with a slower envelope. A long ringing
        // bass drum mustn't hold the ducker closed or smear successive taps.
        let level = dry.abs();
        self.follower +=
            (level - self.follower) * if level > self.follower { 0.002 } else { 0.0002 };
        self.pulse =
            (self.pulse * release).max(((level - 1.65 * self.follower) * 40.0).clamp(0.0, 1.0));
        self.duck += 0.06 * ((1.55 * self.pulse).min(1.0) - self.duck);
        // Shape the body before delaying it. Remove DC and take the click
        // out before soft saturation. The rhythmic body stays centered.
        self.hp += 0.00356 * (dry * self.pulse - self.hp);
        self.lp += (0.013 + 0.043 * tone * tone) * (dry * self.pulse - self.hp - self.lp);
        for state in [
            &mut self.follower,
            &mut self.pulse,
            &mut self.duck,
            &mut self.hp,
            &mut self.lp,
        ] {
            if state.abs() < 1e-16 {
                *state = 0.0;
            }
        }
        self.line[self.cursor] = self.lp;
        smooth(&mut self.amount, if cadence == 0 { 0.0 } else { 1.0 });
        let mut sum = 0.0;
        for (i, (gain, target)) in self.gains.iter_mut().zip(WEIGHTS[cadence]).enumerate() {
            if *gain == 0.0 && target == 0.0 {
                continue;
            }
            smooth(gain, target);
            let tap = |delay| self.line[self.cursor.wrapping_sub(delay) & (DELAY_SIZE - 1)];
            let mut s = tap(self.offsets[i]);
            if self.fade < 1.0 {
                s += (1.0 - self.fade) * (tap(self.previous[i]) - s);
            }
            sum += s * *gain;
        }
        self.fade = (self.fade + 1.0 / 256.0).min(1.0);
        self.cursor = (self.cursor + 1) & (DELAY_SIZE - 1);
        let push = sum * (2.5 + 9.0 * dirt);
        push / ((1.0 + push.abs()) * (1.0 + 0.85 * dirt))
    }
}

/// Stereo texture is a parallel branch. The delay decorrelates the harmonics
/// of each groove tap from its mono attack. Nothing feeds back to the kick.
struct Reflections {
    delay: Box<[f32]>,
    cursor: usize,
    tone: f32,
    high_pass: [[f32; 2]; 2],
}

impl Default for Reflections {
    fn default() -> Self {
        Self {
            delay: vec![0.0; 331].into_boxed_slice(), // 7.5 ms at 44.1 kHz
            cursor: 0,
            tone: 0.0,
            high_pass: [[0.0; 2]; 2],
        }
    }
}

impl Reflections {
    fn sample(&mut self, taps: [f32; 4], pulse: f32, tone: f32) -> f32 {
        // The rhythmic component carries most of the energy in Gallop and
        // Triplet. Shape it upstream of the crossover to leave the sub mono.
        let room = taps[0] - taps[1] + taps[2] - taps[3];
        let push = 3.0 * room + 5.0 * pulse;
        let grain = push / (1.0 + push.abs());
        self.tone += (0.09 + 0.2 * tone) * (grain - self.tone);
        if self.tone.abs() < 1e-16 {
            self.tone = 0.0;
        }
        let mut x = self.delay[self.cursor];
        self.delay[self.cursor] = self.tone;
        self.cursor += 1;
        if self.cursor == self.delay.len() {
            self.cursor = 0;
        }

        // Two Butterworth high-pass sections at 180 Hz (TPT state variable).
        // G = tan(pi * 180 / 44100). Roll off the side at 24 dB/octave.
        const G: f32 = 0.012_823_53;
        const Q_INV: f32 = std::f32::consts::SQRT_2;
        const A: f32 = 1.0 / (1.0 + G * (G + Q_INV));
        for [bp, lp] in &mut self.high_pass {
            x = A * (x - (Q_INV + G) * *bp - *lp);
            let band = G * x + *bp;
            *bp += 2.0 * G * x;
            *lp += 2.0 * G * band;
            if bp.abs() + lp.abs() < 1e-16 {
                *bp = 0.0;
                *lp = 0.0;
            }
        }
        x
    }
}

/// Unity-peak, 56 Hz band-pass for the kick body and delayed low end.
/// Topology-preserving state-variable filter at the engine rate of 44.1 kHz.
/// The two paths are driven entirely by the selected input. No keyed notes
/// or free-running oscillator, so tuning follows the source.
#[derive(Default)]
struct BassBand {
    band: f32,
    low: f32,
}

impl BassBand {
    #[inline]
    fn sample(&mut self, input: f32, damping: f32) -> f32 {
        const G: f32 = 0.003_989_345; // tan(pi * 56 / 44100)
        let high = (input - (damping + G) * self.band - self.low) / (1.0 + G * (damping + G));
        let bp = self.band + G * high;
        self.band += 2.0 * G * high;
        self.low += 2.0 * G * bp;
        if self.band.abs() + self.low.abs() < 1e-16 {
            *self = Self::default();
        }
        bp * damping
    }
}

#[derive(Default)]
struct KickBody {
    direct: BassBand,
    roll: BassBand,
    attack: f32,
    dc: f32,
}

impl KickBody {
    fn sample(
        &mut self,
        dry: f32,
        pulse: f32,
        depth: f32,
        dirt: f32,
        envelope: &Roll,
    ) -> (f32, f32) {
        let body = self.direct.sample(dry, 1.12);
        // A 16 ms attack, squared, lets the original beater through before
        // the reinforcement arrives. The room and taps duck independently.
        self.attack += 0.0014 * (envelope.duck - self.attack);
        if self.attack < 1e-16 {
            self.attack = 0.0;
        }
        // Fade out the boost for already-heavy drums. The slow rectified
        // level halves the extra gain at ~0.118, regardless of accent flags.
        let x = envelope.follower * 8.5;
        let square = x * x;
        let pressure = 2.7 / (1.0 + square * square);
        let direct = body * pressure * self.attack * self.attack;
        let shape = 12.0 + 26.0 * dirt;
        let direct = direct / (1.0 + shape * direct * direct).sqrt();
        // Saturate depth gradually, keeping room for high Depth patches.
        let gain = 7.35 * depth / (1.0 + 4.0 * depth);
        let roll = self.roll.sample(pulse, 0.92);
        // An even harmonic gives the roll some presence above the sub.
        // Remove the bias before the ducker opens on each offbeat.
        let edge = (roll * 3.2).clamp(-1.0, 1.0);
        let edge = edge * edge;
        self.dc += 0.005 * (edge - self.dc);
        if self.dc.abs() < 1e-16 {
            self.dc = 0.0;
        }
        let color = 0.55 * dirt * (edge - self.dc);
        (direct * gain, 0.38 * pulse + 1.65 * roll + color)
    }
}

pub(super) struct Return {
    body: KickBody,
    roll: Roll,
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
    reflections: Reflections,
    controls: [f32; 6],
    envelope: f32,
    release: f32,
    tail: usize,
}

impl Default for Return {
    fn default() -> Self {
        Self {
            body: KickBody::default(),
            roll: Roll::default(),
            lines: LENGTHS.map(|n| vec![0.0; n].into_boxed_slice()),
            index: [0; 4],
            damp: [0.0; 4],
            feedback: [0.0; 4],
            bd: [[0.0; 64]; 2],
            bpm: 120.0,
            send: [0.0; 10],
            hp: 0.0,
            lp: 0.0,
            reflections: Reflections::default(),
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
        let cadence = usize::from(settings.cadence).min(GROOVES.len());
        let roll_release = self.roll.prepare(self.bpm);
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
            let pulse = self.roll.sample(dry, cadence, roll_release, tone, dirt);
            let reflections = self.reflections.sample(taps, pulse, tone);
            let side = 0.60 * reflections * width * (1.5 - 0.5 * width);
            let amount = self.roll.amount;
            let (body, extra) = self.body.sample(dry, pulse, depth, dirt, &self.roll);
            // Fade both enhancements out in ROOM. Compensate the reflections
            // for the stronger mono taps, with less lift at high Depth.
            let lift = amount / (1.0 + depth * 2.0);
            let side = side * (1.0 + lift * 1.20);
            let mid = mid * (1.0 - 0.42 * amount) + pulse + lift * extra;
            let duck = self.envelope + amount * (self.roll.duck - self.envelope);
            let wet = depth * (1.0 - pump * duck) * 0.75;
            if depth > 0.0 {
                // Spend headroom on the mono return first. A shared stereo
                // budget keeps the L+R sum independent of Width, even on peaks.
                let headroom_l = (1.0 - left[j].abs()).max(0.0);
                let headroom_r = (1.0 - right[j].abs()).max(0.0);
                let mid = mid * wet + body * amount;
                let reserve = (headroom_l.min(headroom_r) - mid.abs()).max(0.0);
                let side = (side * wet).clamp(-reserve, reserve);
                left[j] += mid.clamp(-headroom_l, headroom_l) + side;
                right[j] += mid.clamp(-headroom_r, headroom_r) - side;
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
            cadence: 255,
            values: [f32::NAN; 6],
        };
        r.sanitize();
        assert_eq!(r.source, 10);
        assert_eq!(r.cadence, 0);
        assert_eq!(r.values, [0.; 6]);
        for i in 0..4 {
            r.values[1] = i as f32 / 3.0;
            assert_eq!(r.length_ms(150.0), 100.0 * (1 << i) as f32);
        }
    }

    #[test]
    fn old_projects_stay_diffuse_and_new_grooves_leave_routing_alone() {
        let old = serde_json::json!({
            "enabled": true, "source": 10, "values": PRESETS[1].1, "sync": false
        });
        let mut r: Rumble = serde_json::from_value(old).unwrap();
        assert_eq!((r.cadence, r.sync, r.values), (0, false, PRESETS[1].1));
        assert_eq!(Rumble::default().cadence, 1);
        assert_eq!(Rumble::default().values[0], 0.23);
        assert_eq!(GROOVES[0].1[0], 0.23);
        assert_eq!(GROOVES[1].1[0], 0.23);
        for (cadence, depth) in [(1, 0.78), (2, 0.74)] {
            let mut custom = Rumble::default();
            custom.apply_groove(cadence);
            custom.values[0] = depth;
            let stored = serde_json::to_string(&custom).unwrap();
            let mut restored: Rumble = serde_json::from_str(&stored).unwrap();
            restored.sanitize();
            assert_eq!(restored, custom);
        }
        for (i, (_, values)) in GROOVES.into_iter().enumerate() {
            r.apply_groove(i as u8 + 1);
            assert_eq!(r.values, values);
            assert!(r.enabled && r.sync && r.source == 10);
            let restored: Rumble =
                serde_json::from_value(serde_json::to_value(r).unwrap()).unwrap();
            assert_eq!(restored, r);
        }
    }

    #[test]
    fn cadence_follows_each_actual_kick_even_between_beats() {
        // A single off-grid impulse should get exactly the expected feed-forward
        // attacks. No ghost at time zero when the tempo is first assigned.
        for bpm in [20., 135., 150., 160., 500.] {
            let beat = 44_100.0_f32 * 60.0 / bpm;
            for (cadence, slots) in [
                (0, &[][..]),
                (1, &[3, 6, 9][..]),
                (2, &[4, 8][..]),
                (3, &[6][..]),
                (4, &[3, 8][..]),
            ] {
                let mut roll = Roll::default();
                let release = roll.prepare(bpm);
                let mut previous = 0.0;
                let mut attacks = Vec::new();
                for i in 0..beat.ceil() as usize + 139 {
                    let dry = if i == 139 { 0.5 } else { 0.0 };
                    let out = roll.sample(dry, cadence, release, 0.3, 0.5);
                    if (out - previous).abs() > 0.005 {
                        attacks.push(i);
                    }
                    previous = out;
                }
                let expected: Vec<_> = slots
                    .iter()
                    .map(|&n| 139 + (beat * n as f32 / 12.0).round() as usize)
                    .collect();
                assert_eq!(attacks, expected, "tempo {bpm} cadence {cadence}");
            }
        }
    }

    #[test]
    fn short_unaccented_kick_gains_body_without_boosting_the_click() {
        // A short pitch sweep followed by a dying 53 Hz fundamental. Drive
        // only the isolated audio send, without an AC flag or MIDI trigger.
        const BEAT: usize = 19_314; // 137 BPM
        for cadence in [1, 2] {
            let mut r = Rumble {
                enabled: true,
                ..Default::default()
            };
            r.apply_groove(cadence);
            let mut dsp = Return {
                bpm: 137.,
                ..Default::default()
            };
            let mut dry_power = [0.0; 3];
            let mut out_power = [0.0; 3];
            for offset in (0..3 * BEAT).step_by(64) {
                let dry = std::array::from_fn(|j| {
                    let t = ((offset + j) % BEAT) as f32 / 44_100.;
                    let phi = std::f32::consts::TAU * (53. * t + 2.5 * (1. - (-92. * t).exp()));
                    0.16 * phi.sin() * (-13. * t).exp()
                });
                dsp.bd[1] = dry;
                let (mut l, mut right) = (dry, dry);
                dsp.mix(&r, &[[0.; 64]; 8], 1., &mut l, &mut right);
                for j in 0..64 {
                    if offset + j < BEAT {
                        continue;
                    }
                    let section = match (offset + j) % BEAT {
                        0..=220 => 0,      // beater, first 5 ms
                        926..=3748 => 1,   // chest, 21–85 ms
                        7277..=15435 => 2, // groove, 165–350 ms
                        _ => continue,
                    };
                    dry_power[section] += dry[j] * dry[j];
                    let mono = (l[j] + right[j]) * 0.5;
                    out_power[section] += mono * mono;
                }
            }
            assert!((0.9..1.1).contains(&(out_power[0] / dry_power[0])));
            assert!(out_power[1] > 2.0 * dry_power[1]);
            assert!(out_power[2] > 4.0 * dry_power[2]);
            assert!(out_power[2] < out_power[1]);
        }
    }

    #[test]
    fn gallop_builds_weight_between_kicks_and_protects_the_downbeat() {
        const BEAT: usize = 17_640; // 150 BPM
        fn wet(r: Rumble) -> Vec<f32> {
            let mut dsp = Return {
                bpm: 150.0,
                ..Default::default()
            };
            let mut out = Vec::new();
            for offset in (0..4 * BEAT).step_by(64) {
                dsp.bd[1] = std::array::from_fn(|j| {
                    let t = ((offset + j) % BEAT) as f32 / 44_100.0;
                    let phase =
                        std::f32::consts::TAU * (51.0 * t + 2.7 * (1.0 - (-74.0 * t).exp()));
                    0.43 * (1.8 * phase.sin()).tanh() * (-9.0 * t).exp()
                });
                let mut l = [0.0; 64];
                let mut right = l;
                dsp.mix(&r, &[[0.; 64]; 8], 1.0, &mut l, &mut right);
                out.extend(l);
            }
            out[3 * BEAT..4 * BEAT].to_vec()
        }
        let rms = |xs: &[f32]| (xs.iter().map(|x| x * x).sum::<f32>() / xs.len() as f32).sqrt();
        let gallop = wet(Rumble {
            enabled: true,
            ..Default::default()
        });
        // Compare groove articulation at equal depth. Gallop and Bunker
        // deliberately open at different levels.
        let mut bunker = Rumble {
            enabled: true,
            sync: false,
            cadence: 0,
            values: PRESETS[1].1,
            ..Default::default()
        };
        bunker.values[0] = Rumble::default().values[0];
        let bunker = wet(bunker);
        assert!(rms(&gallop[BEAT / 4..]) > 1.5 * rms(&bunker[BEAT / 4..]));
        let attack = rms(&gallop[..BEAT / 12]);
        for i in [1, 2, 3] {
            let start = BEAT * i / 4;
            assert!(rms(&gallop[start..start + BEAT / 12]) > 5.0 * attack);
        }
    }

    #[test]
    fn width_broadens_both_grooves_at_factory_depth_without_changing_the_mono_sum() {
        let beat = (44_100.0_f32 * 60.0 / 137.0).round() as usize;
        for cadence in [1, 2] {
            let mut r = Rumble {
                enabled: true,
                ..Default::default()
            };
            r.apply_groove(cadence);
            let mut returns = [Return::default(), Return::default(), Return::default()];
            let mut mid_energy = 0.0;
            let mut side_energy = [0.0; 3];
            for offset in (0..2 * beat).step_by(64) {
                let kick: Block = std::array::from_fn(|i| {
                    let t = ((offset + i) % beat) as f32 / 44_100.0;
                    let phase =
                        std::f32::consts::TAU * (54.0 * t + 2.7 * (1.0 - (-74.0 * t).exp()));
                    0.43 * (1.8 * phase.sin()).tanh() * (-9.0 * t).exp()
                });
                let mut mono = [0.0; 64];
                for (i, dsp) in returns.iter_mut().enumerate() {
                    dsp.bpm = 137.;
                    dsp.bd[1] = kick;
                    r.values[5] = [0.0, 0.5, 1.0][i];
                    let (mut l, mut right) = ([0.0; 64], [0.0; 64]);
                    // Include asymmetrical peaks to exercise stereo headroom.
                    l[0] = 0.995;
                    right[0] = -0.75;
                    dsp.mix(&r, &[[0.; 64]; 8], 1.0, &mut l, &mut right);
                    for j in 0..64 {
                        let mid = 0.5 * (l[j] + right[j]);
                        if i == 0 {
                            mono[j] = mid;
                            if j != 0 {
                                mid_energy += mid * mid;
                            }
                        }
                        assert!((mono[j] - mid).abs() < 2e-7);
                        assert!(l[j].abs() <= 1.0 && right[j].abs() <= 1.0);
                        if j != 0 {
                            let side = 0.5 * (l[j] - right[j]);
                            side_energy[i] += side * side;
                        }
                    }
                }
            }
            assert_eq!(side_energy[0], 0.0);
            assert!(side_energy[1] > 0.005 * mid_energy);
            assert!(side_energy[2] > 2.0 * side_energy[1]);
            assert!(side_energy[2] < 0.5 * mid_energy);
        }
    }

    #[test]
    fn width_rejects_sub_bass_in_the_reflections() {
        // Measure the fundamental separately from the harmonics that give
        // width its audible texture. Both frequencies make whole cycles.
        let response = |hz: f32| {
            let mut spread = Reflections::default();
            let (mut re, mut im) = (0.0, 0.0);
            for i in 0..8820 {
                let phase = std::f32::consts::TAU * hz * i as f32 / 44_100.0;
                let out = spread.sample([0.0; 4], phase.sin() * 0.2, 0.26);
                if i >= 4410 {
                    re += phase.cos() * out;
                    im += phase.sin() * out;
                }
            }
            re.hypot(im) / 2205.0
        };
        let audible = response(360.0);
        assert!(audible > 0.3);
        assert!(response(60.0) < audible * 0.02);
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
                r.cadence = (i / 17 % 5) as u8;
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
