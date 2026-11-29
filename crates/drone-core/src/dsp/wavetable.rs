//! Band-limited wavetables, as the browser's worklet builds them: for each wave, one table per octave
//! band, holding only the harmonics that stay below Nyquist for the highest note in that band.

pub const TABLE: usize = 2048;
pub const BANDS: usize = 11;
/// Band b holds fundamentals up to BASE × 2^(b+1) Hz.
pub const BASE: f64 = 20.0;
pub const NUM_WAVES: usize = 7;

/// Harmonic n's amplitude for each wave, in the order of `patch::WAVES`.
fn harmonic(wave: usize, n: usize) -> f64 {
    let nf = n as f64;
    match wave {
        0 => (n == 1) as u8 as f64, // sine
        1 => {
            if n % 2 == 1 {
                (if ((n - 1) / 2) % 2 == 1 { -1.0 } else { 1.0 }) / (nf * nf)
            } else {
                0.0
            }
        } // triangle
        2 => {
            if n <= 48 {
                1.0 / nf.powf(1.7)
            } else {
                0.0
            }
        } // warm
        3 => (if n % 2 == 1 { 1.0 } else { -1.0 }) / nf, // sawtooth
        4 => {
            if n <= 48 && n % 2 == 1 {
                1.0 / nf.powf(1.4)
            } else {
                0.0
            }
        } // hollow
        5 => {
            if n % 2 == 1 {
                1.0 / nf
            } else {
                0.0
            }
        } // square
        6 => match n {
            // organ
            1 => 1.0,
            2 => 0.75,
            3 => 0.5,
            4 => 0.45,
            6 => 0.3,
            8 => 0.25,
            10 => 0.1,
            12 => 0.08,
            16 => 0.05,
            _ => 0.0,
        },
        _ => 0.0,
    }
}

pub struct Wavetables {
    /// Unique tables, each TABLE + 1 long (the last sample repeats the first, for interpolation).
    pool: Vec<Vec<f32>>,
    /// For each wave and band, the index of its table in `pool`.
    index: [[usize; BANDS]; NUM_WAVES],
}

impl Wavetables {
    pub fn new(sample_rate: f64) -> Self {
        let sin: Vec<f64> = (0..TABLE)
            .map(|i| (2.0 * std::f64::consts::PI * i as f64 / TABLE as f64).sin())
            .collect();
        let mut pool: Vec<Vec<f32>> = Vec::new();
        let mut index = [[0; BANDS]; NUM_WAVES];
        for (w, idx) in index.iter_mut().enumerate() {
            let first = pool.len();
            let mut built: Vec<Vec<f64>> = Vec::new();
            let mut prev_h = usize::MAX;
            let mut peak = 0.0f64;
            for (b, slot) in idx.iter_mut().enumerate() {
                let top = BASE * 2f64.powi(b as i32 + 1);
                let h = ((sample_rate / 2.0 / top).floor() as usize).clamp(1, 1000);
                let last = (1..=h).filter(|&n| harmonic(w, n) != 0.0).max().unwrap_or(0);
                if last == prev_h {
                    *slot = first + built.len() - 1;
                    continue;
                }
                let mut t = vec![0.0f64; TABLE];
                for n in 1..=last {
                    let a = harmonic(w, n);
                    if a == 0.0 {
                        continue;
                    }
                    for (i, x) in t.iter_mut().enumerate() {
                        *x += a * sin[(n * i) & (TABLE - 1)];
                    }
                }
                if b == 0 {
                    peak = t.iter().fold(0.0, |m, x| m.max(x.abs()));
                }
                built.push(t);
                *slot = first + built.len() - 1;
                prev_h = last;
            }
            let k = 1.0 / if peak > 0.0 { peak } else { 1.0 };
            for t in built {
                let mut f: Vec<f32> = t.iter().map(|x| (x * k) as f32).collect();
                f.push(f[0]);
                pool.push(f);
            }
        }
        Wavetables { pool, index }
    }

    #[inline]
    pub fn table(&self, wave: usize, band: usize) -> &[f32] {
        &self.pool[self.index[wave.min(NUM_WAVES - 1)][band]]
    }
}

/// Linear interpolation into a table at phase 0..1.
#[inline]
pub fn read(t: &[f32], ph: f64) -> f64 {
    let x = ph * TABLE as f64;
    let i = (x as usize).min(TABLE - 1);
    let f = x - i as f64;
    let a = t[i] as f64;
    a + (t[i + 1] as f64 - a) * f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_normalised_and_band_limited() {
        let w = Wavetables::new(48000.0);
        for wave in 0..NUM_WAVES {
            let pk = w.table(wave, 0).iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!((pk - 1.0).abs() < 1e-3, "wave {wave} peak {pk}");
        }
        // Saw in the top band: fundamentals up to 40.96 kHz, so only one harmonic (a sine) fits.
        let t = w.table(3, BANDS - 1);
        let s = (0..TABLE)
            .map(|i| {
                (t[i] as f64 - (2.0 * std::f64::consts::PI * i as f64 / TABLE as f64).sin() * t[TABLE / 4] as f64).abs()
            })
            .fold(0.0, f64::max);
        assert!(s < 1e-3);
    }
}
