//! The output's safety limiter: the static curve of Web Audio's DynamicsCompressorNode (as in Chromium:
//! a soft knee, the ratio above it, and its automatic make-up gain), with a simple attack / release
//! envelope. The browser set it to threshold -6 dB, knee 6 dB, ratio 12, attack 3 ms, release 250 ms.

fn db_to_lin(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}
fn lin_to_db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

struct Curve {
    lin_threshold: f64,
    knee_threshold: f64,
    knee_threshold_db: f64,
    y_knee_threshold_db: f64,
    slope: f64,
    k: f64,
}

impl Curve {
    fn knee(&self, x: f64, k: f64) -> f64 {
        if x < self.lin_threshold {
            x
        } else {
            self.lin_threshold + (1.0 - (-k * (x - self.lin_threshold)).exp()) / k
        }
    }

    fn saturate(&self, x: f64) -> f64 {
        if x < self.knee_threshold {
            self.knee(x, self.k)
        } else {
            db_to_lin(self.y_knee_threshold_db + self.slope * (lin_to_db(x) - self.knee_threshold_db))
        }
    }

    fn new(threshold_db: f64, knee_db: f64, ratio: f64) -> Curve {
        let lin_threshold = db_to_lin(threshold_db);
        let mut c = Curve {
            lin_threshold,
            knee_threshold: db_to_lin(threshold_db + knee_db),
            knee_threshold_db: threshold_db + knee_db,
            y_knee_threshold_db: 0.0,
            slope: 1.0 / ratio,
            k: 5.0,
        };
        // Find the knee's curvature k at which its slope reaches 1/ratio at the top of the knee.
        let slope_at = |c: &Curve, x: f64, k: f64| {
            if x < c.lin_threshold {
                return 1.0;
            }
            let x2 = x * 1.001;
            (lin_to_db(c.knee(x2, k)) - lin_to_db(c.knee(x, k))) / (lin_to_db(x2) - lin_to_db(x))
        };
        let x = c.knee_threshold;
        let (mut lo, mut hi, mut k) = (0.1f64, 10000.0f64, 5.0f64);
        for _ in 0..15 {
            if slope_at(&c, x, k) < c.slope {
                hi = k;
            } else {
                lo = k;
            }
            k = (lo * hi).sqrt();
        }
        c.k = k;
        c.y_knee_threshold_db = lin_to_db(c.knee(c.knee_threshold, k));
        c
    }
}

pub struct Compressor {
    curve: Curve,
    makeup: f64,
    env: f64,
    attack: f64,
    release: f64,
}

impl Compressor {
    pub fn new(rate: f64) -> Self {
        let curve = Curve::new(-6.0, 6.0, 12.0);
        let makeup = (1.0 / curve.saturate(1.0)).powf(0.6);
        Compressor {
            curve,
            makeup,
            env: 0.0,
            attack: 1.0 - (-1.0 / (0.003 * rate)).exp(),
            release: 1.0 - (-1.0 / (0.25 * rate)).exp(),
        }
    }

    /// Process one stereo sample in place.
    #[inline]
    pub fn tick(&mut self, l: &mut f64, r: &mut f64) {
        let x = l.abs().max(r.abs());
        self.env += (x - self.env) * if x > self.env { self.attack } else { self.release };
        let g = if self.env > self.curve.lin_threshold {
            self.curve.saturate(self.env) / self.env
        } else {
            1.0
        };
        let g = g * self.makeup;
        *l *= g;
        *r *= g;
    }

    pub fn makeup(&self) -> f64 {
        self.makeup
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_signals_get_only_make_up_gain_and_loud_ones_are_held_down() {
        let mut c = Compressor::new(48000.0);
        let m = c.makeup();
        assert!(m > 1.2 && m < 1.8, "make-up {m}");
        let (mut l, mut r) = (0.1, -0.1);
        c.tick(&mut l, &mut r);
        assert!((l - 0.1 * m).abs() < 1e-9);
        let mut peak = 0.0f64;
        for n in 0..48000 {
            let (mut l, mut r) = ((n as f64 * 0.05).sin() * 2.0, 0.0);
            c.tick(&mut l, &mut r);
            if n > 24000 {
                peak = peak.max(l.abs());
            }
        }
        assert!(peak < 1.5, "peak {peak}");
    }
}
