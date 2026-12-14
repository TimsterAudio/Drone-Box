//! Expression-plate offsets: what the plates add on top of the panel's settings (the browser's
//! `setExpr`). The panel works out each plate's offsets; the engine glides each one with its own time
//! constant, so the panel's values (and knob moves) are untouched and letting go returns to them.

use crate::engine::Params;
use crate::patch::{Patch, NUM_OSC};

/// Per oscillator: level, fold, FM, detune (cents), pan, drift (cents; not glided).
pub const LEVEL: usize = 0;
pub const FOLD: usize = 1;
pub const FM: usize = 2;
pub const DET: usize = 3;
pub const PAN: usize = 4;
pub const DRIFT: usize = 5;
const PER_OSC: usize = 6;
/// Filter: cutoff (cents), biquad Q, ladder resonance.
pub const F_CUT: usize = NUM_OSC * PER_OSC;
pub const F_RES: usize = F_CUT + 1;
pub const F_LRES: usize = F_CUT + 2;
/// Space: delay send, reverb send, dry level, delay feedback.
pub const SP_DLY: usize = F_CUT + 3;
pub const SP_REV: usize = F_CUT + 4;
pub const SP_DRY: usize = F_CUT + 5;
pub const SP_FB: usize = F_CUT + 6;
pub const N: usize = F_CUT + 7;

/// The index of an oscillator's offset.
pub const fn osc(i: usize, field: usize) -> usize {
    i * PER_OSC + field
}

/// The index for one of the browser's `setExpr` keys ("o2.fold", "f.cut", "sp.dly" ...).
pub fn key_index(key: &str) -> Option<usize> {
    if let Some(rest) = key.strip_prefix('o') {
        let (i, f) = rest.split_once('.')?;
        let i: usize = i.parse().ok().filter(|&i| i < NUM_OSC)?;
        let field = match f {
            "level" => LEVEL,
            "fold" => FOLD,
            "fm" => FM,
            "det" => DET,
            "pan" => PAN,
            "drift" => DRIFT,
            _ => return None,
        };
        return Some(osc(i, field));
    }
    Some(match key {
        "f.cut" => F_CUT,
        "f.res" => F_RES,
        "f.lres" => F_LRES,
        "sp.dly" => SP_DLY,
        "sp.rev" => SP_REV,
        "sp.dry" => SP_DRY,
        "sp.fb" => SP_FB,
        _ => return None,
    })
}

/// The plates: one per oscillator, then Filter, Space and Bloom.
pub const PLATES: usize = NUM_OSC + 3;
pub const FILTER_PLATE: usize = NUM_OSC;
pub const SPACE_PLATE: usize = NUM_OSC + 1;
pub const BLOOM_PLATE: usize = NUM_OSC + 2;

/// What an axis of a plate can play: (id, name).
pub type Choices = &'static [(&'static str, &'static str)];
pub const OSC_Y: Choices = &[
    ("fold", "Fold"),
    ("fm", "FM"),
    ("level", "Swell"),
    ("det", "Detune"),
    ("drift", "Drift"),
];
pub const OSC_X: Choices = &[("bend", "Bend"), ("pan", "Pan"), ("det", "Detune"), ("off", "Off")];

/// What a plate's height and sideways can play.
pub fn plate_axes(i: usize) -> (Choices, Choices) {
    match i {
        i if i < NUM_OSC => (OSC_Y, OSC_X),
        FILTER_PLATE => (&[("cut", "Cutoff")], &[("res", "Reso"), ("off", "Off")]),
        SPACE_PLATE => (&[("throw", "Throw")], &[("bal", "Dly / Rev"), ("off", "Off")]),
        _ => (&[("bloom", "Bloom")], &[("bend", "Bend"), ("off", "Off")]),
    }
}

/// A plate's short name ("Osc 1", "Filter").
pub fn plate_name(i: usize) -> String {
    match i {
        i if i < NUM_OSC => format!("Osc {}", i + 1),
        FILTER_PLATE => "Filter".into(),
        SPACE_PLATE => "Space".into(),
        _ => "Bloom".into(),
    }
}

/// What a plate's axis plays (`y`: height), as the patch's `expr` sets it (the first choice if it isn't
/// one of them).
pub fn plate_axis(p: &Patch, i: usize, y: bool) -> &'static str {
    let (ys, xs) = plate_axes(i);
    let opts = if y { ys } else { xs };
    let cur = p.expr["plates"][i][if y { "y" } else { "x" }].as_str().unwrap_or("");
    opts.iter().find(|o| o.0 == cur).map_or(opts[0].0, |o| o.0)
}

/// The plates' settings, as plain numbers for the engine (it works out sequenced plates itself).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExprCfg {
    /// Each plate's height and sideways choice: an index into `plate_axes`.
    pub y: [u8; PLATES],
    pub x: [u8; PLATES],
    /// Pressing an oscillator's plate brings it in.
    pub swell: bool,
    pub attack: f64,
    pub ret: f64,
}

impl Default for ExprCfg {
    fn default() -> Self {
        ExprCfg {
            y: [0; PLATES],
            x: [0; PLATES],
            swell: true,
            attack: 0.3,
            ret: 1.5,
        }
    }
}

impl ExprCfg {
    pub fn from_patch(p: &Patch) -> ExprCfg {
        let mut c = ExprCfg::default();
        for i in 0..PLATES {
            let (ys, xs) = plate_axes(i);
            let at = |opts: Choices, id: &str| opts.iter().position(|o| o.0 == id).unwrap_or(0) as u8;
            c.y[i] = at(ys, plate_axis(p, i, true));
            c.x[i] = at(xs, plate_axis(p, i, false));
        }
        let e = &p.expr;
        c.swell = e["swell"].as_bool().unwrap_or(true);
        c.attack = e["attack"].as_f64().filter(|v| v.is_finite()).unwrap_or(0.3);
        c.ret = e["ret"].as_f64().filter(|v| v.is_finite()).unwrap_or(1.5);
        c
    }
    fn y_axis(&self, i: usize) -> &'static str {
        let ys = plate_axes(i).0;
        ys[(self.y[i] as usize).min(ys.len() - 1)].0
    }
    fn x_axis(&self, i: usize) -> &'static str {
        let xs = plate_axes(i).1;
        xs[(self.x[i] as usize).min(xs.len() - 1)].0
    }
}

/// Where a plate is held: pressed or not, height 0..1, sideways -1..1.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct PlatePos {
    pub on: bool,
    pub y: f64,
    pub x: f64,
}

/// One plate's offsets at height `y` and sideways `x`, each passed to `out` as (offset index, value).
/// `audible`: oscillator `i` sounds (its mute and the solos). Never allocates.
pub fn contrib(p: &Params, audible: impl Fn(usize) -> bool, i: usize, y: f64, x: f64, mut out: impl FnMut(usize, f64)) {
    let c = &p.expr;
    let (py, px) = (c.y_axis(i), c.x_axis(i));
    let open_cents = |f: f64| (1200.0 * (18000.0 / f.max(20.0)).log2()).max(0.0);
    if i < NUM_OSC {
        let o = &p.oscs[i];
        let base = if audible(i) { o.level } else { 0.0 };
        let at = |f: usize| osc(i, f);
        if py == "level" {
            out(at(LEVEL), (1.0 - base) * y);
        } else if c.swell {
            out(at(LEVEL), (0.8 - base).max(0.0)); // pressing brings the oscillator in
        }
        match py {
            "fold" => out(at(FOLD), (1.0 - o.fold) * y),
            "fm" => {
                let f = o.fm + (1.0 - o.fm) * y;
                out(at(FM), (f * f - o.fm * o.fm) * 4.0);
            }
            "det" => out(at(DET), y * 25.0),
            "drift" => out(at(DRIFT), y * 20.0),
            _ => {}
        }
        match px {
            "bend" => out(at(DET), x * 50.0),
            "det" => out(at(DET), x * 25.0),
            "pan" => out(at(PAN), x),
            _ => {}
        }
    } else if i == FILTER_PLATE {
        out(F_CUT, y * open_cents(p.cutoff));
        if px == "res" {
            out(F_RES, x * 6.0);
            out(F_LRES, x * 0.4);
        }
    } else if i == SPACE_PLATE {
        // Space: a dub-style throw. The dry drone ducks while the sends rise past the panel's maximum and
        // the delay feedback climbs, so the sound moves into the space; let go and it rings out.
        let bal = if px == "bal" { x } else { 0.0 };
        let fd = if bal < 0.0 { 1.0 + bal } else { 1.0 };
        let fr = if bal > 0.0 { 1.0 - bal } else { 1.0 };
        out(SP_DRY, -0.6 * y);
        out(SP_DLY, y * (1.3 - p.delay_mix).max(0.0) * fd);
        out(SP_FB, y * (0.85 - p.feedback).max(0.0) * fd);
        out(SP_REV, y * (1.6 - p.reverb_mix).max(0.0) * fr);
    } else {
        // Bloom: fold, filter and reverb together.
        for (j, o) in p.oscs.iter().enumerate() {
            out(osc(j, FOLD), 0.5 * y * (1.0 - o.fold));
        }
        out(F_CUT, 0.6 * y * open_cents(p.cutoff));
        out(SP_REV, 0.5 * y * (1.0 - p.reverb_mix));
        if px == "bend" {
            for j in 0..NUM_OSC {
                out(osc(j, DET), x * 30.0);
            }
        }
    }
}

/// Turns plate positions into offsets the way the panel does: a plate rises with the Attack time just
/// after it's pressed, then follows the hand closely; a released plate's offsets return over the Return
/// time. The panel runs one for your hands, the engine one for the sequencer's.
#[derive(Clone, Copy, Debug)]
pub struct PlateMixer {
    /// When each plate was pressed (seconds), while it's pressed.
    t0: [Option<f64>; PLATES],
    /// Offsets that have been played: they return to 0 over the Return time.
    pub used: [bool; N],
}

impl Default for PlateMixer {
    fn default() -> Self {
        PlateMixer {
            t0: [None; PLATES],
            used: [false; N],
        }
    }
}

impl PlateMixer {
    /// The offsets for these plates at time `now` (seconds). `set[k]`: offset k is being played.
    pub fn mix(
        &mut self,
        p: &Params,
        audible: impl Fn(usize) -> bool + Copy,
        plates: &[PlatePos; PLATES],
        now: f64,
    ) -> (ExprVals, [bool; N]) {
        let (attack, ret) = (p.expr.attack, p.expr.ret);
        let mut vals = ExprVals::default();
        let mut set = [false; N];
        for (i, st) in plates.iter().enumerate() {
            if !st.on {
                self.t0[i] = None;
                continue;
            }
            let t0 = *self.t0[i].get_or_insert(now);
            let tc = if now - t0 < attack {
                (attack / 4.0).max(0.01)
            } else {
                0.03
            } as f32;
            let used = &mut self.used;
            contrib(p, audible, i, st.y, st.x, |k, v| {
                used[k] = true;
                if !set[k] {
                    set[k] = true;
                    vals.v[k] = 0.0;
                    vals.tc[k] = tc;
                }
                vals.v[k] += v as f32;
                vals.tc[k] = vals.tc[k].min(tc);
            });
        }
        for ((tc, set), used) in vals.tc.iter_mut().zip(set).zip(self.used) {
            if !set && used {
                *tc = (ret / 4.0).max(0.01) as f32;
            }
        }
        (vals, set)
    }

    /// Whether a plate is still inside its Attack time (its offsets' time constant changes when that ends).
    pub fn rising(&self, attack: f64, now: f64) -> bool {
        self.t0.iter().flatten().any(|t0| now - t0 < attack)
    }

    pub fn reset(&mut self) {
        *self = PlateMixer::default();
    }
}

/// Every offset's value and time constant (seconds), sent to the engine as one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExprVals {
    pub v: [f32; N],
    pub tc: [f32; N],
}

impl Default for ExprVals {
    fn default() -> Self {
        ExprVals {
            v: [0.0; N],
            tc: [0.3; N],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(key_index("o0.level"), Some(0));
        assert_eq!(key_index("o5.drift"), Some(35));
        assert_eq!(key_index("f.cut"), Some(36));
        assert_eq!(key_index("sp.fb"), Some(N - 1));
        assert_eq!(key_index("o6.fold"), None);
        assert_eq!(key_index("o1.nope"), None);
    }
}
