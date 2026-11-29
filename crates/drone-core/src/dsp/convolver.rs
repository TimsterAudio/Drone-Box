//! The reverb: the browser version's generated impulse response, played through a convolver that
//! normalises it the way Web Audio's ConvolverNode does (in Chromium).
//!
//! Like the browser's, it has no latency: the first 128 samples of the impulse are convolved directly,
//! and the rest is partitioned in levels of growing block size (128 up to 16384 samples), so a
//! 15-second impulse costs about as much as a few hundred multiplies per sample. The longest level's
//! work is spread over the following block instead of being done all at once, so there's no CPU spike
//! in the audio callback.
//!
//! Everything is allocated in [`Convolver::new`], off the audio thread; processing never allocates.

use super::rng::Mulberry32;
use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// The directly convolved head of the impulse, in samples.
pub const HEAD: usize = 128;
const HIST: usize = 1 << 15; // input history: 2 × the largest block
const OUT: usize = 1 << 16; // output accumulator: comfortably beyond the furthest write

/// The browser's `makeImpulse()`: decaying noise that gets darker as it decays, one channel after the
/// other. `rnd` returns numbers in 0..1.
pub fn impulse(seconds: f64, rate: f64, mut rnd: impl FnMut() -> f64) -> [Vec<f32>; 2] {
    let len = ((rate * seconds).floor() as usize).max(1);
    let mut chan = || {
        let mut lp = 0.0f64;
        (0..len)
            .map(|i| {
                let t = i as f64 / len as f64;
                lp += ((rnd() * 2.0 - 1.0) - lp) * (0.5 - 0.35 * t);
                (lp * (-6.9 * t).exp()) as f32
            })
            .collect::<Vec<f32>>()
    };
    let l = chan();
    let r = chan();
    [l, r]
}

/// The same impulse from a seeded mulberry32, as the golden renders use.
pub fn impulse_seeded(seconds: f64, rate: f64, seed: u32) -> [Vec<f32>; 2] {
    let mut m = Mulberry32::new(seed);
    impulse(seconds, rate, move || m.unit())
}

/// Web Audio's ConvolverNode normalisation (Chromium's `CalculateNormalizationScale`).
pub fn normalisation(ir: &[Vec<f32>], rate: f64) -> f64 {
    let n = ir.len();
    let len = ir.first().map_or(1, Vec::len).max(1);
    let power: f64 = ir.iter().flat_map(|c| c.iter()).map(|&x| (x as f64) * (x as f64)).sum();
    let mut p = (power / (n * len) as f64).sqrt();
    if !p.is_finite() || p < 0.000125 {
        p = 0.000125;
    }
    let mut scale = 1.0 / p;
    scale *= 10f64.powf(-58.0 / 20.0); // calibrated so the perceived volume stays the same
    scale * 44100.0 / rate
}

struct Level {
    b: usize,
    parts: usize,
    /// Where this level's part of the impulse starts.
    offset: usize,
    /// Spread over the next block, rather than done when the block completes.
    spread: bool,
    spectra: Vec<Complex<f32>>, // parts × (b + 1)
    fdl: Vec<Complex<f32>>,     // the last `parts` input spectra
    newest: usize,
    acc: Vec<Complex<f32>>,
    time: Vec<f32>,
    fwd: Arc<dyn RealToComplex<f32>>,
    inv: Arc<dyn ComplexToReal<f32>>,
    scratch_fwd: Vec<Complex<f32>>,
    scratch_inv: Vec<Complex<f32>>,
    // A spread level's work in progress: the block that completed at `pending_at`.
    pending: bool,
    pending_at: u64,
    done_parts: usize,
}

impl Level {
    fn mac(&mut self, k: usize) {
        let n = self.b + 1;
        let slot = (self.newest + self.parts - k) % self.parts;
        let x = &self.fdl[slot * n..slot * n + n];
        let h = &self.spectra[k * n..k * n + n];
        for ((a, x), h) in self.acc.iter_mut().zip(x).zip(h) {
            *a += x * h;
        }
    }

    /// Finish the block that completed at `at` and add it into `out`.
    fn finish(&mut self, out: &mut [f32], at: u64) {
        while self.done_parts < self.parts {
            self.mac(self.done_parts);
            self.done_parts += 1;
        }
        let b = self.b;
        self.acc[0].im = 0.0;
        self.acc[b].im = 0.0;
        if self
            .inv
            .process_with_scratch(&mut self.acc, &mut self.time, &mut self.scratch_inv)
            .is_ok()
        {
            // Overlap-save: the second half is the block's output, for input times at - b .. at.
            let start = at as usize - b + self.offset;
            for (i, &y) in self.time[b..].iter().enumerate() {
                out[(start + i) & (OUT - 1)] += y;
            }
        }
        self.acc.fill(Complex::new(0.0, 0.0));
        self.pending = false;
    }
}

struct Channel {
    /// The impulse's head, reversed, for the direct part.
    head: Vec<f32>,
    hist: Vec<f32>,
    out: Vec<f32>,
    levels: Vec<Level>,
}

pub struct Convolver {
    chans: Vec<Channel>,
    t: u64,
    /// The impulse length in samples, for knowing when the tail has rung out.
    pub len: usize,
    quiet: usize,
}

impl Convolver {
    /// A convolver for a stereo impulse (normalised here, as Web Audio does).
    pub fn new(ir: &[Vec<f32>; 2], rate: f64) -> Self {
        let scale = normalisation(ir, rate);
        let len = ir[0].len();
        let mut planner = RealFftPlanner::<f32>::new();
        // (block, start, end, spread): each level must start at least one block in, and a spread level
        // at least two, so its output is ready in time.
        let plan = [
            (128usize, HEAD, 512usize, false),
            (512, 512, 2048, false),
            (2048, 2048, 8192, false),
            (8192, 8192, 32768, false),
            (16384, 32768, usize::MAX, true),
        ];
        let chans = ir
            .iter()
            .map(|h| {
                let mut levels = Vec::new();
                for &(b, start, end, spread) in &plan {
                    if start >= len {
                        break;
                    }
                    let end = end.min(len);
                    let parts = (end - start).div_ceil(b);
                    let fwd = planner.plan_fft_forward(2 * b);
                    let inv = planner.plan_fft_inverse(2 * b);
                    let n = b + 1;
                    let mut spectra = vec![Complex::new(0.0, 0.0); parts * n];
                    let mut time = vec![0.0f32; 2 * b];
                    let mut spec = vec![Complex::new(0.0, 0.0); n];
                    let mut scratch = fwd.make_scratch_vec();
                    let k_scale = (scale / (2 * b) as f64) as f32;
                    for k in 0..parts {
                        time.fill(0.0);
                        let from = start + k * b;
                        let to = (from + b).min(end);
                        for (d, s) in time.iter_mut().zip(&h[from..to]) {
                            *d = s * k_scale;
                        }
                        let _ = fwd.process_with_scratch(&mut time, &mut spec, &mut scratch);
                        spectra[k * n..k * n + n].copy_from_slice(&spec);
                    }
                    levels.push(Level {
                        b,
                        parts,
                        offset: start,
                        spread,
                        spectra,
                        fdl: vec![Complex::new(0.0, 0.0); parts * n],
                        newest: 0,
                        acc: vec![Complex::new(0.0, 0.0); n],
                        time: vec![0.0; 2 * b],
                        scratch_fwd: fwd.make_scratch_vec(),
                        scratch_inv: inv.make_scratch_vec(),
                        fwd,
                        inv,
                        pending: false,
                        pending_at: 0,
                        done_parts: 0,
                    });
                }
                let head = h[..HEAD.min(len)]
                    .iter()
                    .rev()
                    .map(|&x| (x as f64 * scale) as f32)
                    .collect();
                Channel {
                    head,
                    hist: vec![0.0; HIST],
                    out: vec![0.0; OUT],
                    levels,
                }
            })
            .collect();
        Convolver {
            chans,
            t: 0,
            len,
            quiet: usize::MAX,
        }
    }

    /// One stereo sample in, one out.
    #[inline]
    pub fn tick(&mut self, xl: f64, xr: f64) -> (f64, f64) {
        // Skip all the work once the input has been silent for longer than the impulse.
        if xl == 0.0 && xr == 0.0 {
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet > self.len + 2 * 32768 {
                return (0.0, 0.0);
            }
        } else {
            self.quiet = 0;
        }
        let n = self.t;
        self.t += 1;
        let t = self.t;
        let mut y = [0.0f64; 2];
        for (c, x) in [xl, xr].into_iter().enumerate() {
            let ch = &mut self.chans[c];
            ch.hist[n as usize & (HIST - 1)] = x as f32;
            for lv in ch.levels.iter_mut() {
                let b = lv.b as u64;
                if lv.pending {
                    // Spread: keep the share of the work done in step with the time passed.
                    let due = ((lv.parts as u64 * (t - lv.pending_at)).div_ceil(b) as usize).min(lv.parts);
                    while lv.done_parts < due {
                        lv.mac(lv.done_parts);
                        lv.done_parts += 1;
                    }
                }
                if t.is_multiple_of(b) {
                    if lv.pending {
                        let at = lv.pending_at;
                        lv.finish(&mut ch.out, at);
                    }
                    // The newest 2b input samples, into the frequency domain.
                    let two_b = 2 * lv.b;
                    for (i, d) in lv.time.iter_mut().enumerate() {
                        *d = ch.hist[(t as usize + HIST - two_b + i) & (HIST - 1)];
                    }
                    lv.newest = (lv.newest + 1) % lv.parts;
                    let nb = lv.b + 1;
                    let slot = &mut lv.fdl[lv.newest * nb..lv.newest * nb + nb];
                    let _ = lv.fwd.process_with_scratch(&mut lv.time, slot, &mut lv.scratch_fwd);
                    lv.pending = true;
                    lv.pending_at = t;
                    lv.done_parts = 0;
                    if !lv.spread {
                        lv.finish(&mut ch.out, t);
                    }
                }
            }
            let i = n as usize & (OUT - 1);
            // The head, directly: the newest HEAD inputs against the reversed head of the impulse.
            let hl = ch.head.len();
            let mut direct = 0.0f32;
            let first = (n as usize + 1 + HIST - hl) & (HIST - 1);
            if first + hl <= HIST {
                for (a, b) in ch.hist[first..first + hl].iter().zip(&ch.head) {
                    direct += a * b;
                }
            } else {
                for (k, b) in ch.head.iter().enumerate() {
                    direct += ch.hist[(first + k) & (HIST - 1)] * b;
                }
            }
            y[c] = (ch.out[i] + direct) as f64;
            ch.out[i] = 0.0;
        }
        (y[0], y[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Direct convolution of the normalised impulse, for comparison.
    fn direct(x: &[f64], h: &[f32], scale: f64, n: usize) -> f64 {
        (0..=n)
            .filter(|&k| n - k < h.len())
            .map(|k| x[k] * h[n - k] as f64 * scale)
            .sum()
    }

    #[test]
    fn matches_direct_convolution_across_every_level() {
        let rate = 48000.0;
        let ir = impulse_seeded(1.5, rate, 7); // 72000 samples: all four levels
        let scale = normalisation(&ir, rate);
        let mut c = Convolver::new(&ir, rate);
        let total = 80000;
        let mut m = Mulberry32::new(3);
        let x: Vec<f64> = (0..total)
            .map(|i| if i < 3000 { m.unit() - 0.5 } else { 0.0 })
            .collect();
        let mut out = Vec::new();
        for &s in &x {
            out.push(c.tick(s, -s));
        }
        for n in [0, 10, 127, 128, 300, 1500, 5000, 9000, 20000, 33000, 40000, 70000] {
            let want = direct(&x, &ir[0], scale, n);
            let (gl, gr) = out[n];
            assert!((gl - want).abs() < 1e-4 * (1.0 + want.abs()), "n {n}: {gl} vs {want}");
            let want_r = -direct(&x, &ir[1], scale, n);
            assert!((gr - want_r).abs() < 1e-4 * (1.0 + want_r.abs()), "n {n} right");
        }
    }
}
