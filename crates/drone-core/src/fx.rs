//! The effects bank: six slots, each holding an effect (chorus, flanger, phaser, tape delay, drive,
//! tremolo) on one of four inputs: the drone, the Keys, both (each through its own copy of the effect,
//! so the two stay apart), or the whole mix after the Delay and Reverb. On each input, slots play in
//! slot order. Native only: the browser version has no effects, so a patch with an empty bank sounds
//! exactly as it does there (the bank isn't in the signal path at all).
//!
//! In the patch it's `fx`: `{"slots": [{"type": "chorus", "on": true, "in": "both", "rate": 0.6, …},
//! …six]}`. Each slot keeps only its own effect's settings.
//!
//! Everything that allocates (the delay lines) is made in [`FxBank::new`], off the audio thread, for
//! every slot and effect, so changing an effect never allocates.

use crate::dsp::delay::DelayLine;
use crate::dsp::fast_tanh;
use crate::dsp::smooth::Smooth;
use serde_json::{json, Value};
use std::f64::consts::{PI, TAU};

pub const FX_SLOTS: usize = 6;
/// The most settings an effect has.
pub const MAX_PARAMS: usize = 5;

/// How a setting is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Pct,
    Hz,
    Sec,
    /// -100 % … +100 %.
    Signed,
}

/// One of an effect's settings.
#[derive(Clone, Copy, Debug)]
pub struct FxParam {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub log: bool,
    pub unit: Unit,
}

const fn param(
    key: &'static str,
    label: &'static str,
    min: f64,
    max: f64,
    default: f64,
    log: bool,
    unit: Unit,
) -> FxParam {
    FxParam {
        key,
        label,
        min,
        max,
        default,
        log,
        unit,
    }
}

/// An effect: its id in the patch, its name, and its settings.
#[derive(Clone, Copy, Debug)]
pub struct FxKind {
    pub id: &'static str,
    pub name: &'static str,
    pub params: &'static [FxParam],
}

pub const NONE: u8 = 0;
pub const CHORUS: u8 = 1;
pub const FLANGER: u8 = 2;
pub const PHASER: u8 = 3;
pub const TAPE: u8 = 4;
pub const DRIVE: u8 = 5;
pub const TREMOLO: u8 = 6;

/// A slot's input: (id in the patch, name).
pub const INPUTS: [(&str, &str); 4] = [("drone", "Drone"), ("keys", "Keys"), ("both", "Both"), ("mix", "Mix")];
pub const IN_DRONE: u8 = 0;
pub const IN_KEYS: u8 = 1;
pub const IN_BOTH: u8 = 2;
pub const IN_MIX: u8 = 3;

const MIX: FxParam = param("mix", "Mix", 0.0, 1.0, 0.5, false, Unit::Pct);

/// The effects, by index (`NONE` is an empty slot). Saved by `id`: add new ones at the end.
pub const FX_KINDS: [FxKind; 7] = [
    FxKind {
        id: "none",
        name: "Empty",
        params: &[],
    },
    FxKind {
        id: "chorus",
        name: "Chorus",
        params: &[
            param("rate", "Rate", 0.05, 5.0, 0.6, true, Unit::Hz),
            param("depth", "Depth", 0.0, 1.0, 0.5, false, Unit::Pct),
            param("width", "Width", 0.0, 1.0, 0.8, false, Unit::Pct),
            MIX,
        ],
    },
    FxKind {
        id: "flanger",
        name: "Flanger",
        params: &[
            param("rate", "Rate", 0.02, 5.0, 0.15, true, Unit::Hz),
            param("depth", "Depth", 0.0, 1.0, 0.6, false, Unit::Pct),
            param("feedback", "Feedback", -0.95, 0.95, 0.5, false, Unit::Signed),
            MIX,
        ],
    },
    FxKind {
        id: "phaser",
        name: "Phaser",
        params: &[
            param("rate", "Rate", 0.02, 5.0, 0.2, true, Unit::Hz),
            param("depth", "Depth", 0.0, 1.0, 0.7, false, Unit::Pct),
            param("feedback", "Feedback", 0.0, 0.9, 0.5, false, Unit::Pct),
            MIX,
        ],
    },
    FxKind {
        id: "tape",
        name: "Tape Delay",
        params: &[
            param("time", "Time", 0.05, 2.0, 0.45, true, Unit::Sec),
            param("feedback", "Feedback", 0.0, 0.95, 0.45, false, Unit::Pct),
            param("wow", "Wow", 0.0, 1.0, 0.3, false, Unit::Pct),
            param("tone", "Tone", 500.0, 12000.0, 3500.0, true, Unit::Hz),
            param("mix", "Mix", 0.0, 1.0, 0.35, false, Unit::Pct),
        ],
    },
    FxKind {
        id: "drive",
        name: "Drive",
        params: &[
            param("drive", "Drive", 0.0, 1.0, 0.4, false, Unit::Pct),
            param("tone", "Tone", 500.0, 16000.0, 6000.0, true, Unit::Hz),
            param("mix", "Mix", 0.0, 1.0, 1.0, false, Unit::Pct),
        ],
    },
    FxKind {
        id: "tremolo",
        name: "Tremolo",
        params: &[
            param("rate", "Rate", 0.05, 12.0, 4.0, true, Unit::Hz),
            param("depth", "Depth", 0.0, 1.0, 0.5, false, Unit::Pct),
            param("stereo", "Stereo", 0.0, 1.0, 0.0, false, Unit::Pct),
        ],
    },
];

pub fn kind_index(id: &str) -> Option<usize> {
    FX_KINDS.iter().position(|k| k.id == id)
}

/// A slot holding `kind` at its default settings, switched on.
pub fn default_slot(kind: usize) -> Value {
    let k = &FX_KINDS[kind.min(FX_KINDS.len() - 1)];
    let mut v = json!({"type": k.id, "on": true, "in": "both"});
    for p in k.params {
        v[p.key] = json!(p.default);
    }
    v
}

/// The bank in a new patch: empty.
pub fn default_value() -> Value {
    json!({"slots": (0..FX_SLOTS).map(|_| default_slot(0)).collect::<Vec<_>>()})
}

pub fn input_index(id: &str) -> Option<usize> {
    INPUTS.iter().position(|i| i.0 == id)
}

/// Check a loaded bank the patch way: unknown effects become empty slots, settings are clamped, and
/// missing ones take their defaults.
pub fn normalize(v: &Value) -> Value {
    let mut d = default_value();
    if let Some(slots) = v["slots"].as_array() {
        for (i, s) in slots.iter().take(FX_SLOTS).enumerate() {
            let kind = s["type"].as_str().and_then(kind_index).unwrap_or(0);
            let mut out = default_slot(kind);
            if let Some(on) = s["on"].as_bool() {
                out["on"] = json!(on);
            }
            if let Some(i) = s["in"].as_str().and_then(input_index) {
                out["in"] = json!(INPUTS[i].0);
            }
            for p in FX_KINDS[kind].params {
                if let Some(x) = s[p.key].as_f64().filter(|x| x.is_finite()) {
                    out[p.key] = json!(x.clamp(p.min, p.max));
                }
            }
            d["slots"][i] = out;
        }
    }
    d
}

/// One slot, as plain numbers for the engine: its effect, on or off, and its settings in the order of
/// its kind's `params`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlotParams {
    pub kind: u8,
    pub on: bool,
    /// `IN_DRONE`, `IN_KEYS`, `IN_BOTH` or `IN_MIX`.
    pub input: u8,
    pub v: [f64; MAX_PARAMS],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FxParams {
    pub slots: [SlotParams; FX_SLOTS],
}

impl FxParams {
    pub fn from_value(v: &Value) -> FxParams {
        let mut out = FxParams::default();
        for (i, slot) in out.slots.iter_mut().enumerate() {
            let s = &v["slots"][i];
            let kind = s["type"].as_str().and_then(kind_index).unwrap_or(0);
            slot.kind = kind as u8;
            slot.on = s["on"].as_bool().unwrap_or(true);
            slot.input = s["in"].as_str().and_then(input_index).unwrap_or(IN_BOTH as usize) as u8;
            for (j, p) in FX_KINDS[kind].params.iter().enumerate() {
                slot.v[j] = s[p.key].as_f64().unwrap_or(p.default).clamp(p.min, p.max);
            }
        }
        out
    }

    /// Whether any slot holds an effect.
    pub fn any(&self) -> bool {
        self.slots.iter().any(|s| s.kind != NONE)
    }
}

// ---------------------------------------------------------------- the effects

/// The longest chorus or flanger delay, in seconds.
const SHORT_MAX: f64 = 0.05;
/// The longest tape delay, in seconds (with room for the wow).
const TAPE_MAX: f64 = 2.1;
const PHASER_STAGES: usize = 6;

/// A one-pole low-pass.
#[derive(Clone, Copy, Default)]
struct OnePole {
    z: f64,
}

impl OnePole {
    #[inline]
    fn lp(&mut self, x: f64, a: f64) -> f64 {
        self.z += (x - self.z) * a;
        self.z
    }
}

/// The coefficient of a one-pole low-pass at `hz`.
fn one_pole(hz: f64, rate: f64) -> f64 {
    1.0 - (-TAU * hz / rate).exp()
}

/// What one copy of an effect holds: a slot on Both has two, one per input.
struct State {
    short: [DelayLine; 2],
    tape: [DelayLine; 2],
    /// Feedback carried to the next sample (flanger, phaser).
    fb: [f64; 2],
    /// Phaser all-passes, per channel.
    ap: [[f64; PHASER_STAGES]; 2],
    /// Tape: the darkening and the rumble filter in the loop. Drive: the tone.
    lp: [OnePole; 2],
    hp: [OnePole; 2],
    /// Something to clear before the slot is heard again.
    dirty: bool,
}

impl State {
    fn new(rate: f64) -> State {
        let line = |s: f64| DelayLine::new((s * rate) as usize);
        State {
            short: [line(SHORT_MAX), line(SHORT_MAX)],
            tape: [line(TAPE_MAX), line(TAPE_MAX)],
            fb: [0.0; 2],
            ap: [[0.0; PHASER_STAGES]; 2],
            lp: [OnePole::default(); 2],
            hp: [OnePole::default(); 2],
            dirty: false,
        }
    }

    /// Forget everything (echoes, feedback, filter states).
    fn clear(&mut self) {
        if self.dirty {
            for c in 0..2 {
                self.short[c].clear();
                self.tape[c].clear();
            }
            self.dirty = false;
        }
        self.fb = [0.0; 2];
        self.ap = [[0.0; PHASER_STAGES]; 2];
        self.lp = [OnePole::default(); 2];
        self.hp = [OnePole::default(); 2];
    }
}

/// This sample's settings and sweep, shared by a slot's copies.
#[derive(Clone, Copy)]
struct Now {
    v: [f64; MAX_PARAMS],
    /// The sweep's phase (and the tape's flutter), and the tape's slow wow.
    ph: f64,
    ph2: f64,
    en: f64,
}

struct Slot {
    kind: u8,
    on: bool,
    input: u8,
    /// Fades the slot in and out, so switching it never clicks.
    en: Smooth,
    v: [Smooth; MAX_PARAMS],
    phase: f64,
    phase2: f64,
    st: [State; 2],
}

impl Slot {
    fn new(rate: f64) -> Slot {
        Slot {
            kind: NONE,
            on: false,
            input: IN_BOTH,
            en: Smooth::new(0.0),
            v: [Smooth::new(0.0); MAX_PARAMS],
            phase: 0.0,
            phase2: 0.0,
            st: [State::new(rate), State::new(rate)],
        }
    }

    fn set(&mut self, p: &SlotParams, rate: f64) {
        if p.kind != self.kind || p.input != self.input {
            // A new effect, or the same one moved to another input, starts clean.
            self.kind = p.kind;
            self.input = p.input;
            for st in self.st.iter_mut() {
                st.clear();
            }
            for (j, s) in self.v.iter_mut().enumerate() {
                s.jump(p.v[j]);
            }
            self.en.jump(0.0);
        }
        if p.on && !self.on && self.en.v < 1e-4 {
            for st in self.st.iter_mut() {
                st.clear();
            }
        }
        self.on = p.on;
        let live = p.kind != NONE && p.on;
        self.en.set(if live { 1.0 } else { 0.0 }, 0.02, rate);
        for (j, s) in self.v.iter_mut().enumerate() {
            // The tape's time glides slowly, like a tape machine's speed.
            let tc = if p.kind == TAPE && j == 0 { 0.25 } else { 0.05 };
            s.set(p.v[j], tc, rate);
        }
    }

    fn audible(&self) -> bool {
        self.kind != NONE && (self.on || self.en.v > 1e-4)
    }

    /// Step the settings and the sweep one sample.
    fn advance(&mut self, inv_rate: f64) -> Now {
        let mut v = [0.0; MAX_PARAMS];
        for (j, s) in self.v.iter_mut().enumerate() {
            v[j] = s.step();
        }
        let hz = match self.kind {
            TAPE => 6.3, // flutter
            DRIVE => 0.0,
            _ => v[0],
        };
        let now = Now {
            v,
            ph: self.phase,
            ph2: self.phase2,
            en: self.en.step(),
        };
        self.phase = (self.phase + hz * inv_rate).fract();
        self.phase2 = (self.phase2 + 0.45 * inv_rate).fract();
        now
    }
}

/// One copy of an effect, one sample.
#[inline]
fn run(kind: u8, st: &mut State, n: &Now, x: [f64; 2], rate: f64) -> [f64; 2] {
    let y = match kind {
        CHORUS => chorus(st, x, n, rate),
        FLANGER => flanger(st, x, n, rate),
        PHASER => phaser(st, x, n, rate),
        TAPE => tape(st, x, n, rate),
        DRIVE => drive(st, x, n, rate),
        TREMOLO => tremolo(x, n),
        _ => x,
    };
    [x[0] + (y[0] - x[0]) * n.en, x[1] + (y[1] - x[1]) * n.en]
}

/// Three voices per side, swept by one slow sine at three phases; the right side a quarter turn on
/// at full width.
fn chorus(st: &mut State, x: [f64; 2], n: &Now, rate: f64) -> [f64; 2] {
    let [_, depth, width, mix, _] = n.v;
    st.dirty = true;
    let mut out = [0.0; 2];
    for c in 0..2 {
        st.short[c].write(x[c]);
        let off = c as f64 * width * 0.25;
        let mut wet = 0.0;
        for k in 0..3 {
            let s = (TAU * (n.ph + off + k as f64 / 3.0)).sin();
            let ms = 15.0 + depth * 7.0 * s;
            wet += st.short[c].read(ms * 0.001 * rate);
        }
        out[c] = x[c] * (1.0 - mix) + wet / 3.0 * mix;
    }
    out
}

/// A short swept delay fed back into itself.
fn flanger(st: &mut State, x: [f64; 2], n: &Now, rate: f64) -> [f64; 2] {
    let [_, depth, fb, mix, _] = n.v;
    st.dirty = true;
    let mut out = [0.0; 2];
    for c in 0..2 {
        let s = 0.5 - 0.5 * (TAU * (n.ph + c as f64 * 0.25)).cos();
        let ms = 0.3 + depth * 5.0 * s;
        let wet = st.short[c].read(ms * 0.001 * rate);
        st.short[c].write(x[c] + fast_tanh(wet * fb));
        out[c] = x[c] * (1.0 - mix * 0.5) + wet * mix * 0.5;
    }
    out
}

/// Six swept all-passes with feedback.
fn phaser(st: &mut State, x: [f64; 2], n: &Now, rate: f64) -> [f64; 2] {
    let [_, depth, fb, mix, _] = n.v;
    let mut out = [0.0; 2];
    for c in 0..2 {
        let s = 0.5 - 0.5 * (TAU * (n.ph + c as f64 * 0.25)).cos();
        let f = (180.0 * 2f64.powf(depth * 5.0 * s)).min(rate * 0.45);
        let t = (PI * f / rate).tan();
        let a = (t - 1.0) / (t + 1.0);
        let mut y = x[c] + st.fb[c] * fb;
        for z in st.ap[c].iter_mut() {
            let o = a * y + *z;
            *z = y - a * o;
            y = o;
        }
        st.fb[c] = fast_tanh(y);
        out[c] = x[c] * (1.0 - mix * 0.5) + y * mix * 0.5;
    }
    out
}

/// A tape echo: wow and flutter wobble the delay, and each repeat comes back darker, thinner and a
/// little saturated.
fn tape(st: &mut State, x: [f64; 2], n: &Now, rate: f64) -> [f64; 2] {
    let [time, fb, wow, tone, mix] = n.v;
    st.dirty = true;
    let a_lp = one_pole(tone, rate);
    let a_hp = one_pole(90.0, rate);
    let mut out = [0.0; 2];
    for c in 0..2 {
        let wobble = wow * (3.0 * (TAU * (n.ph2 + c as f64 * 0.13)).sin() + 0.5 * (TAU * n.ph).sin());
        let d = (time + wobble * 0.001) * rate;
        let r = st.tape[c].read(d);
        let dark = st.lp[c].lp(r, a_lp);
        let thin = dark - st.hp[c].lp(dark, a_hp);
        st.tape[c].write(x[c] + fast_tanh(thin * fb * 1.1) / 1.1);
        out[c] = x[c] + thin * mix;
    }
    out
}

/// Soft saturation, then a tone control.
fn drive(st: &mut State, x: [f64; 2], n: &Now, rate: f64) -> [f64; 2] {
    let [drive, tone, mix, _, _] = n.v;
    let g = 1.0 + drive * 7.0;
    let norm = 1.0 / g.sqrt();
    let a = one_pole(tone, rate);
    let mut out = [0.0; 2];
    for c in 0..2 {
        let y = st.lp[c].lp(fast_tanh(x[c] * g) * norm, a);
        out[c] = x[c] * (1.0 - mix) + y * mix;
    }
    out
}

/// Level swinging with a sine; at full Stereo the two sides swing in turn (auto-pan).
fn tremolo(x: [f64; 2], n: &Now) -> [f64; 2] {
    let [_, depth, stereo, _, _] = n.v;
    let g = |off: f64| 1.0 - depth * (0.5 + 0.5 * (TAU * (n.ph + off)).sin());
    [x[0] * g(0.0), x[1] * g(stereo * 0.5)]
}

/// The six slots, in order.
pub struct FxBank {
    rate: f64,
    inv_rate: f64,
    slots: Vec<Slot>,
}

impl FxBank {
    /// Allocates every slot's delay lines: build it off the audio thread.
    pub fn new(rate: f64) -> FxBank {
        FxBank {
            rate,
            inv_rate: 1.0 / rate,
            slots: (0..FX_SLOTS).map(|_| Slot::new(rate)).collect(),
        }
    }

    pub fn set(&mut self, p: &FxParams) {
        for (s, sp) in self.slots.iter_mut().zip(p.slots.iter()) {
            s.set(sp, self.rate);
        }
    }

    /// Whether anything on the drone or the Keys is (or is still) heard. An empty or switched-off
    /// bank isn't in the signal path at all.
    pub fn active_lanes(&self) -> bool {
        self.slots.iter().any(|s| s.audible() && s.input != IN_MIX)
    }

    /// Whether anything on the whole mix is heard.
    pub fn active_mix(&self) -> bool {
        self.slots.iter().any(|s| s.audible() && s.input == IN_MIX)
    }

    /// The drone and the Keys through their slots: (drone, keys), each stereo.
    #[inline]
    pub fn tick_lanes(&mut self, drone: [f64; 2], keys: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let (mut d, mut k) = (drone, keys);
        for s in self.slots.iter_mut() {
            if !s.audible() || s.input == IN_MIX {
                continue;
            }
            let n = s.advance(self.inv_rate);
            let [a, b] = &mut s.st;
            match s.input {
                IN_DRONE => d = run(s.kind, a, &n, d, self.rate),
                IN_KEYS => k = run(s.kind, a, &n, k, self.rate),
                _ => {
                    d = run(s.kind, a, &n, d, self.rate);
                    k = run(s.kind, b, &n, k, self.rate);
                }
            }
        }
        (d, k)
    }

    /// The whole mix through the Mix slots.
    #[inline]
    pub fn tick_mix(&mut self, l: f64, r: f64) -> (f64, f64) {
        let mut x = [l, r];
        for s in self.slots.iter_mut() {
            if s.audible() && s.input == IN_MIX {
                let n = s.advance(self.inv_rate);
                x = run(s.kind, &mut s.st[0], &n, x, self.rate);
            }
        }
        (x[0], x[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank_with(kind: u8, input: u8, rate: f64) -> FxBank {
        let mut b = FxBank::new(rate);
        let mut p = FxParams::default();
        p.slots[0] = SlotParams {
            kind,
            on: true,
            input,
            v: [0.0; MAX_PARAMS],
        };
        for (j, q) in FX_KINDS[kind as usize].params.iter().enumerate() {
            p.slots[0].v[j] = q.default;
        }
        b.set(&p);
        b
    }

    /// Both inputs through the bank, as the engine does.
    fn tick(b: &mut FxBank, d: f64, k: f64) -> (f64, f64) {
        let (dd, kk) = if b.active_lanes() {
            b.tick_lanes([d, d], [k, k])
        } else {
            ([d, d], [k, k])
        };
        let (l, r) = (dd[0] + kk[0], dd[1] + kk[1]);
        if b.active_mix() {
            b.tick_mix(l, r)
        } else {
            (l, r)
        }
    }

    #[test]
    fn normalize_cleans_and_keeps() {
        let v = json!({"slots": [
            {"type": "chorus", "rate": 99, "depth": "x", "on": false, "in": "keys"},
            {"type": "no such effect", "rate": 1},
            {"type": "tape", "in": "nowhere"}
        ]});
        let n = normalize(&v);
        assert_eq!(n["slots"].as_array().unwrap().len(), FX_SLOTS);
        assert_eq!(n["slots"][0]["rate"], json!(5.0));
        assert_eq!(n["slots"][0]["depth"], json!(0.5));
        assert_eq!(n["slots"][0]["on"], json!(false));
        assert_eq!(n["slots"][0]["in"], json!("keys"));
        assert_eq!(n["slots"][1], default_slot(0));
        assert_eq!(n["slots"][2]["time"], json!(0.45));
        assert_eq!(n["slots"][2]["in"], json!("both"));
        let p = FxParams::from_value(&n);
        assert!(p.any());
        assert_eq!((p.slots[0].input, p.slots[2].kind), (IN_KEYS, TAPE));
    }

    #[test]
    fn an_empty_bank_is_out_of_the_path() {
        let mut b = FxBank::new(48000.0);
        b.set(&FxParams::default());
        assert!(!b.active_lanes() && !b.active_mix());
    }

    #[test]
    fn every_effect_on_every_input_stays_finite_and_bounded() {
        let rate = 48000.0;
        for kind in 1..FX_KINDS.len() as u8 {
            for input in 0..4 {
                let mut b = bank_with(kind, input, rate);
                let mut peak: f64 = 0.0;
                for n in 0..rate as usize {
                    let s = 0.5 * (TAU * 220.0 * n as f64 / rate).sin();
                    let (l, r) = tick(&mut b, s, -0.5 * s);
                    assert!(l.is_finite() && r.is_finite());
                    peak = peak.max(l.abs()).max(r.abs());
                }
                assert!(peak < 2.5, "{} on {input}: {peak}", FX_KINDS[kind as usize].name);
                assert!(peak > 0.05, "{} on {input}: silent", FX_KINDS[kind as usize].name);
            }
        }
    }

    #[test]
    fn a_slot_on_the_drone_leaves_the_keys_alone() {
        let rate = 48000.0;
        let mut b = bank_with(TREMOLO, IN_DRONE, rate);
        for n in 0..rate as usize {
            let (d, k) = b.tick_lanes([0.0, 0.0], [0.3, 0.3]);
            assert_eq!(k, [0.3, 0.3], "sample {n}");
            assert_eq!(d, [0.0, 0.0]);
        }
    }

    #[test]
    fn the_tape_echoes_after_its_time() {
        let rate = 48000.0;
        let mut b = bank_with(TAPE, IN_MIX, rate);
        let mut out = Vec::new();
        for n in 0..(rate as usize) {
            let x = if n == 0 { 1.0 } else { 0.0 };
            out.push(tick(&mut b, x, 0.0).0);
        }
        // The echo arrives about 0.45 s later (give or take the wow), not before.
        let before = out[100..20000].iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let around = out[20000..23500].iter().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!(before < 1e-6, "{before}");
        assert!(around > 1e-3, "{around}");
    }

    #[test]
    fn switching_off_fades_and_leaves_the_path() {
        let rate = 48000.0;
        let mut b = bank_with(CHORUS, IN_BOTH, rate);
        for _ in 0..1000 {
            tick(&mut b, 0.1, 0.1);
        }
        let mut p = FxParams::default();
        p.slots[0] = SlotParams {
            kind: CHORUS,
            on: false,
            input: IN_BOTH,
            v: [0.6, 0.5, 0.8, 0.5, 0.0],
        };
        b.set(&p);
        assert!(b.active_lanes(), "still fading");
        for _ in 0..rate as usize {
            tick(&mut b, 0.1, 0.1);
        }
        assert!(!b.active_lanes());
    }
}
