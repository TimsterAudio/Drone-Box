//! The Keys: a 1–4 voice synth played over the drone (the browser's Keys voices).
//!
//! ```text
//! osc → drive (pre gain, tanh shaper, post gain) → biquad / ladder (crossfaded) → pressure → envelope → pan ─┐
//!                                                                         Keys LFO: pitch, filter, tremolo ─┴ keys out
//! ```
//!
//! Notes are identified by the panel's ids. A new note takes a free voice, or steals the oldest one (gliding
//! from where it was); the panel decides which notes come back when a voice frees up, as the browser does.
//! The Keys share the delay and reverb, but not the drone's filter or swell, so they sound with the drone
//! stopped.

use crate::dsp::biquad::{Biquad, Coefs, Kind};
use crate::dsp::ladder::{self, Ladder};
use crate::dsp::lfo::Lfo;
use crate::dsp::osc::Osc;
use crate::dsp::smooth::Smooth;
use crate::dsp::wavetable::Wavetables;
use crate::dsp::{cents, pan_gains};
use crate::patch::{index_of, LFO_SHAPES, WAVES};
use serde_json::Value;

pub const MAX_VOICES: usize = 4;
/// The Keys filters, in the order of [`KeysParams::filter`].
pub const KEYS_FILTERS: [(&str, &str); 4] = [
    ("lowpass", "LPF"),
    ("bandpass", "BPF"),
    ("highpass", "HPF"),
    ("ladder", "Ladder"),
];
pub const PRESSURE: [(&str, &str); 3] = [("level", "Level"), ("tone", "Tone"), ("both", "Both")];
const FILTER_LADDER: u8 = 3;
const PRESSURE_LEVEL: u8 = 0;
const PRESSURE_TONE: u8 = 1;
const COEF_EVERY: u32 = 16;

/// The Keys settings the engine uses (octave, scale and tuning only change the pitches the panel sends).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeysParams {
    pub wave: u8,
    pub glide: f64,
    /// LFO to pitch, 0..1 (up to ±50 cents).
    pub vibrato: f64,
    /// Cutoff, 0..1.
    pub tone: f64,
    pub attack: f64,
    pub release: f64,
    pub level: f64,
    pub pan: f64,
    pub pressure: u8,
    pub voices: u8,
    pub filter: u8,
    pub reso: f64,
    pub drive: f64,
    pub lfo_shape: u8,
    pub lfo_rate: f64,
    pub lfo_filter: f64,
    pub lfo_level: f64,
}

impl Default for KeysParams {
    fn default() -> Self {
        KeysParams::from_value(&Value::Null)
    }
}

impl KeysParams {
    /// From a patch's `keys` (already checked by `normalize`); anything missing gets the default.
    pub fn from_value(k: &Value) -> KeysParams {
        let n = |key: &str, or: f64| k.get(key).and_then(Value::as_f64).unwrap_or(or);
        let s = |key: &str| k.get(key).and_then(Value::as_str).unwrap_or("");
        let pick = |list: &[(&str, &str)], key: &str, or: usize| index_of(list, s(key)).unwrap_or(or) as u8;
        KeysParams {
            wave: pick(&WAVES, "wave", 1),
            glide: n("glide", 0.15),
            vibrato: n("vibrato", 0.1),
            tone: n("tone", 0.6),
            attack: n("attack", 0.05),
            release: n("release", 1.5),
            level: n("level", 0.6),
            pan: n("pan", 0.0),
            pressure: pick(&PRESSURE, "pressure", 2),
            voices: n("voices", 4.0).round().clamp(1.0, MAX_VOICES as f64) as u8,
            filter: pick(&KEYS_FILTERS, "filter", 0),
            reso: n("reso", 0.7),
            drive: n("drive", 0.0),
            lfo_shape: pick(&LFO_SHAPES, "lfoShape", 0),
            lfo_rate: n("lfoRate", 5.5),
            lfo_filter: n("lfoFilter", 0.0),
            lfo_level: n("lfoLevel", 0.0),
        }
    }

    /// Pressure → level.
    fn press(&self, p: f64) -> f64 {
        if self.pressure == PRESSURE_TONE {
            1.0
        } else {
            0.25 + 0.75 * p
        }
    }

    /// Pressure → cutoff in Hz (150 Hz .. 19 kHz).
    pub fn cutoff(&self, p: f64) -> f64 {
        let b = if self.pressure == PRESSURE_LEVEL {
            self.tone
        } else {
            self.tone * 0.55 + p * 0.45
        };
        cutoff_hz(b)
    }

    fn glide_tc(&self) -> f64 {
        (self.glide / 3.0).max(0.003)
    }
}

/// The Keys cutoff, 0..1 → Hz.
pub fn cutoff_hz(b: f64) -> f64 {
    (150.0 * 2f64.powf(7.0 * b)).min(20000.0)
}

#[derive(Clone, Copy)]
struct Voice {
    osc: Osc,
    id: Option<u32>,
    started: u64,
    /// The sample its release ends (it then switches off).
    end_at: u64,
    p: f64,
    freq: Smooth,
    press: Smooth,
    vca: Smooth,
    cut: Smooth,
    bq: Biquad,
    coefs: Coefs,
    ladder: Ladder,
    ld_g: f64,
}

pub struct Keys {
    rate: f64,
    k: KeysParams,
    voices: [Voice; MAX_VOICES],
    lfo: Lfo,
    lfo_rate: Smooth,
    vib: Smooth,
    lfo_filt: Smooth,
    lfo_amp: Smooth,
    out_base: Smooth,
    pre: Smooth,
    post: Smooth,
    reso: Smooth,
    ld_res: Smooth,
    ld_drive: Smooth,
    bq_out: Smooth,
    ld_out: Smooth,
    pan: Smooth,
    coef_count: u32,
}

impl Keys {
    pub fn new(rate: f64) -> Self {
        // Web Audio's defaults, which the first settings glide from.
        let voice = Voice {
            osc: Osc::default(),
            id: None,
            started: 0,
            end_at: 0,
            p: 0.0,
            freq: Smooth::new(110.0),
            press: Smooth::new(0.0),
            vca: Smooth::new(0.0),
            cut: Smooth::new(350.0),
            bq: Biquad::default(),
            coefs: Coefs::new(Kind::Lowpass, 350.0, 1.0, rate),
            ladder: Ladder::default(),
            ld_g: ladder::coef(1000.0, rate),
        };
        Keys {
            rate,
            k: KeysParams::default(),
            voices: [voice; MAX_VOICES],
            lfo: Lfo::default(),
            lfo_rate: Smooth::new(5.5),
            vib: Smooth::new(0.0),
            lfo_filt: Smooth::new(0.0),
            lfo_amp: Smooth::new(0.0),
            out_base: Smooth::new(1.0),
            pre: Smooth::new(0.075),
            post: Smooth::new(1.0),
            reso: Smooth::new(1.0),
            ld_res: Smooth::new(0.0),
            ld_drive: Smooth::new(0.0),
            bq_out: Smooth::new(1.0),
            ld_out: Smooth::new(0.0),
            pan: Smooth::new(0.0),
            coef_count: 0,
        }
    }

    /// Random start phases (the drone's do the same); tests start them at 0.
    pub fn set_phases(&mut self, mut ph: impl FnMut() -> f64) {
        for v in self.voices.iter_mut() {
            v.osc.phase = ph();
        }
    }

    /// The ids of the notes that have a voice (for the panel's glow and its waiting notes).
    pub fn voice_ids(&self) -> [Option<u32>; MAX_VOICES] {
        self.voices.map(|v| v.id)
    }

    /// True while a note is held or still releasing.
    pub fn busy(&self, now: u64) -> bool {
        self.voices.iter().any(|v| v.id.is_some() || now < v.end_at)
    }

    /// New settings (the browser's `applyKeys`).
    pub fn set_params(&mut self, k: &KeysParams, now: u64) {
        self.k = *k;
        let r = self.rate;
        let ladder = k.filter == FILTER_LADDER;
        let g = 0.075 + k.drive * 1.2; // drive: 0.3 .. 5.1 into tanh(4x)
        let pre = if ladder { 0.075 } else { g };
        self.lfo_rate.set(k.lfo_rate, 0.05, r);
        self.vib.set(k.vibrato * 50.0, 0.05, r); // pitch: up to ±50 cents
        self.lfo_filt.set(k.lfo_filter * 2400.0, 0.05, r); // filter: up to ±2 octaves
        self.out_base.set(1.0 - k.lfo_level / 2.0, 0.05, r); // tremolo swings 1 - depth .. 1
        self.lfo_amp.set(k.lfo_level / 2.0, 0.05, r);
        self.pan.set(k.pan, 0.05, r);
        self.reso.set(k.reso, 0.04, r);
        self.pre.set(pre, 0.04, r);
        self.post.set(1.0 / (4.0 * pre).tanh(), 0.04, r);
        self.ld_res.set(ladder::q_to_res(k.reso), 0.04, r);
        self.ld_drive.set(k.drive, 0.04, r);
        self.bq_out.set(if ladder { 0.0 } else { 1.0 }, 0.03, r);
        self.ld_out.set(if ladder { 1.0 } else { 0.0 }, 0.03, r);
        for i in 0..MAX_VOICES {
            let Some(id) = self.voices[i].id else { continue };
            if i >= k.voices as usize {
                self.off(id, now); // fewer voices: let the extra ones go
            } else {
                let v = &mut self.voices[i];
                v.vca.set(k.level * 0.3, 0.05, r);
                v.press.set(k.press(v.p), 0.03, r);
                v.cut.set(k.cutoff(v.p), 0.03, r);
            }
        }
    }

    /// Start (or re-press) a note at `hz` with pressure `p`. A free voice starts at the new pitch; a stolen
    /// one glides from where it was.
    pub fn on(&mut self, id: u32, hz: f64, p: f64, now: u64) {
        let (k, r) = (self.k, self.rate);
        let i = match self.voices.iter().position(|v| v.id == Some(id)) {
            Some(i) => {
                self.voices[i].freq.set(hz, k.glide_tc(), r);
                i
            }
            None => {
                let n = (k.voices as usize).clamp(1, MAX_VOICES);
                let i = (0..n)
                    .find(|&i| self.voices[i].id.is_none())
                    .unwrap_or_else(|| (0..n).min_by_key(|&i| self.voices[i].started).unwrap_or(0));
                let v = &mut self.voices[i];
                let silent = v.id.is_none() && v.vca.v < 0.002;
                v.id = Some(id);
                v.started = now;
                if silent {
                    v.freq.jump(hz);
                } else {
                    v.freq.set(hz, k.glide_tc(), r);
                }
                i
            }
        };
        let v = &mut self.voices[i];
        v.p = p;
        v.press.jump(k.press(p));
        v.cut.jump(k.cutoff(p));
        v.vca.set(k.level * 0.3, (k.attack / 4.0).max(0.003), r);
    }

    /// Slide a held note: a new pitch (gliding) and/or a new pressure.
    pub fn moved(&mut self, id: u32, hz: Option<f64>, p: f64) {
        let (k, r) = (self.k, self.rate);
        let Some(v) = self.voices.iter_mut().find(|v| v.id == Some(id)) else {
            return;
        };
        if let Some(hz) = hz {
            v.freq.set(hz, k.glide_tc(), r);
        }
        v.p = p;
        v.press.set(k.press(p), 0.03, r);
        v.cut.set(k.cutoff(p), 0.03, r);
    }

    /// Let a note go: it fades over the release, then its voice switches off.
    pub fn off(&mut self, id: u32, now: u64) {
        let (k, r) = (self.k, self.rate);
        let Some(v) = self.voices.iter_mut().find(|v| v.id == Some(id)) else {
            return;
        };
        v.id = None;
        v.vca.set(0.0, (k.release / 4.0).max(0.005), r);
        v.end_at = now + ((k.release * 2.5).max(0.05) * r) as u64;
    }

    pub fn all_off(&mut self, now: u64) {
        for i in 0..MAX_VOICES {
            if let Some(id) = self.voices[i].id {
                self.off(id, now);
            }
        }
    }

    /// One stereo sample.
    #[inline]
    pub fn tick(&mut self, tables: &Wavetables, now: u64) -> (f64, f64) {
        let k = self.k;
        let inv = 1.0 / self.rate;
        let lfo = self.lfo.tick(k.lfo_shape, self.lfo_rate.step(), inv);
        let vib = lfo * self.vib.step();
        let fcents = lfo * self.lfo_filt.step();
        let gain = self.out_base.step() + lfo * self.lfo_amp.step();
        let (pre, post) = (self.pre.step(), self.post.step());
        let reso = self.reso.step();
        let (res, drive) = (self.ld_res.step(), self.ld_drive.step());
        let (bo, lo) = (self.bq_out.step(), self.ld_out.step());
        let pan = self.pan.step();
        let update = self.coef_count == 0;
        self.coef_count = (self.coef_count + 1) % COEF_EVERY;
        let kind = match k.filter {
            1 => Kind::Bandpass,
            2 => Kind::Highpass,
            _ => Kind::Lowpass, // the ladder's biquad twin stays a low-pass
        };
        let mut out = 0.0;
        for v in self.voices.iter_mut() {
            if v.id.is_none() && now >= v.end_at {
                continue;
            }
            let hz = v.freq.step() * cents(vib);
            let x = v.osc.tick(tables, k.wave as usize, hz, 0.0, 0.0, 0.0, inv);
            // The drive stage: Web Audio's waveshaper with a tanh(4x) curve over ±1.
            let x = (4.0 * (x * pre).clamp(-1.0, 1.0)).tanh() * post;
            let cut = v.cut.step();
            if update {
                let f = cut * cents(fcents);
                v.coefs = Coefs::new(kind, f, reso, self.rate);
                v.ld_g = ladder::coef(f, self.rate);
            }
            let mut y = 0.0;
            if bo > 1e-6 {
                y += v.bq.tick(&v.coefs, x) * bo;
            }
            if lo > 1e-6 {
                y += v.ladder.tick(x, v.ld_g, res, drive) * lo;
            }
            out += y * v.press.step() * v.vca.step();
        }
        let (gl, gr) = pan_gains(pan);
        (out * gl * gain, out * gr * gain)
    }
}
