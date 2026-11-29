//! The drone oscillator (the browser's `DbOsc`): a band-limited wavetable with an FM input and a
//! wavefolder.

use super::wavetable::{read, Wavetables, BANDS, BASE};
use std::f64::consts::FRAC_PI_2;

#[derive(Clone, Copy, Default)]
pub struct Osc {
    pub phase: f64,
}

impl Osc {
    /// One sample. `hz` already includes detune; `fm` is the peak deviation in multiples of the
    /// frequency, `fm_in` the modulator's output; `fold` 0..1.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        tables: &Wavetables,
        wave: usize,
        hz: f64,
        fm: f64,
        fm_in: f64,
        fold: f64,
        inv_rate: f64,
    ) -> f64 {
        let inst = hz * (1.0 + fm * fm_in);
        let mut ph = self.phase + inst * inv_rate;
        ph -= ph.floor();
        self.phase = ph;
        // Pick (and crossfade between) the two octave bands around the instantaneous frequency.
        let bf = (inst.abs().max(BASE) / BASE).log2();
        let b0 = (bf as usize).min(BANDS - 1);
        let b1 = (b0 + 1).min(BANDS - 1);
        let bt = (bf - b0 as f64).min(1.0);
        let a = read(tables.table(wave, b0), ph);
        let mut x = if b1 == b0 {
            a
        } else {
            a + (read(tables.table(wave, b1), ph) - a) * bt
        };
        if fold > 0.0 {
            let mix = (fold * 4.0).min(1.0);
            let gain = 1.0 + fold * 7.0;
            x += mix * ((FRAC_PI_2 * gain * x).sin() - x);
        }
        x
    }
}
