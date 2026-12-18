//! Two circuit-inspired voices, calibrated for a TB bus at the engine's
//! internal 44.1 kHz. Their gain and parallel blend are specific to Studio.

#[derive(Default)]
pub(super) struct Pedal {
    low: f64,
    high: f64,
    previous: f64,
    op_amp: f64,
    tone: f64,
    tail: f64,
    dc: f64,
    attack_power: f64,
    dry_power: f64,
    wet_power: f64,
}

/// Both diodes conduct symmetrically. PLUS has a low, round germanium
/// knee. RAT reaches a flat silicon plateau through a narrow C1 shoulder.
#[inline]
fn clip<const RAT: bool>(v: f64) -> f64 {
    if RAT {
        let v = v.clamp(-1.25, 1.25);
        let shoulder = (v.abs() - 0.75).max(0.0);
        v - (shoulder * shoulder).copysign(v)
    } else {
        v / (1.0 + v * v).sqrt()
    }
}

impl Pedal {
    #[inline]
    pub(super) fn sample<const RAT: bool>(
        &mut self,
        x: f64,
        a: f64,
        shape: f64,
        drums: bool,
    ) -> f64 {
        // The two RAT gain legs turn over at 60 and 1,539 Hz. In PLUS
        // the corner follows the distortion pot, up to 720 Hz. A partial
        // full-band feed keeps the fundamental under resonant sweeps.
        let drive = a * a;
        let (input, gain, tone) = if RAT {
            self.low += 0.00851 * (x - self.low);
            self.high += 0.1969 * (x - self.high);
            let emphasis = x + 0.6 * (x - self.low) + 2.8 * (x - self.high);
            let open = 1.0 - shape;
            // Clockwise closes the RAT filter from ~13 kHz to ~500 Hz.
            (
                emphasis,
                1.0 + 9.0 * drive,
                0.068 + 0.78 * open * open * open,
            )
        } else {
            self.low += (0.00335 + 0.0939 * drive) * (x - self.low);
            let emphasis = x + 1.45 * (x - self.low);
            // PLUS extends the fixed output roll-off with a brightness trim.
            (emphasis, 1.0 + 6.0 * drive, 0.23 + 0.66 * shape)
        };

        // Four substeps with linear reconstruction, op-amp bandwidth and
        // slew limiting before the nonlinear stage. Decimate with a
        // triangular FIR [1 2 3 4 3 2 1]/16 centred one input sample back.
        // The TR inserts are upstream of strip trim. Let the much quieter
        // percussion tails reach the diodes without boosting the clean bus.
        let pre = if drums { 1.0 + 1.5 * drive } else { 1.0 };
        let delta = (input * gain * pre - self.previous) * 0.25;
        let mut sum = self.tail;
        self.tail = 0.0;
        for i in 1..=4 {
            self.previous += delta;
            let rate = if RAT { 0.28 } else { 0.45 };
            self.op_amp += ((self.previous - self.op_amp) * rate).clamp(-0.75, 0.75);
            let v = clip::<RAT>(self.op_amp);
            sum += v * (4 - i) as f64;
            self.tail += v * i as f64;
        }
        self.tone += tone * (sum * 0.0625 - self.tone);
        // Smooth a power ratio over 20 ms, so the pre-emphasis cannot
        // turn a quiet pad or resonant whistle into a large gain jump.
        // This only attenuates the wet path; the parallel attack stays put.
        let wet = self.tone * (1.15 + 1.85 * drive) / gain;
        self.dry_power += 0.00113 * (x * x - self.dry_power);
        self.wet_power += 0.00113 * (wet * wet - self.wet_power);
        let ceiling = 3.24 * self.dry_power + 1.0e-12;
        let wet = wet * (ceiling / (ceiling + self.wet_power)).sqrt();
        self.dc += 0.0025 * (wet - self.dc);
        let wet = wet - self.dc;
        // Preserve the leading edge of each drum hit. As the input energy
        // catches up, expose more of the saturated body at high settings.
        let mix = if drums {
            self.attack_power += 0.09 * (x * x - self.attack_power);
            let body = (4.5 * self.dry_power / (self.attack_power + 1.0e-12)).min(1.0);
            a * (0.32 + 0.42 * a * body)
        } else {
            a * 0.63
        };
        x + mix * (wet - x)
    }

    pub(super) fn flush(&mut self) {
        for v in [
            &mut self.low,
            &mut self.high,
            &mut self.previous,
            &mut self.op_amp,
            &mut self.tone,
            &mut self.dc,
            &mut self.attack_power,
            &mut self.dry_power,
            &mut self.wet_power,
            &mut self.tail,
        ] {
            if v.abs() < 1e-24 {
                *v = 0.0;
            }
        }
    }
}
