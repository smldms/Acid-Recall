//! Deterministic transformations. Events use a fixed rank for each (voice, step),
//! never a new random number per slider drag or redraw.
use super::{Bank, Mode, ROWS, Snapshot};
use crate::{
    generator::Options,
    midi::{Kind, kind},
    studio::midi::acid::{Domain, FIELDS},
};
use orb_engine::studio::{acid_synth::Slot, rumble::KNOBS};

pub(super) fn group(id: &str) -> usize {
    let section = id.split('.').next().unwrap_or("");
    match section {
        "tb303_1" | "mixer1" | "pattern1" | "duck1" => 0,
        "acidsynth1" => 1,
        "tb303_2" | "mixer2" | "pattern2" | "duck2" => 2,
        "acidsynth2" => 3,
        "tr808" | "mixer3" | "pattern3" => 4,
        "tr909" | "mixer4" | "pattern4" => 5,
        s if s.starts_with("sampler") => 6,
        _ => match id {
            s if s.starts_with("studio.tr808.") => 4,
            s if s.starts_with("studio.tr909.") => 5,
            "studio.trim808" | "studio.iron808" | "studio.ch808" => 4,
            "studio.trim909" | "studio.iron909" | "studio.ride909" => 5,
            "studio.send1" | "studio.filter1" => 0,
            "studio.send2" | "studio.filter2" => 2,
            "studio.send3" | "studio.filter3" => 4,
            "studio.send4" | "studio.filter4" => 5,
            "studio.filter5" => 6,
            _ => 7,
        },
    }
}

fn sound(to: &mut Slot, from: &Slot) {
    to.patch = from.patch;
    to.macros = from.macros;
    to.preset = from.preset;
    to.user_preset.clone_from(&from.user_preset);
    to.enabled = from.enabled;
}

impl Bank {
    pub(super) fn mask(
        &self,
        live: &Snapshot,
        requested: &Snapshot,
        mode: Mode,
        op: u8,
    ) -> Snapshot {
        let mut out = live.clone();
        let music = mode != Mode::Sound;
        let audio = mode != Mode::Pattern;
        let allowed = |g| self.allows(g, op);
        let include = |id: &str| allowed(group(id)) && !self.locked(id, op);
        if audio {
            for (id, value) in &requested.controls {
                if include(id) {
                    out.controls.insert(id.clone(), *value);
                }
            }
            if include("tr909.ch_level") {
                out.closed_hat = requested.closed_hat;
            }
            if allowed(7) {
                out.macros = requested.macros.clone();
                out.sidechain = requested.sidechain.clone();
                out.resources[8] = requested.resources[8];
            }
            for i in 0..2 {
                if !include(&format!("duck{}.on", i + 1)) {
                    out.sidechain.bypass[i] = live.sidechain.bypass[i];
                }
                if !include(&format!("duck{}.depth", i + 1)) {
                    out.sidechain.depth[i] = live.sidechain.depth[i];
                }
            }
            if !include("duck.release") {
                out.sidechain.release_ms = live.sidechain.release_ms;
            }
            if !include("duck.source") {
                out.sidechain.source = live.sidechain.source;
            }
            if !include("duck.instrument") {
                out.sidechain.instrument = live.sidechain.instrument;
            }
            if ROWS.iter().all(|&g| allowed(g)) {
                out.solo = requested.solo;
                out.solo_mask = requested.solo_mask;
            }
        }
        if music {
            if allowed(7) {
                out.seed = requested.seed;
            }
            for (i, g) in [1, 3, 6].into_iter().enumerate() {
                if allowed(g) && (g == 6 || !self.locked(&format!("acidsynth{}.steps", i + 1), op))
                {
                    out.live_patterns[i] = requested.live_patterns[i];
                }
            }
            for (i, &g) in ROWS.iter().take(4).enumerate() {
                if allowed(g) && !self.locked(&format!("pattern{}.steps", i + 1), op) {
                    out.patterns[i].clone_from(&requested.patterns[i]);
                    out.selected[i] = requested.selected[i];
                }
            }
        }
        let current = &live.settings;
        let dest = &mut out.settings;
        let next = &requested.settings;
        for i in 0..2 {
            let from = &current.synth_slots[i];
            let to = &next.synth_slots[i];
            let slot = &mut dest.synth_slots[i];
            let tag = format!("acidsynth{}.", i + 1);
            if allowed(i * 2 + 1) {
                if music && !self.locked(&(tag.clone() + "steps"), op) {
                    slot.clone_from(to);
                    if !audio {
                        sound(slot, from);
                    }
                } else if audio {
                    sound(slot, to);
                }
                if audio && self.locked(&(tag.clone() + "preset"), op) {
                    sound(slot, from);
                }
                for field in FIELDS {
                    if !matches!(field.id, "preset" | "audition")
                        && self.locked(&(tag.clone() + field.id), op)
                    {
                        field.set_position(slot, field.position(from));
                    }
                }
            }
            // Keep the previous editing surface even when the new layer is muted.
            let tb = if audio && allowed(i * 2) { to } else { from };
            slot.tb_enabled = if slot.enabled == tb.enabled {
                tb.tb_enabled
            } else {
                Some(tb.tb_active())
            };
            slot.edit_synth = if slot.enabled == from.enabled {
                from.edit_synth
            } else {
                Some(from.editing_synth())
            };
            if audio
                && include(if i == 0 {
                    "studio.trim808"
                } else {
                    "studio.trim909"
                })
            {
                dest.drum_gain_db[i] = next.drum_gain_db[i];
            }
            if audio && include(["studio.iron808", "studio.iron909"][i]) {
                dest.iron[i] = next.iron[i];
            }
            if audio && allowed(i + 4) {
                let key = ["studio.tr808.", "studio.tr909."][i];
                let prior = std::mem::replace(&mut dest.kits[i], next.kits[i].clone());
                for id in self.protected.keys().filter(|k| k.starts_with(key)) {
                    if self.locked(id, op)
                        && let Some((_, column, field)) = crate::studio::midi::tr_target(id)
                    {
                        let from = &prior.lanes[column];
                        let kit = std::sync::Arc::make_mut(&mut dest.kits[i]);
                        let to = &mut kit.lanes[column];
                        match field {
                            "impact" => kit.impact = prior.impact,
                            "tune" => to.tune = from.tune,
                            "decay" => to.decay = from.decay,
                            "delay" => to.delay_ms = from.delay_ms,
                            "delay_send" => to.delay_send = from.delay_send,
                            _ => {}
                        }
                    }
                }
            }
            if audio && include(["studio.ch808", "studio.ride909"][i]) {
                dest.hat_tail[i] = next.hat_tail[i];
            }
        }
        if allowed(6) {
            for i in 0..8 {
                let to = &next.lanes[i];
                let lane = &mut dest.lanes[i];
                let old = &current.lanes[i];
                if audio {
                    dest.lanes[i].clone_from(to);
                    out.resources[i] = requested.resources[i];
                    let lane = &mut dest.lanes[i];
                    if !music || self.locked(&format!("sampler{}.steps", i + 1), op) {
                        lane.steps.clone_from(&old.steps);
                        lane.bars = old.bars;
                    }
                    macro_rules! protect {
                        ($($label:literal:$name:ident),*)=>{$(
                            if self.locked(&format!("sampler{}.{}",i+1,$label),op){ lane.$name=old.$name; }
                        )*};
                    }
                    protect!("level":gain,"pan":pan,"pitch":pitch,"send":send,"start":start,"end":end,
                        "attack":attack_ms,"release":release_ms,"gate":gate,"mode":mode,"reverse":reverse,
                        "warp":warp,"warp_bpm":warp_bpm,"warp_beats":warp_beats,"mute":muted,"solo":solo,
                        "choke":choke,"gater_source":gater_source,"gater_instrument":gater_instrument,
                        "gater_hold":gater_hold,"gater_depth":gater_depth,"gater_attack_ms":gater_attack_ms,
                        "gater_release_ms":gater_release_ms,"sidechain":sidechain,
                        "sidechain_source":sidechain_source,"sidechain_instrument":sidechain_instrument);
                } else if music && !self.locked(&format!("sampler{}.steps", i + 1), op) {
                    lane.steps.clone_from(&to.steps);
                    lane.bars = to.bars;
                }
            }
        }
        if audio {
            for i in 0..5 {
                if include(&format!("studio.filter{}", i + 1)) {
                    dest.filters[i] = next.filters[i];
                }
                if i < 4 && include(&format!("studio.send{}", i + 1)) {
                    dest.sends[i] = next.sends[i];
                }
            }
            macro_rules! copy {
                ($($id:literal:$($field:ident).+),*)=>{$(
                    if include($id) { dest.$($field).+ = next.$($field).+; }
                )*};
            }
            copy!("studio.drive":drive_model,"studio.enabled":enabled,"studio.return":return_gain,"studio.predelay":predelay_ms,
                "studio.low_cut":low_cut,"studio.high_cut":high_cut,"studio.width":width,
                "studio.rumble.enabled":rumble.enabled,"studio.rumble.source":rumble.source,
                "studio.rumble.sync":rumble.sync,"studio.rumble.cadence":rumble.cadence,
                "sampler.on":sampler_bus.enabled,
                "sampler.level":sampler_bus.gain,"sampler.pan":sampler_bus.pan,"sampler.dist":sampler_bus.dist,
                "sampler.delay":sampler_bus.delay,"sampler.send":sampler_bus.reverb_send);
            for (i, id) in KNOBS.iter().enumerate() {
                if include(&format!("studio.rumble.{id}")) {
                    dest.rumble.values[i] = next.rumble.values[i];
                }
            }
        }
        out
    }
}

pub(super) fn rank(seed: u32, lane: usize, index: usize) -> u32 {
    let mut x = seed
        .wrapping_add((lane as u32).wrapping_mul(0x9e3779b9))
        .wrapping_add(index as u32);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

fn pitch(n: u8, roll: u32, opt: &Options, bank: &Bank) -> u8 {
    if n == 0 {
        return 0;
    }
    let note = i16::from(n);
    let rel = note - i16::from(opt.root);
    if bank.guards.root && rel.rem_euclid(12) == 0 {
        return n;
    }
    let direction = if roll & 1 == 0 { 1 } else { -1 };
    for d in 1..=12 {
        let p = note + direction * d;
        if !(1..128).contains(&p) || bank.guards.register && (p / 12 != note / 12 || d > 5) {
            continue;
        }
        if !bank.guards.scale
            || opt
                .scale
                .intervals()
                .contains(&((p - i16::from(opt.root)).rem_euclid(12) as u8))
        {
            return p as u8;
        }
    }
    n
}

pub(super) fn mutate(base: &Snapshot, bank: &Bank, n: u16, options: &Options) -> Snapshot {
    let mut out = base.clone();
    if n == 0 {
        return out;
    }
    let amount = u32::from(n);
    let rhythm = !bank.guards.density && !bank.guards.groove;
    for (row, data) in out.patterns.iter_mut().enumerate() {
        let size = if row < 2 { 6 } else { 12 };
        if data.len() < 2 {
            continue;
        }
        let length = data[1] as usize;
        for (i, step) in data[2..].chunks_exact_mut(size).take(length).enumerate() {
            let r = rank(bank.seed, row, i);
            if row < 2 {
                if step[5] == 0 {
                    if r % 1200 < amount {
                        step[2] ^= 1;
                    }
                    if 260 + (r >> 5) % 880 < amount {
                        step[1] ^= 1;
                    }
                    if 460 + (r >> 13) % 960 < amount {
                        let p = pitch(48 + step[0].min(11), r, options, bank);
                        step[0] = p % 12;
                        if !bank.guards.register && !(48..60).contains(&p) {
                            step[3] = u8::from(p >= 60);
                            step[4] = u8::from(p < 48);
                        }
                    }
                    if rhythm && i % 4 != 0 && 740 + r % 1500 < amount {
                        step[5] = 1;
                        step[1] = 0;
                    }
                } else if rhythm && 350 + r % 1900 < amount {
                    step[0] = options.root % 12;
                    step[5] = 0;
                    step[1] = 0;
                    step[2] = 0;
                }
            } else {
                // Global accents also affect BD. Preserve both on every protected kick.
                let protected = bank.guards.kick && step[1] != 0;
                if !protected && r % 1800 < amount && step.iter().skip(1).any(|&v| v > 0) {
                    step[0] ^= 1;
                }
                let voice = if bank.guards.kick {
                    2 + (r as usize % 10)
                } else {
                    1 + (r as usize % 11)
                };
                if rhythm && 230 + ((r >> 12) % 1150) < amount {
                    step[voice] = u8::from(step[voice] == 0);
                }
                if row == 3 && !bank.guards.groove {
                    for (voice, value) in
                        step.iter_mut()
                            .enumerate()
                            .skip(if bank.guards.kick { 2 } else { 1 })
                    {
                        if *value != 0 && rank(bank.seed, voice + 100, i) % 1600 < amount {
                            *value = if *value == 1 { 2 } else { 1 };
                        }
                    }
                }
            }
        }
    }
    for (row, slot) in out.settings.synth_slots.iter_mut().enumerate() {
        for i in 0..slot.step_count() {
            let r = rank(bank.seed, row + 4, i);
            let mut s = slot.step(i);
            if s.notes.iter().any(|&v| v != 0) {
                if !bank.guards.groove && 120 + r % 1000 < amount {
                    s.gate_steps = s.gate_steps.saturating_add(1).min(16);
                }
                for (j, key) in s.notes.iter_mut().enumerate() {
                    let h = rank(bank.seed, row + 10, i * 4 + j);
                    if 350 + h % 1050 < amount {
                        *key = pitch(*key, h, options, bank);
                    }
                }
                if rhythm && i % 4 != 0 && 720 + r % 1400 < amount {
                    s = Default::default();
                }
            }
            if s != slot.step(i) {
                *slot.step_mut(i) = s;
            }
        }
    }
    for (i, lane) in out.settings.lanes.iter_mut().enumerate() {
        for (j, value) in lane
            .steps
            .iter_mut()
            .take(16 * usize::from(lane.bars))
            .enumerate()
        {
            let r = rank(bank.seed, i + 20, j);
            if *value != 0 && r % 1400 < amount {
                *value = ((*value as u16 * 3 / 4).max(1)) as u8;
            }
        }
    }
    out
}

/// Endpoints are returned verbatim. Synth cutoff is already in log-frequency coordinates.
pub(super) fn morph(a: &Snapshot, b: &Snapshot, amount: u16) -> Snapshot {
    if amount == 0 {
        return a.clone();
    }
    if amount >= 1000 {
        return b.clone();
    }
    let t = f64::from(amount) / 1000.0;
    let mix = |x: f64, y: f64| x + (y - x) * t;
    let geo = |x: f64, y: f64| mix(x.max(0.001).ln(), y.max(0.001).ln()).exp();
    let mut out = if amount < 500 { a.clone() } else { b.clone() };
    let use_b = |lane, at| rank(0xca51, lane, at) % 1000 < u32::from(amount);
    for (id, value) in &mut out.controls {
        if matches!(kind(id), Some(Kind::Knob | Kind::Fader))
            && let (Some(x), Some(y)) = (a.controls.get(id), b.controls.get(id))
        {
            *value = mix(f64::from(*x), f64::from(*y)).round() as i32;
        }
    }
    for i in 0..4 {
        let x = &a.patterns[i];
        let y = &b.patterns[i];
        if x.len() != y.len() || x.len() < 2 || x[1] != y[1] {
            continue;
        }
        let size = if i < 2 { 6 } else { 1 };
        for (j, chunk) in out.patterns[i][2..].chunks_exact_mut(size).enumerate() {
            let source = if use_b(i, j) { y } else { x };
            chunk.copy_from_slice(&source[2 + j * size..2 + (j + 1) * size]);
        }
    }
    for i in 0..16 {
        out.macros.values[i] = mix(a.macros.values[i] as f64, b.macros.values[i] as f64) as f32;
    }
    for i in 0..2 {
        out.sidechain.depth[i] =
            mix(a.sidechain.depth[i] as f64, b.sidechain.depth[i] as f64).round() as u8;
    }
    out.sidechain.release_ms =
        mix(a.sidechain.release_ms as f64, b.sidechain.release_ms as f64).round() as u16;
    let (a, b, o) = (&a.settings, &b.settings, &mut out.settings);
    for i in 0..2 {
        o.hat_tail[i] = mix(f64::from(a.hat_tail[i]), f64::from(b.hat_tail[i])).round() as u8;
        if a.kits[i] != b.kits[i] {
            let kit = std::sync::Arc::make_mut(&mut o.kits[i]);
            kit.impact = mix(f64::from(a.kits[i].impact), f64::from(b.kits[i].impact)).round() as u8;
            for (j, z) in kit.lanes.iter_mut().enumerate().skip(1) {
                let (x, y) = (&a.kits[i].lanes[j], &b.kits[i].lanes[j]);
                z.tune = mix(f64::from(x.tune), f64::from(y.tune)).round() as i8;
                z.decay = mix(f64::from(x.decay), f64::from(y.decay)).round() as u8;
                z.delay_ms = mix(f64::from(x.delay_ms), f64::from(y.delay_ms)).round() as u8;
                z.delay_send = mix(f64::from(x.delay_send), f64::from(y.delay_send)).round() as u8;
            }
        }
        o.drum_gain_db[i] = mix(a.drum_gain_db[i], b.drum_gain_db[i]);
        let (x, y, z) = (&a.synth_slots[i], &b.synth_slots[i], &mut o.synth_slots[i]);
        for field in FIELDS {
            if matches!(field.domain, Domain::Unit | Domain::Ratio | Domain::Bipolar) {
                field.set_position(
                    z,
                    mix(field.position(x) as f64, field.position(y) as f64) as f32,
                );
            }
        }
        if x.length == y.length && x.ticks_per_step() == y.ticks_per_step() {
            for j in 0..x.step_count() {
                let step = if use_b(4 + i, j) {
                    y.step(j)
                } else {
                    x.step(j)
                };
                if z.step(j) != step {
                    *z.step_mut(j) = step;
                }
            }
        }
    }
    for i in 0..5 {
        o.filters[i] = mix(a.filters[i] as f64, b.filters[i] as f64).round() as u16;
        if i < 4 {
            o.sends[i] = mix(a.sends[i], b.sends[i]);
        }
    }
    for i in 0..6 {
        o.rumble.values[i] = mix(a.rumble.values[i] as f64, b.rumble.values[i] as f64) as f32;
    }
    o.low_cut = geo(a.low_cut, b.low_cut);
    o.high_cut = geo(a.high_cut, b.high_cut);
    o.predelay_ms = mix(a.predelay_ms, b.predelay_ms);
    o.width = mix(a.width, b.width);
    o.return_gain = mix(a.return_gain, b.return_gain);
    o.sampler_bus.gain = mix(a.sampler_bus.gain, b.sampler_bus.gain);
    o.sampler_bus.pan = mix(a.sampler_bus.pan, b.sampler_bus.pan);
    o.sampler_bus.delay = mix(a.sampler_bus.delay, b.sampler_bus.delay);
    o.sampler_bus.reverb_send = mix(a.sampler_bus.reverb_send, b.sampler_bus.reverb_send);
    for i in 0..8 {
        let (x, y, z) = (&a.lanes[i], &b.lanes[i], &mut o.lanes[i]);
        macro_rules! fade { ($($f:ident),*)=>{$(z.$f=mix(x.$f,y.$f);)*}; }
        fade!(
            gain,
            pan,
            send,
            gate,
            attack_ms,
            release_ms,
            gater_hold,
            gater_depth,
            gater_attack_ms,
            gater_release_ms
        );
        if x.bars == y.bars {
            for (j, ((v, p), q)) in z.steps.iter_mut().zip(&x.steps).zip(&y.steps).enumerate() {
                *v = if use_b(i + 50, j) { *q } else { *p };
            }
        }
    }
    out
}

pub(super) fn defer_discrete(dest: &mut Snapshot, live: &Snapshot) -> bool {
    let mut held = false;
    for i in 0..4 {
        if dest.patterns[i].get(1) != live.patterns[i].get(1) {
            dest.patterns[i].clone_from(&live.patterns[i]);
            dest.selected[i] = live.selected[i];
            held = true;
        }
    }
    for i in 0..2 {
        let from = &live.settings.synth_slots[i];
        let to = &mut dest.settings.synth_slots[i];
        if from.length != to.length || from.ticks_per_step() != to.ticks_per_step() {
            dest.live_patterns[i] = live.live_patterns[i];
            let sound_state = to.clone();
            *to = from.clone();
            sound(to, &sound_state);
            held = true;
        }
        if from.patch.osc_mode != to.patch.osc_mode {
            to.patch.osc_mode = from.patch.osc_mode;
            held = true;
        }
    }
    for (a, b) in live.settings.lanes.iter().zip(&mut dest.settings.lanes) {
        if a.bars != b.bars {
            dest.live_patterns[2] = live.live_patterns[2];
            b.steps.clone_from(&a.steps);
            b.bars = a.bars;
            held = true;
        }
    }
    held
}

/// Rank hat / rim variations separately from Mutate. Never touch accent or BD.
pub(super) fn chaos(source: &[u8], amount: u16, bank: &Bank, machine: usize) -> Vec<u8> {
    let mut result = source.to_vec();
    let length = usize::from(result[1]);
    for (i, step) in result[2..].chunks_exact_mut(12).take(length).enumerate() {
        let h = rank(bank.seed, machine + 190, i);
        if u32::from(amount) > h % 1800 {
            let at = 2 + ((h >> 16) as usize % 10);
            if !bank.guards.density && !bank.guards.groove {
                step[at] = u8::from(step[at] == 0);
            } else if machine == 1 && step[at] != 0 {
                step[at] = if step[at] == 1 { 2 } else { 1 };
            }
        }
    }
    result
}
