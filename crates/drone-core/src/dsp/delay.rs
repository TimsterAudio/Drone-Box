//! A delay line with a smoothly changing, fractional delay time (linear interpolation), like Web Audio's
//! DelayNode.

pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    pos: usize,
}

impl DelayLine {
    /// Room for at least `max_samples` of delay.
    pub fn new(max_samples: usize) -> Self {
        let n = (max_samples + 4).next_power_of_two();
        DelayLine {
            buf: vec![0.0; n],
            mask: n - 1,
            pos: 0,
        }
    }

    /// The sample `d` samples ago (d ≥ 1), interpolated.
    #[inline]
    pub fn read(&self, d: f64) -> f64 {
        let d = d.clamp(1.0, (self.mask - 2) as f64);
        let i = d as usize;
        let f = d - i as f64;
        let a = self.buf[(self.pos + self.mask + 1 - i) & self.mask] as f64;
        let b = self.buf[(self.pos + self.mask - i) & self.mask] as f64;
        a + (b - a) * f
    }

    #[inline]
    pub fn write(&mut self, x: f64) {
        self.pos = (self.pos + 1) & self.mask;
        self.buf[self.pos] = x as f32;
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}
