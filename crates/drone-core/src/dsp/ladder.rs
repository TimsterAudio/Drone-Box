//! The four-pole ladder low-pass with tanh saturation (the browser's `DbLadder`, a simplified
//! Huovilainen model). One instance per channel.

use super::fast_tanh;

#[derive(Clone, Copy, Default)]
pub struct Ladder {
    s: [f64; 4],
}

/// The cutoff coefficient for a frequency in Hz.
#[inline]
pub fn coef(hz: f64, rate: f64) -> f64 {
    let w = -2.0 * std::f64::consts::PI / rate;
    1.0 - (w * hz.clamp(10.0, rate * 0.45)).exp()
}

/// Filter Q → ladder resonance, as the browser maps it.
pub fn q_to_res(q: f64) -> f64 {
    (((q / 0.1).ln() / 200f64.ln()).max(0.0) * 1.05).min(1.05)
}

impl Ladder {
    /// One sample. `g` from [`coef`], `res` 0..1.1, `drive` 0..1.
    #[inline]
    pub fn tick(&mut self, x: f64, g: f64, res: f64, drive: f64) -> f64 {
        let k = 4.0 * res;
        let drive = 1.0 + drive * 9.0;
        let makeup = 1.0 / drive.sqrt();
        let s = &mut self.s;
        let x = x * drive;
        let (t0, t1, t2, t3) = (fast_tanh(s[0]), fast_tanh(s[1]), fast_tanh(s[2]), fast_tanh(s[3]));
        let u = fast_tanh(x - k * (s[3] - 0.5 * x)); // feedback with passband gain compensation
        s[0] += g * (u - t0);
        let n0 = fast_tanh(s[0]);
        s[1] += g * (n0 - t1);
        let n1 = fast_tanh(s[1]);
        s[2] += g * (n1 - t2);
        let n2 = fast_tanh(s[2]);
        s[3] += g * (n2 - t3);
        s[3] * makeup
    }
}
