//! Transient performance bus, after the song and preview mix. No state is saved in a project.
//! Audio owns its delay lines. The UI publishes one coherent control word per redraw.
use super::RATE;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

type Stereo = [f32; 2];
const RING: usize = 1 << 19;
const ZERO: Stereo = [0.0; 2];
const TIME: u16 = 0xff;
const KILL: u16 = 1 << 15;

#[derive(Clone, Default)]
pub(super) struct Control(Arc<AtomicU32>);

impl Control {
    pub fn send(&self, mask: u16, crush: f32) {
        let serial = (self.0.load(Ordering::Relaxed) >> 24).wrapping_add(1);
        let mix = (crush.clamp(0.0, 1.0) * 255.0).round() as u32;
        self.0.store(
            (serial << 24) | (mix << 16) | u32::from(mask),
            Ordering::Release,
        );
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

pub(super) struct Pads {
    control: Control,
    last_packet: u32,
    age: usize,
    inhibit: bool,
    tape: Line,
    mode: u16,
    brake_spent: bool,
    slice: usize,
    offset: usize,
    elapsed: usize,
    time_gain: f32,
    held: Stereo,
    hp: Stereo,
    lp: Stereo,
    phase: f32,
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
            age: 0,
            inhibit: false,
            tape: Line::new(RING),
            mode: 0,
            brake_spent: false,
            slice: 1,
            offset: 0,
            elapsed: 0,
            time_gain: 0.0,
            held: ZERO,
            hp: ZERO,
            lp: ZERO,
            phase: 0.0,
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
        self.mode = mode;
        self.slice = match key {
            0..=3 => (beat / (1u32 << key) as f32).round() as usize,
            4 => beat.round() as usize,
            5 => beat.round() as usize,
            6 => 3907,
            _ => (beat / 16.0).round() as usize,
        }
        .clamp(128, RING / 2);
        // Roll the preceding complete division, in phase with the sequencer. An early
        // press near the first downbeat must not substitute unwritten samples.
        self.offset = if key < 4 {
            (tick.rem_euclid(192 >> key) as f32 * beat / 192.0).round() as usize
        } else {
            0
        };
        self.slice = self
            .slice
            .min(self.tape.valid.saturating_sub(self.offset))
            .max(1);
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
        self.held = match self.mode {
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
        let mut wet = slew(
            &mut self.time_gain,
            f32::from(u8::from(target != 0 && !self.brake_spent)),
            1.0 / 128.0,
        );
        if self.mode != 32 && self.mode != 64 {
            wet *= (pos.min(len - pos) as f32 / 32.0).min(1.0);
        }
        self.elapsed = self.elapsed.wrapping_add(1);
        if self.time_gain == 0.0 {
            self.mode = 0;
            self.tape.push(x);
        }
        blend(x, self.held, wet)
    }

    fn ambience(&mut self, x: Stereo, frames: f32) -> Stereo {
        let echo_send = self.wet[2];
        let room_send = self.wet[3];
        if echo_send > 0.0 || room_send > 0.0 {
            self.tail = RATE as usize * 12;
        } else if self.tail == 0 {
            return x;
        } else {
            self.tail -= 1;
        }
        if self.echo_frames == 0.0 {
            self.echo_frames = frames;
        }
        let delay = slew(&mut self.echo_frames, frames, 0.15);
        let echo = self.echo.fractional(delay);
        self.echo.push([
            x[0] * echo_send + 0.55 * echo[1],
            x[1] * echo_send + 0.55 * echo[0],
        ]);
        let mut room = ZERO;
        for (i, line) in self.room.iter_mut().enumerate() {
            let a = line.at(line.buf.len());
            let b = line.at(line.buf.len() - 1);
            let f = 0.72 - i as f32 * 0.035;
            line.push([
                x[0] * room_send + f * (a[1] + b[1]) * 0.5,
                x[1] * room_send + f * (a[0] + b[0]) * 0.5,
            ]);
            room[0] += a[0];
            room[1] += a[1];
        }
        if self.tail == 0 {
            self.echo.valid = 0;
            self.echo_frames = 0.0;
            for line in &mut self.room {
                line.valid = 0;
            }
        }
        let fade = (self.tail as f32 / 4410.0).min(1.0);
        [
            x[0] + fade * (echo[0] * 0.43 + room[0] * 0.14),
            x[1] + fade * (echo[1] * 0.43 + room[1] * 0.14),
        ]
    }

    fn color(&mut self, mut x: Stereo) -> Stereo {
        if self.crush_clock == 0 {
            self.crusher = x.map(|v| (v * 32.0).round() / 32.0);
        }
        self.crush_clock = (self.crush_clock + 1) % 5;
        x = blend(x, self.crusher, self.wet[4] * 0.86);
        self.phase = (self.phase + 347.0 / RATE as f32).fract();
        let ring = 1.0 - 4.0 * (self.phase - 0.5).abs();
        for (c, v) in x.iter_mut().enumerate() {
            *v *= 1.0 + self.wet[5] * 0.78 * (ring - 1.0);
            *v += self.wet[6] * 0.78 * (0.82 * soft(11.0 * *v) - *v);
            self.hp[c] += 0.047 * (*v - self.hp[c]);
            *v -= self.hp[c] * self.wet[0];
            self.lp[c] += 0.093 * (*v - self.lp[c]);
            *v += self.wet[1] * (self.lp[c] - *v);
        }
        x
    }

    pub fn process(&mut self, audio: &mut [i16], tempo: u32, tick: i32) {
        let packet = self.control.0.load(Ordering::Acquire);
        if packet != self.last_packet {
            self.last_packet = packet;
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
        let mask = packet as u16;
        let crush = ((packet >> 16) & 255) as f32 / 255.0;
        let mute = mask & KILL != 0 && !self.inhibit;
        let beat = 60_000.0 * RATE as f32 / tempo.clamp(20_000, 400_000) as f32;
        let mut mode = mask & TIME;
        if mode != 32 {
            self.brake_spent = false;
        } else if self.brake_spent {
            mode = 0;
        }
        if mode != 0 && self.mode != mode && self.tape.valid >= 128 {
            self.start(mode, beat, tick);
        }
        let bypass = mask & !KILL == 0
            && crush == 0.0
            && self.mode == 0
            && self.tail == 0
            && self.wet == [0.0; 7];
        let goal = std::array::from_fn::<_, 7, _>(|i| {
            if mask & (1 << (8 + i)) != 0 {
                1.0
            } else if i == 4 {
                crush
            } else {
                0.0
            }
        });
        for pair in audio.chunks_exact_mut(2) {
            let dry = [pair[0] as f32 / 32768.0, pair[1] as f32 / 32768.0];
            let mut out = self.tape_sample(dry, mode);
            if !bypass {
                let strength = self.time_gain.max((self.tail as f32 / 4410.0).min(1.0));
                let mut mix = strength;
                for (value, t) in self.wet.iter_mut().zip(goal) {
                    mix = mix.max(slew(value, t, 1.0 / 192.0));
                }
                out = self.color(out);
                out = self.ambience(out, beat * 0.75);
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
                pair[i] = (out[i] * (1.0 - a) * 32768.0).round() as i16;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bypass_is_exact_and_all_rolls_return_to_live_input() {
        let control = Control::default();
        let mut fx = Pads::new(control.clone());
        let mut buf = [i16::MIN, i16::MAX].repeat(22050);
        let source = buf.clone();
        fx.process(&mut buf, 150000, 0);
        assert_eq!(buf, source);
        for k in 0..8 {
            let mut silent = [0; 1024];
            control.send(1 << k, 0.0);
            fx.process(&mut silent, 150000, 0);
            assert!(silent.iter().any(|&v| v != 0));
            control.send(0, 0.0);
            let mut live = [234; 1024];
            fx.process(&mut live, 150000, 0);
            assert_eq!(live[1023], 234);
        }
    }
    #[test]
    fn latched_brake_is_not_an_unprotected_continuous_mute() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        let mut live = vec![8192; 44100];
        fx.process(&mut live, 150000, 0);
        c.send(32, 0.);
        for _ in 0..4 {
            live.fill(8192);
            fx.process(&mut live, 150000, 0);
        }
        assert!(live.iter().all(|v| *v == 8192));
    }

    #[test]
    fn kill_ramps_and_times_out_even_during_latched_effects() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        c.send(KILL | (1 << 12), 0.0);
        let mut a = [16384; 1024];
        fx.process(&mut a, 150000, 0);
        assert!(a[0] > 16000);
        assert_eq!(a[900], 0);
        for _ in 0..37 {
            a.fill(16384);
            fx.process(&mut a, 150000, 0);
        }
        assert_eq!(a[1023], 16384);
        c.send(KILL, 0.0);
        fx.process(&mut a, 150000, 0);
        assert_eq!(a[1023], 16384);
        c.send(0, 0.0);
        fx.process(&mut a, 150000, 0);
        c.send(KILL, 0.0);
        fx.process(&mut a, 150000, 0);
        assert_eq!(a[1023], 0);
    }
    #[test]
    fn fixed_order_sends_decay_and_release_without_rewriting_dry_audio() {
        let c = Control::default();
        let mut fx = Pads::new(c.clone());
        c.send(0x7f00, 0.0);
        let mut a = [11000; 2048];
        fx.process(&mut a, 160000, 0);
        c.send(0, 0.0);
        let mut tail = [0; 2048];
        let mut energy = 0u64;
        for _ in 0..550 {
            tail.fill(0);
            fx.process(&mut tail, 160000, 0);
            energy += tail
                .iter()
                .map(|x| u64::from(x.unsigned_abs()))
                .sum::<u64>();
        }
        assert!(energy > 0);
        assert_eq!(tail, [0; 2048]);
    }
}
