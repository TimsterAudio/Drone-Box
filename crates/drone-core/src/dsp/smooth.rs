//! Web Audio's `setTargetAtTime`: a value that glides towards its target with a time constant. Every
//! continuous parameter goes through one, so nothing clicks.

#[derive(Clone, Copy, Debug)]
pub struct Smooth {
    pub v: f64,
    pub target: f64,
    coef: f64,
}

impl Default for Smooth {
    /// At rest at 0.
    fn default() -> Self {
        Smooth::new(0.0)
    }
}

impl Smooth {
    pub fn new(v: f64) -> Self {
        Smooth {
            v,
            target: v,
            coef: 1.0,
        }
    }

    /// Glide to `target` with time constant `tc` seconds (63% of the way after `tc`).
    pub fn set(&mut self, target: f64, tc: f64, rate: f64) {
        self.target = target;
        self.coef = 1.0 - (-1.0 / (tc.max(1e-5) * rate)).exp();
    }

    /// Jump straight to `v`.
    pub fn jump(&mut self, v: f64) {
        self.v = v;
        self.target = v;
    }

    #[inline]
    pub fn step(&mut self) -> f64 {
        self.v += (self.target - self.v) * self.coef;
        self.v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_63_percent_after_one_time_constant() {
        let mut s = Smooth::new(0.0);
        s.set(1.0, 0.1, 48000.0);
        for _ in 0..4800 {
            s.step();
        }
        assert!((s.v - (1.0 - (-1f64).exp())).abs() < 1e-3);
    }
}
