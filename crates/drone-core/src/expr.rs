//! Expression-plate offsets: what the plates add on top of the panel's settings (the browser's
//! `setExpr`). The panel works out each plate's offsets; the engine glides each one with its own time
//! constant, so the panel's values (and knob moves) are untouched and letting go returns to them.

use crate::patch::NUM_OSC;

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
