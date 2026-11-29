//! Small random number generators: fast enough for noise, and repeatable when seeded.

/// xorshift64*: the noise source and drift.
#[derive(Clone, Copy)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// A number in 0..1.
    #[inline]
    pub fn unit(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

/// mulberry32, exactly as the browser's golden-render script seeds `Math.random`, so the tests can build
/// the same reverb impulse.
#[derive(Clone, Copy)]
pub struct Mulberry32(u32);

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Mulberry32(seed)
    }

    pub fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mulberry_matches_javascript() {
        // From the browser: let a = 1; then the seeded() function, three times.
        let mut m = Mulberry32::new(1);
        let v: Vec<f64> = (0..3).map(|_| m.unit()).collect();
        assert!((v[0] - 0.6270739405881613).abs() < 1e-12, "{v:?}");
        assert!((v[1] - 0.002735721180215478).abs() < 1e-12, "{v:?}");
        assert!((v[2] - 0.5274470399599522).abs() < 1e-12, "{v:?}");
    }
}
