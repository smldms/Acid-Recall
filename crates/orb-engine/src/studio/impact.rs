//! Per-hit voicing of the native BD, ahead of the track's delay and kick send.
//! Both shapes derive their attack, pitch and release from the original voice.
//! A silent sample, a level of zero, or a gap between hits cannot create a hit.
use crate::frame::Block;

#[derive(Clone, Debug, Default)]
pub(super) struct Impact {
    amount: f32,
    body: f32,
    edge: f32,
    low: f32,
    rectified: f32,
}

impl Impact {
    pub fn hit(&mut self, machine: usize, amount: u8) {
        self.amount = f32::from(amount.min(127)) / 127.0;
        // The 808's fundamental starts about 9 dB lower than the 909's peak.
        // Leave the native decay in charge once these short envelopes fade.
        self.body = self.amount * if machine == 0 { 3.65 } else { 2.12 };
        self.edge = self.amount * if machine == 0 { 1.15 } else { 0.53 };
        if amount == 0 {
            self.low = 0.0;
            self.rectified = 0.0;
        }
    }

    pub fn process(&mut self, block: &mut Block) {
        if self.amount == 0.0 {
            return;
        }
        let knee = self.amount * 0.177;
        for x in block {
            // Same phase as the dry hit. A short shelf lifts the strike while
            // the rectified path puts a little of the sub into the low mids.
            self.low += 0.083 * (*x - self.low);
            self.rectified += 0.006 * (x.abs() - self.rectified);
            let edge = (*x - self.low) * self.edge;
            let knock = (x.abs() - self.rectified) * 0.20;
            let voiced = *x + (*x + knock) * self.body + edge;
            // Smoothly round loud transients before they hit the effects,
            // especially on AC steps. No lookahead and no master gain change.
            *x = voiced / (1.0 + knee * voiced * voiced).sqrt();
            // The TR engine always runs at 44.1 kHz. Decays are 113 and 9 ms.
            self.body *= 0.9998;
            self.edge *= 0.9975;
        }
        for state in [
            &mut self.low,
            &mut self.rectified,
            &mut self.edge,
            &mut self.body,
        ] {
            if state.abs() < 1e-12 {
                *state = 0.0;
            }
        }
    }
}
