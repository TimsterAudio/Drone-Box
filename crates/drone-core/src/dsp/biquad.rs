//! Web Audio's BiquadFilterNode, with the same coefficient formulas (as in Chromium), including its
//! low- and high-pass Q being in decibels.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Lowpass,
    Bandpass,
    Highpass,
    Notch,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Coefs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Coefs {
    /// `hz` is the effective frequency (with detune applied).
    pub fn new(kind: Kind, hz: f64, q: f64, rate: f64) -> Coefs {
        let f = (hz / (rate * 0.5)).clamp(0.0, 1.0); // normalised: 1 = Nyquist
        let norm = |b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64| {
            let k = 1.0 / a0;
            Coefs {
                b0: b0 * k,
                b1: b1 * k,
                b2: b2 * k,
                a1: a1 * k,
                a2: a2 * k,
            }
        };
        let pass = norm(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        let zero = norm(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        let w0 = std::f64::consts::PI * f;
        let (sn, cs) = w0.sin_cos();
        match kind {
            Kind::Lowpass => {
                if f >= 1.0 {
                    pass
                } else if f > 0.0 {
                    let alpha = 0.5 * sn * 10f64.powf(-0.05 * q);
                    let b1 = 1.0 - cs;
                    norm(0.5 * b1, b1, 0.5 * b1, 1.0 + alpha, -2.0 * cs, 1.0 - alpha)
                } else {
                    zero
                }
            }
            Kind::Highpass => {
                if f >= 1.0 {
                    zero
                } else if f > 0.0 {
                    let alpha = 0.5 * sn * 10f64.powf(-0.05 * q);
                    let b1 = -(1.0 + cs);
                    norm(-0.5 * b1, b1, -0.5 * b1, 1.0 + alpha, -2.0 * cs, 1.0 - alpha)
                } else {
                    pass
                }
            }
            Kind::Bandpass => {
                if f > 0.0 && f < 1.0 {
                    if q > 0.0 {
                        let alpha = sn / (2.0 * q);
                        norm(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cs, 1.0 - alpha)
                    } else {
                        pass
                    }
                } else {
                    zero
                }
            }
            Kind::Notch => {
                if f > 0.0 && f < 1.0 {
                    if q > 0.0 {
                        let alpha = sn / (2.0 * q);
                        norm(1.0, -2.0 * cs, 1.0, 1.0 + alpha, -2.0 * cs, 1.0 - alpha)
                    } else {
                        zero
                    }
                } else {
                    pass
                }
            }
        }
    }
}

/// One channel's filter state (direct form I).
#[derive(Clone, Copy, Default)]
pub struct Biquad {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    #[inline]
    pub fn tick(&mut self, c: &Coefs, x: f64) -> f64 {
        let y = c.b0 * x + c.b1 * self.x1 + c.b2 * self.x2 - c.a1 * self.y1 - c.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        // Flush denormals so a silent filter costs nothing.
        self.y1 = if y.abs() < 1e-30 { 0.0 } else { y };
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain_at(c: &Coefs, hz: f64, rate: f64) -> f64 {
        let mut f = Biquad::default();
        let mut peak = 0.0f64;
        for n in 0..(rate as usize) {
            let y = f.tick(c, (2.0 * std::f64::consts::PI * hz * n as f64 / rate).sin());
            if n > rate as usize / 2 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    #[test]
    fn responses() {
        let r = 48000.0;
        let lp = Coefs::new(Kind::Lowpass, 1000.0, 0.0, r);
        assert!((gain_at(&lp, 100.0, r) - 1.0).abs() < 0.01);
        assert!(gain_at(&lp, 10000.0, r) < 0.02);
        // Q in dB: 6 dB of resonance peaks at about 2x at the cutoff.
        let res = Coefs::new(Kind::Lowpass, 1000.0, 6.0, r);
        assert!((gain_at(&res, 1000.0, r) - 2.0).abs() < 0.05);
        let hp = Coefs::new(Kind::Highpass, 1000.0, 0.0, r);
        assert!(gain_at(&hp, 100.0, r) < 0.02);
        let bp = Coefs::new(Kind::Bandpass, 1000.0, 1.0, r);
        assert!((gain_at(&bp, 1000.0, r) - 1.0).abs() < 0.01);
        let notch = Coefs::new(Kind::Notch, 1000.0, 1.0, r);
        assert!(gain_at(&notch, 1000.0, r) < 0.01);
    }
}
