//! Noise (the browser's `DbNoise`): white, pink (Paul Kellet's filter) or brown (a leaky integrator).

use super::rng::Rng;

#[derive(Clone, Copy)]
pub struct Noise {
    b: [f64; 7],
    brown: f64,
    rng: Rng,
}

impl Noise {
    pub fn new(seed: u64) -> Self {
        Noise {
            b: [0.0; 7],
            brown: 0.0,
            rng: Rng::new(seed),
        }
    }

    /// One sample; `color` 0 white, 1 pink, 2 brown.
    #[inline]
    pub fn tick(&mut self, color: u8) -> f64 {
        let w = self.rng.unit() * 2.0 - 1.0;
        let b = &mut self.b;
        match color {
            0 => w * 0.5,
            1 => {
                b[0] = 0.99886 * b[0] + w * 0.0555179;
                b[1] = 0.99332 * b[1] + w * 0.0750759;
                b[2] = 0.96900 * b[2] + w * 0.1538520;
                b[3] = 0.86650 * b[3] + w * 0.3104856;
                b[4] = 0.55000 * b[4] + w * 0.5329522;
                b[5] = -0.7616 * b[5] - w * 0.0168980;
                let out = (b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362) * 0.11;
                b[6] = w * 0.115926;
                out
            }
            _ => {
                self.brown = (self.brown + 0.02 * w) / 1.02;
                self.brown * 3.5
            }
        }
    }
}
