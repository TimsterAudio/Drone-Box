//! A low-frequency oscillator with Web Audio's OscillatorNode shapes, swinging -1..1, and the native
//! app's own Pump.

#[derive(Clone, Copy, Default)]
pub struct Lfo {
    phase: f64,
}

impl Lfo {
    /// One sample at `hz`; `shape` 0 sine, 1 triangle, 2 square, 3 saw, 4 pump (the order of `LFO_SHAPES`).
    #[inline]
    pub fn tick(&mut self, shape: u8, hz: f64, inv_rate: f64) -> f64 {
        let y = shape_at(shape, self.phase);
        self.phase += hz * inv_rate;
        self.phase -= self.phase.floor();
        y
    }

    /// Jump to `phase` (0..1) and read the shape there: a tempo-synced LFO takes its phase from the
    /// Transport. Ticking on afterwards carries on from here.
    #[inline]
    pub fn at(&mut self, shape: u8, phase: f64) -> f64 {
        self.phase = phase - phase.floor();
        shape_at(shape, self.phase)
    }
}

/// The shape's value at phase `p` (0..1).
#[inline]
fn shape_at(shape: u8, p: f64) -> f64 {
    match shape {
        0 => (2.0 * std::f64::consts::PI * p).sin(),
        1 => {
            if p < 0.25 {
                4.0 * p
            } else if p < 0.75 {
                2.0 - 4.0 * p
            } else {
                4.0 * p - 4.0
            }
        }
        2 => {
            if p < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        PUMP => pump(p),
        _ => {
            if p < 0.5 {
                2.0 * p
            } else {
                2.0 * p - 2.0
            }
        }
    }
}

/// The Pump's place in `LFO_SHAPES`.
pub const PUMP: u8 = 4;
/// How much of the Pump's cycle the duck takes (on a synced quarter note at 124 BPM, about 10 ms).
const DUCK: f64 = 0.02;
/// The recovery's time constant, in cycles: like a sidechained compressor letting go.
const RELEASE: f64 = 0.25;

/// A sidechain pump: from the top (+1) it ducks to -1 over the first `DUCK` of the cycle, then
/// swells back to +1, quickly at first and then easing in, by the cycle's end. It has no jump
/// anywhere, so it never clicks, and its duck starts on phase 0 (the beat, when synced).
#[inline]
fn pump(p: f64) -> f64 {
    if p < DUCK {
        (std::f64::consts::PI * p / DUCK).cos()
    } else {
        let end = (-1.0 / RELEASE).exp();
        let q = (p - DUCK) / (1.0 - DUCK);
        let e = ((-q / RELEASE).exp() - end) / (1.0 - end);
        1.0 - 2.0 * e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pump_ducks_on_the_beat_and_swells_back_without_a_jump() {
        assert!((pump(0.0) - 1.0).abs() < 1e-12, "starts at the top");
        assert!((pump(DUCK) + 1.0).abs() < 1e-12, "the bottom of the duck");
        assert!(
            (pump(1.0 - 1e-12) - 1.0).abs() < 1e-9,
            "back at the top by the cycle's end"
        );
        // Continuous all the way round: no step bigger than the steepest slope allows.
        let n = 100_000;
        let mut prev = pump(0.0);
        for i in 1..=n {
            let y = shape_at(PUMP, i as f64 / n as f64);
            assert!((y - prev).abs() < 2e-3, "jump at {i}: {prev} -> {y}");
            prev = y;
        }
        // Down through the duck, then only up.
        for i in 1..1000 {
            let (a, b) = (i as f64 / 1000.0, (i + 1) as f64 / 1000.0);
            if a >= DUCK {
                assert!(shape_at(PUMP, b) >= shape_at(PUMP, a));
            }
        }
        // Faster than the saw: halfway back up within a quarter of the cycle.
        assert!(pump(0.25) > 0.0);
    }
}
