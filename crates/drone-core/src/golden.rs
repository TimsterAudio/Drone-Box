//! Golden renders: render a patch offline the way `browser/tests/golden.js` renders it in the browser,
//! and reduce it to the same loudness and third-octave spectrum, so the two can be compared.

use crate::dsp::convolver::{impulse_seeded, Convolver};
use crate::engine::{Engine, Params};
use crate::expr::ExprVals;
use crate::patch::Patch;

pub const BANDS: usize = 27; // 40 Hz .. 16 kHz in thirds of an octave

/// A Keys note in a scenario: its frequency, pressure and start time in seconds.
pub struct Note {
    pub hz: f64,
    pub p: f64,
    pub at: f64,
}

/// Render `seconds` of a patch from a standing start, the drone started at time 0, with drift off,
/// oscillators at phase 0 and the reverb impulse from mulberry32 seed 1 (as the browser script does).
pub fn render(patch: &Patch, rate: f64, seconds: f64) -> [Vec<f32>; 2] {
    render_scenario(patch, true, &[], &ExprVals::default(), rate, seconds)
}

/// The same with Keys notes (held to the end), plate offsets, and the drone playing or not.
pub fn render_scenario(
    patch: &Patch,
    play: bool,
    notes: &[Note],
    expr: &ExprVals,
    rate: f64,
    seconds: f64,
) -> [Vec<f32>; 2] {
    let mut p = patch.clone();
    for o in p.oscs.iter_mut() {
        o.drift = 0.0;
    }
    let mut e = Engine::new(rate, 1);
    e.zero_phases();
    e.set_reverb(Box::new(Convolver::new(&impulse_seeded(p.reverb.decay, rate, 1), rate)));
    e.set_params(&Params::from_patch(&p), true);
    e.set_expr(expr);
    if play {
        e.play();
    }
    let n = (rate * seconds) as usize;
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    // Start each note on its sample.
    let mut starts: Vec<(usize, usize)> = notes
        .iter()
        .enumerate()
        .map(|(i, nt)| ((nt.at * rate).round() as usize, i))
        .collect();
    starts.sort();
    let mut pos = 0;
    for (at, i) in starts.into_iter().chain(std::iter::once((n, usize::MAX))) {
        let at = at.min(n);
        e.process(&mut l[pos..at], &mut r[pos..at]);
        pos = at;
        if let Some(nt) = notes.get(i) {
            e.key_on(i as u32, nt.hz, nt.p);
        }
    }
    [l, r]
}

/// Loudness (mean power of both channels, in dB) and third-octave band levels over `from`..end,
/// exactly as golden.js computes them.
pub fn analyse(ch: &[Vec<f32>; 2], rate: f64, from: f64) -> (f64, [f64; BANDS]) {
    use realfft::RealFftPlanner;
    const N: usize = 8192;
    const HOP: usize = 4096;
    let start = (from * rate) as usize;
    let end = ch[0].len();
    let win: Vec<f64> = (0..N)
        .map(|k| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / N as f64).cos())
        .collect();
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(N);
    let mut input = vec![0.0f64; N];
    let mut spec = fft.make_output_vec();
    let mut power = vec![0.0f64; N / 2];
    let mut frames = 0usize;
    let mut sq = 0.0f64;
    for s in start..end {
        sq += (ch[0][s] as f64).powi(2) + (ch[1][s] as f64).powi(2);
    }
    let mut s = start;
    while s + N <= end {
        for c in ch {
            for k in 0..N {
                input[k] = c[s + k] as f64 * win[k];
            }
            let _ = fft.process(&mut input, &mut spec);
            for k in 0..N / 2 {
                power[k] += spec[k].norm_sqr();
            }
        }
        frames += 1;
        s += HOP;
    }
    let mut bands = [0.0; BANDS];
    for (b, out) in bands.iter_mut().enumerate() {
        let fc = 40.0 * 2f64.powf(b as f64 / 3.0);
        let (lo, hi) = (fc * 2f64.powf(-1.0 / 6.0), fc * 2f64.powf(1.0 / 6.0));
        let sum: f64 = (1..N / 2)
            .filter(|&k| {
                let f = k as f64 * rate / N as f64;
                f >= lo && f < hi
            })
            .map(|k| power[k])
            .sum();
        *out = 10.0 * (sum / (frames * 2).max(1) as f64 + 1e-20).log10();
    }
    let rms = 10.0 * (sq / (2 * (end - start).max(1)) as f64 + 1e-20).log10();
    (rms, bands)
}
