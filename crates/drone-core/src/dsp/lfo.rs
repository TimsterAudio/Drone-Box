//! A low-frequency oscillator with Web Audio's OscillatorNode shapes, swinging -1..1.

#[derive(Clone, Copy, Default)]
pub struct Lfo {
    phase: f64,
}

impl Lfo {
    /// One sample at `hz`; `shape` 0 sine, 1 triangle, 2 square, 3 saw (the order of `LFO_SHAPES`).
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
        _ => {
            if p < 0.5 {
                2.0 * p
            } else {
                2.0 * p - 2.0
            }
        }
    }
}
