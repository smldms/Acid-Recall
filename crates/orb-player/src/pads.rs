//! Transient performance bus, after the song and preview mix. No state is saved in a project.
//! Audio owns its delay lines. The UI publishes one coherent control word per redraw.
use super::RATE;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

type Stereo = [f32; 2];
// Split the original 12 s ring. Even at 20 BPM each head has sufficient history
// for a whole beat + phase offset and the independent 5/16 throw respectively.
const GHOST: usize = 196_608;
const RING: usize = (1 << 19) - GHOST;
const ZERO: Stereo = [0.0; 2];
const TIME: u16 = 0x7f;
const KILL: u16 = 1 << 15;
const STRIKES: u64 = 0x7fff << 32;
const CLEAR: u64 = 1 << 47;
const LATCH: u64 = 1 << 48;
const DIRECT: u64 = 1 << 49;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum PadGrid {
    Off,
    #[default]
    Sixteenth,
    Eighth,
    Beat,
    Bar,
}

impl PadGrid {
    fn ticks(packet: u64) -> f64 {
        match packet >> 50 {
            1 => 48.,
            2 => 96.,
            3 => 192.,
            4 => 768.,
            _ => 0.,
        }
    }
}

/// One coherent snapshot of the audio thread's pad state.
#[derive(Clone, Copy, Default)]
pub struct PadStatus {
    pub active: u16,
    pub pending: u16,
    /// Changes on Stop, Locate, project replacement and external clock resync.
    pub reset: u32,
}

#[derive(Default)]
struct Shared {
    packet: AtomicU64,
    lamps: AtomicU64,
}

#[derive(Clone, Default)]
pub(super) struct Control(Arc<Shared>);

impl Control {
    fn levels(mask: u16, crush: f32, prev: u64) -> u64 {
        let serial = ((prev >> 24) as u8).wrapping_add(1);
        let mix = (crush.clamp(0.0, 1.0) * 255.0).round() as u64;
        (u64::from(serial) << 24) | (mix << 16) | u64::from(mask)
    }

    /// The unquantized host API also provides a hard cancellation barrier for
    /// the UI. A following redraw cannot resurrect any unconsumed strikes.
    pub fn send(&self, mask: u16, crush: f32) {
        let old = self.0.packet.load(Ordering::Relaxed);
        self.0.packet.store(
            Self::levels(mask, crush, old) | CLEAR | DIRECT,
            Ordering::Release,
        );
    }

    pub fn queue(&self, held: u16, strikes: u16, crush: f32, grid: PadGrid, latch: bool) {
        // The UI can redraw twice between callbacks. Keep the attack even when
        // Note On + Note Off arrive in one poll. The callback never retries.
        let _ = self
            .0
            .packet
            .try_update(Ordering::Release, Ordering::Relaxed, |old| {
                let mut attacks = old & (STRIKES | CLEAR);
                if strikes & TIME != 0 {
                    attacks &= !(u64::from(TIME) << 32);
                }
                attacks |= u64::from(strikes & !KILL) << 32;
                Some(
                    Self::levels(held, crush, old)
                        | attacks
                        | ((grid as u64) << 50)
                        | if latch { LATCH } else { 0 },
                )
            });
    }

    fn take(&self) -> u64 {
        self.0
            .packet
            .fetch_and(!(STRIKES | CLEAR), Ordering::Acquire)
    }

    pub fn status(&self) -> PadStatus {
        let value = self.0.lamps.load(Ordering::Relaxed);
        PadStatus {
            active: value as u16,
            pending: (value >> 16) as u16,
            reset: (value >> 32) as u32,
        }
    }

    #[cfg(test)]
    fn lights(&self) -> (u16, u16) {
        let status = self.status();
        (status.active, status.pending)
    }
}

/// All pending attacks share the next boundary of a single grid. A short HOLD
/// occupies at most one division, so its release never outlives the next attack.
#[derive(Default)]
struct Gates {
    active: u16,
    pending: u16,
    pulse: u16,
    due: f64,
    end: f64,
    grid: f64,
}

impl Gates {
    fn update(&mut self, packet: u64, now: f64, running: bool) {
        let held = packet as u16 & !KILL;
        let grid = if running { PadGrid::ticks(packet) } else { 0. };
        if packet & CLEAR != 0 || grid != self.grid {
            // The UI explicitly clears gestures on a grid edit. An implicit
            // OFF -> grid transition at Play preserves preselected effects.
            let keep = if packet & CLEAR == 0 {
                self.active & held
            } else {
                0
            };
            *self = Self {
                active: keep,
                grid,
                ..Self::default()
            };
        }
        if packet & DIRECT != 0 {
            self.active = held;
            return;
        }
        let mut attacks = (packet >> 32) as u16 & !KILL;
        if packet & LATCH != 0 {
            attacks &= held;
            self.pending &= held;
        }
        // While a latched tape change is queued, keep the old loop right up
        // to the splice. Cancelling the queued gesture releases both.
        let replacing = packet & LATCH != 0 && (attacks | self.pending) & TIME != 0;
        self.active &= held | self.pulse | if replacing { TIME } else { 0 };
        if attacks & TIME != 0 {
            self.pending &= !TIME;
        }
        if self.pending == 0 && attacks != 0 {
            self.due = if grid > 0. {
                ((now - 1e-8) / grid).ceil() * grid
            } else {
                now
            };
        }
        self.pending |= attacks;
    }

    fn advance(&mut self, now: f64, held: u16) {
        if self.pulse != 0 && now + 1e-8 >= self.end {
            self.active &= !self.pulse;
            self.pulse = 0;
        }
        if self.pending != 0 && now + 1e-8 >= self.due {
            if self.pending & TIME != 0 {
                self.active &= !TIME;
            }
            self.pulse = self.pending & !held;
            self.end = self.due + self.grid.min(192.);
            if self.grid == 0. {
                self.pending &= held;
                self.pulse = 0;
            }
            self.active |= self.pending;
            self.pending = 0;
        }
    }

    fn boundary(&self) -> f64 {
        let mut tick = f64::INFINITY;
        if self.pending != 0 {
            tick = self.due;
        }
        if self.pulse != 0 {
            tick = tick.min(self.end);
        }
        tick
    }
}

struct Line {
    buf: Box<[Stereo]>,
    write: usize,
    valid: usize,
}

impl Line {
    fn new(n: usize) -> Self {
        Self {
            buf: vec![ZERO; n].into_boxed_slice(),
            write: 0,
            valid: 0,
        }
    }
    fn push(&mut self, x: Stereo) {
        self.buf[self.write] = x;
        self.write = (self.write + 1) % self.buf.len();
        self.valid = (self.valid + 1).min(self.buf.len());
    }
    fn at(&self, age: usize) -> Stereo {
        if age == 0 || age > self.valid {
            return ZERO;
        }
        self.buf[(self.write + self.buf.len() - age) % self.buf.len()]
    }
    fn fractional(&self, age: f32) -> Stereo {
        let k = age.floor() as usize;
        blend(self.at(k), self.at(k + 1), age - k as f32)
    }
}

fn blend(a: Stereo, b: Stereo, wet: f32) -> Stereo {
    [a[0] + (b[0] - a[0]) * wet, a[1] + (b[1] - a[1]) * wet]
}

fn slew(x: &mut f32, goal: f32, step: f32) -> f32 {
    *x += (goal - *x).clamp(-step, step);
    *x
}

fn soft(x: f32) -> f32 {
    x / (1.0 + x.abs())
}

fn limit(x: f32) -> f32 {
    let edge = (x.abs() - 0.90).max(0.0);
    if edge > 0.0 {
        x.signum() * (0.90 + 0.099 * soft(edge / 0.099))
    } else {
        x
    }
}

// Keep the vintage int16 path byte-exact. Studio adds no quantization
// or hard clipping between the engine, performance effects and limiter.
pub(super) trait PadSample: Copy {
    fn read(self) -> f32;
    fn write(x: f32) -> Self;
}

impl PadSample for i16 {
    fn read(self) -> f32 {
        f32::from(self) / 32768.0
    }

    fn write(x: f32) -> Self {
        (x * 32768.0).round() as i16
    }
}

impl PadSample for f32 {
    fn read(self) -> f32 {
        if self.is_finite() { self } else { 0.0 }
    }

    fn write(x: f32) -> Self {
        x
    }
}

pub(super) struct Pads {
    control: Control,
    last_packet: u64,
    gates: Gates,
    reset: u32,
    age: usize,
    inhibit: bool,
    tape: Line,
    running: bool,
    audible: bool,
    mode: u16,
    brake_spent: bool,
    slice: usize,
    offset: usize,
    elapsed: usize,
    time_gain: f32,
    last_tape: Stereo,
    splice: Stereo,
    splice_left: usize,
    hp: Stereo,
    lp: Stereo,
    bass: Stereo,
    gate: f32,
    metal: [Stereo; 193],
    cursor: usize,
    resonance: Stereo,
    send_low: Stereo,
    send_high: Stereo,
    feedback: Stereo,
    ghost: Line,
    ghost_frames: f32,
    crush_mix: f32,
    crusher: Stereo,
    crush_clock: u8,
    echo: Line,
    echo_frames: f32,
    room: [Line; 4],
    tail: usize,
    wet: [f32; 7],
    attenuation: f32,
}

impl Pads {
    pub fn new(control: Control) -> Self {
        Self {
            control,
            last_packet: 0,
            gates: Gates::default(),
            reset: 0,
            age: 0,
            inhibit: false,
            tape: Line::new(RING),
            running: false,
            audible: false,
            mode: 0,
            brake_spent: false,
            slice: 1,
            offset: 0,
            elapsed: 0,
            time_gain: 0.0,
            last_tape: ZERO,
            splice: ZERO,
            splice_left: 0,
            hp: ZERO,
            lp: ZERO,
            bass: ZERO,
            gate: 1.,
            metal: [ZERO; 193],
            cursor: 0,
            resonance: ZERO,
            send_low: ZERO,
            send_high: ZERO,
            feedback: ZERO,
            ghost: Line::new(GHOST),
            ghost_frames: 0.,
            crush_mix: 0.,
            crusher: ZERO,
            crush_clock: 0,
            echo: Line::new(1 << 17),
            echo_frames: 0.0,
            room: [1051, 1559, 1961, 2593].map(Line::new),
            tail: 0,
            wet: [0.0; 7],
            attenuation: 0.0,
        }
    }

    fn start(&mut self, mode: u16, beat: f32, tick: i32) {
        let key = mode.trailing_zeros();
        // Keep the first sample continuous even when switching directly
        // from the middle of a reverse slice to a different head.
        if self.mode != 0 {
            self.splice = self.last_tape;
            self.splice_left = 48;
        }
        self.mode = mode;
        self.audible = false;
        self.slice = match key {
            0..=3 => (beat / (1u32 << key) as f32).round() as usize,
            4 | 5 => beat.round() as usize,
            _ => (beat / 8.0).round() as usize,
        }
        .clamp(128, RING / 2);
        // Roll the preceding complete division, in phase with the sequencer. An early
        // press near the first downbeat must not substitute unwritten samples.
        self.offset = if key < 4 {
            (tick.rem_euclid(192 >> key) as f32 * beat / 192.0).round() as usize
        } else {
            0
        };
        self.offset = self.offset.min(self.tape.valid.saturating_sub(self.slice));
        self.slice = self.slice.min(self.tape.valid - self.offset).max(1);
        self.elapsed = self.offset;
        self.time_gain = 0.0;
    }

    fn tape_sample(&mut self, x: Stereo, target: u16) -> Stereo {
        if self.mode == 0 {
            self.tape.push(x);
            return x;
        }
        let len = self.slice;
        let pos = self.elapsed % len;
        let sample = match self.mode {
            16 => self.tape.at(pos + 1),
            32 => {
                // Starting at full speed, coast for two beats to zero. Scrubbing
                // only the previous beat avoids touching future samples.
                let end = (len * 2) as f32;
                let t = (self.elapsed as f32 / end).min(1.0);
                let speed = 1.0 - t;
                self.tape
                    .fractional(1.0 + (len - 1) as f32 * speed * speed)
                    .map(|v| v * speed)
            }
            64 => {
                // Overlap two offset grains using complementary triangular windows.
                let b = (pos + len / 2) % len;
                blend(
                    self.tape.at(len - b),
                    self.tape.at(len - pos),
                    1.0 - (2.0 * pos as f32 / len as f32 - 1.0).abs(),
                )
            }
            _ => self.tape.at(self.offset + len - pos),
        };
        // Even a stuck or latched BRAKE cannot become a second persistent mute.
        if self.mode == 32 && self.elapsed >= self.slice * 2 {
            self.brake_spent = true;
        }
        // A silent capture must never become a latched master mute. Keep the
        // live signal until the first usable sample and retry empty slices.
        self.audible |= sample[0].abs().max(sample[1].abs()) > 0.00025;
        let mut wet = slew(
            &mut self.time_gain,
            f32::from(u8::from(target != 0 && !self.brake_spent && self.audible)),
            1.0 / 128.0,
        );
        if self.mode != 32 && self.mode != 64 {
            wet *= (pos.min(len - pos) as f32 / 32.0).min(1.0);
        }
        self.elapsed = self.elapsed.wrapping_add(1);
        let empty = !self.audible && self.elapsed >= self.offset + len;
        if self.time_gain == 0.0 && (target == 0 || empty || self.brake_spent) {
            self.mode = 0;
            if empty {
                self.tape.valid = 0;
            }
            self.tape.push(x);
        }
        self.last_tape = blend(x, sample, wet);
        if self.splice_left != 0 {
            self.last_tape = blend(self.last_tape, self.splice, self.splice_left as f32 / 48.);
            self.splice_left -= 1;
        }
        self.last_tape
    }

    fn ambience(&mut self, x: Stereo, beat: f32, phase: f32) -> Stereo {
        let [echo_send, room_send, ghost_send] = [self.wet[2], self.wet[3], self.wet[4]];
        if echo_send > 0.0 || room_send > 0.0 || ghost_send > 0.0 {
            self.tail = RATE as usize * 12;
        } else if self.tail == 0 {
            return x;
        } else {
            self.tail -= 1;
        }
        // Keep the kick out of the feedback paths. Band-limit new sends and
        // darken every successive crossing of the stereo feedback loop.
        for (i, sample) in x.into_iter().enumerate() {
            self.send_low[i] += 0.031 * (sample - self.send_low[i]);
            self.send_high[i] += 0.39 * (sample - self.send_low[i] - self.send_high[i]);
        }
        let send = self.send_high;
        if self.echo_frames == 0.0 {
            self.echo_frames = beat * 0.75;
            self.ghost_frames = beat * 1.25;
        }
        let echo = self
            .echo
            .fractional(slew(&mut self.echo_frames, beat * 0.75, 0.15));
        let ghost = self
            .ghost
            .fractional(slew(&mut self.ghost_frames, beat * 1.25, 0.15));
        let mut next = ZERO;
        for i in 0..2 {
            self.feedback[i] += 0.30 * (echo[1 - i] - self.feedback[i]);
            next[i] = soft(send[i] * echo_send + 0.73 * self.feedback[i]);
        }
        self.echo.push(next);
        self.ghost.push([
            soft(send[1] * ghost_send + 0.49 * ghost[1]),
            soft(send[0] * ghost_send + 0.49 * ghost[0]),
        ]);
        let mut room = ZERO;
        for (i, line) in self.room.iter_mut().enumerate() {
            let a = line.at(line.buf.len());
            let b = line.at(line.buf.len() - 1);
            let f = 0.83 - i as f32 * 0.025;
            line.push([
                send[0] * room_send + f * (a[1] + b[1]) * 0.5,
                send[1] * room_send + f * (a[0] + b[0]) * 0.5,
            ]);
            room[0] += a[0];
            room[1] += a[1];
        }
        if self.tail == 0 {
            self.clear_returns();
        }
        // Dip the returns around each quarter note. Leave space for the attack
        // of the live kick even with all three throws running together.
        let distance = phase.rem_euclid(192.);
        let duck = 0.36 + 0.64 * (distance / 38.).min((192. - distance) / 12.).min(1.);
        let fade = (self.tail as f32 / 4410.0).min(1.0) * duck;
        std::array::from_fn(|i| x[i] + fade * (echo[i] * 0.56 + ghost[i] * 0.43 + room[i] * 0.13))
    }

    fn clear_returns(&mut self) {
        self.tail = 0;
        self.echo.valid = 0;
        self.ghost.valid = 0;
        self.echo_frames = 0.;
        self.feedback = ZERO;
        self.send_low = ZERO;
        self.send_high = ZERO;
        for line in &mut self.room {
            line.valid = 0;
        }
    }

    fn color(&mut self, mut x: Stereo, phase: f32, gate: bool) -> Stereo {
        if self.crush_clock == 0 {
            self.crusher = x.map(|v| (v * 32.0).round() / 32.0);
        }
        self.crush_clock = (self.crush_clock + 1) % 5;
        x = blend(x, self.crusher, self.crush_mix * 0.86);
        // Accents on steps 1, 4 and 7 of every eight sixteenths. The envelope
        // avoids hard mutes and the low band stays in the dry path.
        let age = if phase < 144. {
            phase
        } else if phase < 288. {
            phase - 144.
        } else {
            phase - 288.
        };
        let open = if gate {
            0.14 + 0.86 * (1. - age / 76.).clamp(0., 1.)
        } else {
            1.
        };
        slew(&mut self.gate, open, 1. / 140.);
        for (c, v) in x.iter_mut().enumerate() {
            self.bass[c] += 0.025 * (*v - self.bass[c]);
            let mut hi = *v - self.bass[c];
            // Two damped, inharmonic steel resonances, excited by the mid/high
            // band. Feedback stays below unity, even in a long latch.
            let echo =
                self.metal[self.cursor][c] * 0.57 + self.metal[(self.cursor + 76) % 193][c] * 0.43;
            self.resonance[c] += 0.56 * (echo - self.resonance[c]);
            self.metal[self.cursor][c] = soft(hi + 0.84 * self.resonance[c]);
            hi += self.wet[5] * (0.95 * self.resonance[c] - 0.18 * hi);
            hi += self.wet[6] * 0.68 * (0.65 * soft(7.5 * hi) - hi);
            *v = self.bass[c] + self.gate * hi;
            self.hp[c] += 0.047 * (*v - self.hp[c]);
            *v -= self.hp[c] * self.wet[0];
            self.lp[c] += 0.093 * (*v - self.lp[c]);
            *v += self.wet[1] * (self.lp[c] - *v);
        }
        self.cursor = (self.cursor + 1) % 193;
        x
    }

    pub fn reset_transport(&mut self) {
        self.gates = Gates::default();
        self.reset = self.reset.wrapping_add(1);
        self.splice_left = 0;
        self.control.take();
        self.mode = 0;
        self.time_gain = 0.;
        self.brake_spent = false;
        self.crush_clock = 0;
        self.tape.valid = 0;
        self.clear_returns();
        self.wet.fill(0.);
        self.gate = 1.;
        self.metal.fill(ZERO);
        self.resonance = ZERO;
        self.bass = ZERO;
        self.hp = ZERO;
        self.lp = ZERO;
    }

    pub fn process(&mut self, audio: &mut [i16], tempo: u32, start: f64, running: bool) {
        self.process_samples(audio, tempo, start, running);
    }

    pub(super) fn process_samples<T: PadSample>(
        &mut self,
        audio: &mut [T],
        tempo: u32,
        start: f64,
        running: bool,
    ) {
        if running && !self.running {
            // Discard stopped previews and idle zeroes before the first roll.
            self.tape.valid = 0;
            self.mode = 0;
            self.splice_left = 0;
            self.time_gain = 0.;
        }
        self.running = running;
        let packet = self.control.take();
        let heartbeat = packet & !(STRIKES | CLEAR);
        if heartbeat != self.last_packet {
            self.last_packet = heartbeat;
            self.age = 0;
        }
        self.age = self.age.saturating_add(audio.len() / 2);
        // Any stalled UI releases SILENCE. Even renewed heartbeats must first
        // publish an explicit release before a new hold is accepted.
        if packet as u16 & KILL == 0 {
            self.inhibit = false;
        } else if self.age > RATE as usize / 3 {
            self.inhibit = true;
        }
        let crush = ((packet >> 16) & 255) as f32 / 255.0;
        let mute = packet as u16 & KILL != 0 && !self.inhibit;
        let tempo = tempo.clamp(20_000, 400_000);
        let beat = 60_000.0 * RATE as f32 / tempo as f32;
        let step = f64::from(tempo) * orb_engine::seq::TEMPO_STEP / orb_engine::frame::BLOCK as f64;
        self.gates.update(packet, start, running);
        let mut at = 0;
        let frames = audio.len() / 2;
        while at < frames {
            let now = start + step * at as f64;
            self.gates.advance(now, packet as u16);
            // The first sample on or after the boundary. Keep rounding local
            // to this render slice so tempo changes cannot accumulate drift.
            let until = ((self.gates.boundary() - start - 1e-8) / step).ceil() as usize;
            let end = until.clamp(at + 1, frames);
            self.span(
                &mut audio[2 * at..2 * end],
                beat,
                now,
                step as f32,
                crush,
                mute,
            );
            at = end;
        }
        let active = self.gates.active | if mute { KILL } else { 0 };
        self.control.0.lamps.store(
            u64::from(active)
                | (u64::from(self.gates.pending) << 16)
                | (u64::from(self.reset) << 32),
            Ordering::Relaxed,
        );
    }

    fn span<T: PadSample>(
        &mut self,
        audio: &mut [T],
        beat: f32,
        start: f64,
        step: f32,
        crush: f32,
        mute: bool,
    ) {
        let mask = self.gates.active;
        let mut mode = mask & TIME;
        if mode != 32 {
            self.brake_spent = false;
        } else if self.brake_spent {
            mode = 0;
        }
        if mode != 0 && self.mode != mode {
            let minimum = if matches!(mode, 8 | 64) {
                beat / 8.
            } else {
                beat / 4.
            };
            if self.tape.valid >= minimum.round() as usize {
                self.start(mode, beat, start.rem_euclid(192.).round() as i32);
            } else {
                mode = 0;
            }
        }
        let bypass = mask == 0
            && crush == 0.0
            && self.crush_mix == 0.0
            && self.gate == 1.
            && self.mode == 0
            && self.tail == 0
            && self.wet == [0.0; 7];
        let goal =
            std::array::from_fn::<_, 7, _>(|i| if mask & (1 << (8 + i)) != 0 { 1.0 } else { 0.0 });
        let initial_phase = start.rem_euclid(384.) as f32;
        for (k, pair) in audio.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let dry = [pair[0].read(), pair[1].read()];
            let mut out = self.tape_sample(dry, mode);
            if !bypass {
                let phase = (initial_phase + k as f32 * step) % 384.;
                let strength = self.time_gain.max((self.tail as f32 / 4410.0).min(1.0));
                let mut mix = strength.max(slew(&mut self.crush_mix, crush, 1. / 192.));
                for (value, t) in self.wet.iter_mut().zip(goal) {
                    mix = mix.max(slew(value, t, 1.0 / 192.0));
                }
                out = self.color(out, phase, mask & 128 != 0);
                out = self.ambience(out, beat, phase);
                mix = mix.max(1. - self.gate);
                out = blend(out, out.map(limit), mix);
            } else if !mute && self.attenuation == 0.0 {
                continue;
            }
            let a = if mute {
                slew(&mut self.attenuation, 1.0, 1.0 / 441.0)
            } else {
                slew(&mut self.attenuation, 0.0, 1.0 / 1764.0)
            };
            for i in 0..2 {
                pair[i] = T::write(out[i] * (1.0 - a));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HP: u16 = 1 << 8;

    #[test]
    fn each_grid_hits_the_first_sample_after_the_boundary() {
        for (grid, next) in [
            (PadGrid::Sixteenth, 48.),
            (PadGrid::Eighth, 96.),
            (PadGrid::Beat, 192.),
            (PadGrid::Bar, 768.),
        ] {
            let c = Control::default();
            let mut fx = Pads::new(c.clone());
            // Cross this boundary between two samples inside the second callback.
            // Deliberately change tempo after arming.
            let step = |tempo: f64| tempo * orb_engine::seq::TEMPO_STEP / 64.;
            let next = next + 768. * 2048.;
            let second = next - 12.25 * step(159_700.);
            c.queue(HP, HP, 0., grid, false);
            let mut dry = [12_000; 128];
            fx.process(&mut dry, 133_000, second - 64. * step(133_000.), true);
            assert_eq!(dry, [12_000; 128]);
            assert_eq!(c.lights(), (0, HP));
            fx.process(&mut dry, 159_700, second, true);
            assert_eq!(dry[..26], [12_000; 26]);
            assert!(dry[26] < 12_000, "{grid:?}");
            assert_eq!(c.lights(), (HP, 0));
            c.queue(0, 0, 0., grid, false);
            fx.process(&mut dry, 159_700, next + 1., true);
            assert_eq!(c.lights(), (0, 0));
        }
    }

    #[test]
    fn fast_tap_survives_redraws_and_never_releases_the_next_gesture() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        let mut buf = [12000; 64];
        c.queue(HP, HP, 0., PadGrid::Sixteenth, false);
        c.queue(0, 0, 0., PadGrid::Sixteenth, false);
        fx.process(&mut buf, 150000, 20., true);
        assert_eq!(c.lights(), (0, HP));
        fx.process(&mut buf, 150000, 48., true);
        assert_eq!(c.lights(), (HP, 0));
        c.queue(HP, HP, 0., PadGrid::Sixteenth, false);
        fx.process(&mut buf, 150000, 70., true);
        assert_eq!(c.lights(), (HP, HP));
        fx.process(&mut buf, 150000, 96., true);
        fx.process(&mut buf, 150000, 152., true);
        assert_eq!(c.lights(), (HP, 0));
        c.queue(0, 0, 0., PadGrid::Sixteenth, false);
        fx.process(&mut buf, 150000, 153., true);
        assert_eq!(c.lights(), (0, 0));

        c.queue(0, HP, 0., PadGrid::Bar, false);
        fx.process(&mut buf, 150000, 300., true);
        fx.process(&mut buf, 150000, 768., true);
        assert_eq!(c.lights(), (HP, 0));
        fx.process(&mut buf, 150000, 960., true);
        assert_eq!(c.lights(), (0, 0));
    }

    #[test]
    fn latch_cancel_clear_and_transport_reset_flush_armed_attacks() {
        for action in 0..3 {
            let c = Control::default();
            let mut fx = Pads::new(c.clone());
            let mut buf = [10000; 64];
            c.queue(HP, HP, 0., PadGrid::Bar, action == 0);
            fx.process(&mut buf, 150000, 18., true);
            assert_eq!(c.lights(), (0, HP));
            match action {
                0 => c.queue(0, 0, 0., PadGrid::Bar, true),
                1 => {
                    c.queue(1, 1, 0., PadGrid::Bar, false);
                    c.send(0, 0.);
                    c.queue(0, 0, 0., PadGrid::Bar, false);
                }
                _ => fx.reset_transport(),
            }
            fx.process(&mut buf, 150000, 768., true);
            assert_eq!(c.lights(), (0, 0));
            assert_eq!(buf, [10000; 64]);
        }
    }

    #[test]
    fn stopped_latch_survives_play_until_an_explicit_seek_or_stop() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        let mut buf = [0; 128];
        c.queue(HP, HP, 0., PadGrid::Sixteenth, true);
        fx.process(&mut buf, 150000, 0., false);
        assert_eq!(c.lights(), (HP, 0));
        c.queue(HP, 0, 0., PadGrid::Sixteenth, true);
        fx.process(&mut buf, 150000, 0., true);
        assert_eq!(c.lights(), (HP, 0));
        let before = c.status().reset;
        fx.reset_transport();
        fx.process(&mut buf, 150000, 768., true);
        assert_ne!(before, c.status().reset);
        assert_eq!(c.lights(), (0, 0));
    }

    #[test]
    fn safety_macro_stopped_transport_and_grid_off_bypass_launch_wait() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        let mut buf = [10000; 1024];
        c.queue(HP | KILL, HP | KILL, 0.4, PadGrid::Bar, true);
        fx.process(&mut buf, 150000, 18., true);
        assert_eq!(c.lights(), (KILL, HP));
        assert_eq!(buf[1023], 0);
        assert!(fx.crush_mix > 0.39);
        c.queue(HP, 0, 0., PadGrid::Bar, true);
        fx.process(&mut buf, 150000, 24., true);
        assert_eq!(c.lights(), (0, HP));
        assert!(fx.attenuation < 1.);
        for (running, grid) in [(true, PadGrid::Off), (false, PadGrid::Bar)] {
            c.queue(HP, HP, 0., grid, false);
            fx.process(&mut buf, 150000, 32., running);
            assert_eq!(c.lights(), (HP, 0));
        }
    }

    #[test]
    fn gate_accents_three_three_two_and_preserves_a_steady_low_band() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        c.send(128, 0.);
        for step in 0..8 {
            let mut burst = [12000, 12000, -12000, -12000].repeat(128);
            fx.process(&mut burst, 150000, 48. * step as f64, true);
            let last = burst.last().unwrap().abs();
            if matches!(step, 0 | 3 | 6) {
                assert!(last > 10_000);
            } else {
                assert!(last < 6_000);
            }
        }
        let mut low = [10000; 2048];
        fx.process(&mut low, 150000, 100., true);
        assert_eq!(low[2047], 10_000);
    }

    #[test]
    fn independent_filtered_throws_land_at_three_and_five_sixteenths() {
        for (bit, delay) in [(10, 13230), (12, 22050)] {
            let c = Control::default();
            let mut fx = Pads::new(c.clone());
            c.send(1 << bit, 0.);
            let mut buf = vec![0; 2 * (delay + 2048)];
            buf[1024] = 16000;
            fx.process(&mut buf, 150000, 0., true);
            let at = 2 * (delay + 512);
            assert!(buf[1026..at].iter().all(|v| *v == 0));
            assert!(buf[at..at + 2].iter().any(|v| v.abs() > 200));
            assert!(buf[at + 1024..].iter().all(|v| *v == 0));
        }
    }

    #[test]
    fn bypass_is_exact_and_all_rolls_return_to_live_input() {
        let control = Control::default();
        let mut fx = Pads::new(control.clone());
        let mut buf = [i16::MIN, i16::MAX].repeat(22050);
        let source = buf.clone();
        fx.process(&mut buf, 150000, 0., true);
        assert_eq!(buf, source);
        for k in 0..7 {
            let mut silent = [0; 1024];
            control.send(1 << k, 0.0);
            fx.process(&mut silent, 150000, 0., true);
            assert!(silent.iter().any(|&v| v != 0));
            control.send(0, 0.0);
            let mut live = [234; 1024];
            fx.process(&mut live, 150000, 0., true);
            assert_eq!(live[1023], 234);
        }
    }
    #[test]
    fn latched_replacement_keeps_the_first_head_until_the_grid_or_cancel() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        let mut buf = [4096; 256];
        c.queue(1, 1, 0., PadGrid::Bar, true);
        fx.process(&mut buf, 150000, 768., true);
        c.queue(2, 2, 0., PadGrid::Bar, true);
        fx.process(&mut buf, 150000, 800., true);
        fx.process(&mut buf, 150000, 1420., true);
        assert_eq!(c.lights(), (1, 2));
        fx.process(&mut buf, 150000, 1536., true);
        assert_eq!(c.lights(), (2, 0));
        c.queue(1, 1, 0., PadGrid::Bar, true);
        fx.process(&mut buf, 150000, 1600., true);
        c.queue(0, 0, 0., PadGrid::Bar, true);
        fx.process(&mut buf, 150000, 1700., true);
        assert_eq!(c.lights(), (0, 0));
    }

    #[test]
    fn idle_or_empty_history_cannot_turn_a_latched_roll_into_silence() {
        for mask in [1, 16, 64] {
            let c = Control::default();
            let mut fx = Pads::new(c.clone());
            fx.process(&mut vec![0; 44100], 150000, 0., false);
            c.queue(mask, mask, 0., PadGrid::Sixteenth, true);
            for k in 0..3 {
                let mut live = [8400; 256];
                fx.process(&mut live, 150000, 1.4 * k as f64, true);
                assert_eq!(live, [8400; 256]);
                assert_eq!(fx.mode, 0);
            }
            fx.reset_transport();
            fx.process(&mut vec![0; 44100], 150000, 0., true);
            c.queue(mask, mask, 0., PadGrid::Sixteenth, true);
            let mut live = vec![8400; 44100];
            fx.process(&mut live, 150000, 240., true);
            assert!(live.iter().all(|v| *v == 8400));
        }
    }

    #[test]
    fn quarter_roll_on_the_first_sixteenth_uses_the_short_history() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        fx.process(&mut [8192; 8820], 150000, 0., true);
        c.queue(1, 1, 0., PadGrid::Sixteenth, false);
        let mut quiet = [0; 1024];
        fx.process(&mut quiet, 150000, 48., true);
        assert_eq!(quiet[1023], 8192);
    }

    #[test]
    fn latched_brake_is_not_an_unprotected_continuous_mute() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        let mut live = vec![8192; 44100];
        fx.process(&mut live, 150000, 0., true);
        c.send(32, 0.);
        for _ in 0..4 {
            live.fill(8192);
            fx.process(&mut live, 150000, 0., true);
        }
        assert!(live.iter().all(|v| *v == 8192));
    }

    #[test]
    fn kill_ramps_and_times_out_even_during_latched_effects() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        c.send(KILL | (1 << 12), 0.0);
        let mut a = [16384; 1024];
        fx.process(&mut a, 150000, 0., true);
        assert!(a[0] > 16000);
        assert_eq!(a[900], 0);
        for _ in 0..37 {
            a.fill(16384);
            fx.process(&mut a, 150000, 0., true);
        }
        assert_eq!(a[1023], 16384);
        c.send(KILL, 0.0);
        fx.process(&mut a, 150000, 0., true);
        assert_eq!(a[1023], 16384);
        c.send(0, 0.0);
        fx.process(&mut a, 150000, 0., true);
        c.send(KILL, 0.0);
        fx.process(&mut a, 150000, 0., true);
        assert_eq!(a[1023], 0);
    }
    #[test]
    fn fixed_order_sends_decay_and_release_without_rewriting_dry_audio() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        c.send(0x7f00, 0.0);
        let mut a = [11000; 2048];
        fx.process(&mut a, 160000, 0., true);
        c.send(0, 0.0);
        let mut tail = [0; 2048];
        let mut energy = 0u64;
        for _ in 0..550 {
            tail.fill(0);
            fx.process(&mut tail, 160000, 0., true);
            energy += tail
                .iter()
                .map(|x| u64::from(x.unsigned_abs()))
                .sum::<u64>();
        }
        assert!(energy > 0);
        assert_eq!(tail, [0; 2048]);
    }
}
