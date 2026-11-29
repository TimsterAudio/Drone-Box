//! A low-frequency oscillator with Web Audio's OscillatorNode shapes, swinging -1..1.

#[derive(Clone, Copy, Default)]
pub struct Lfo {
    phase: f64,
}

impl Lfo {
    /// One sample at `hz`; `shape` 0 sine, 1 triangle, 2 square, 3 saw (the order of `LFO_SHAPES`).
    #[inline]
    pub fn tick(&mut self, shape: u8, hz: f64, inv_rate: f64) -> f64 {
        let p = self.phase;
        let y = match shape {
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
        };
        self.phase += hz * inv_rate;
        self.phase -= self.phase.floor();
        y
    }
}
