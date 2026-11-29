//! The building blocks of the sound, each a port of the browser version's processor or of the Web Audio
//! node it used, so the native engine sounds the same.

pub mod biquad;
pub mod compressor;
pub mod convolver;
pub mod delay;
pub mod ladder;
pub mod lfo;
pub mod noise;
pub mod osc;
pub mod rng;
pub mod smooth;
pub mod wavetable;

/// The browser's `fastTanh`: a rational approximation, clipped at ±3.
#[inline]
pub fn fast_tanh(x: f64) -> f64 {
    if x < -3.0 {
        -1.0
    } else if x > 3.0 {
        1.0
    } else {
        x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
    }
}

/// Web Audio's StereoPannerNode for a mono input: equal-power gains for a pan of -1..1.
#[inline]
pub fn pan_gains(pan: f64) -> (f64, f64) {
    let x = (pan.clamp(-1.0, 1.0) + 1.0) * 0.5 * std::f64::consts::FRAC_PI_2;
    (x.cos(), x.sin())
}

/// Cents to a frequency ratio.
#[inline]
pub fn cents(c: f64) -> f64 {
    (c * (1.0 / 1200.0)).exp2()
}
