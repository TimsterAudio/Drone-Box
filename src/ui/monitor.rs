//! Monitor: the scope and the log-frequency spectrum, drawn as LED screens, and the output meters'
//! levels. Fed from the audio thread's copy of the output.

use super::theme::*;
use super::widgets::text;
use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke};
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

const N: usize = 8192;
const SCOPE: usize = 1024;

pub struct Monitor {
    /// The newest N samples (mono), oldest first after `pos`.
    ring: Vec<f32>,
    pos: usize,
    fft: Arc<dyn RealToComplex<f32>>,
    input: Vec<f32>,
    spec: Vec<realfft::num_complex::Complex<f32>>,
    window: Vec<f32>,
    /// Smoothed spectrum in dB, like the browser's analyser (smoothing 0.8).
    db: Vec<f32>,
    smooth: Vec<f32>,
    pub peaks_db: [f32; 2],
}

impl Default for Monitor {
    fn default() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N);
        Monitor {
            ring: vec![0.0; N],
            pos: 0,
            input: fft.make_input_vec(),
            spec: fft.make_output_vec(),
            fft,
            window: (0..N)
                .map(|k| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * k as f32 / N as f32).cos())
                .collect(),
            db: vec![-140.0; N / 2],
            smooth: vec![0.0; N / 2],
            peaks_db: [-90.0; 2],
        }
    }
}

impl Monitor {
    /// Take the newest output (interleaved stereo) from the audio thread.
    pub fn feed(&mut self, scope: &mut rtrb::Consumer<f32>) {
        while let (Ok(l), Ok(r)) = (scope.pop(), scope.pop()) {
            self.ring[self.pos] = (l + r) * 0.5;
            self.pos = (self.pos + 1) % N;
        }
    }

    pub fn meters(&mut self, peaks: [f32; 2], dt: f32) {
        for (shown, p) in self.peaks_db.iter_mut().zip(peaks) {
            let db = (20.0 * p.max(1e-6).log10()).max(-90.0);
            *shown = if db > *shown {
                db
            } else {
                (*shown - 30.0 * dt).max(db).max(-90.0)
            };
        }
    }

    fn sample(&self, i: usize) -> f32 {
        // i = 0 is the oldest
        self.ring[(self.pos + i) % N]
    }

    pub fn analyse(&mut self) {
        for k in 0..N {
            self.input[k] = self.sample(k) * self.window[k];
        }
        if self.fft.process(&mut self.input, &mut self.spec).is_ok() {
            for k in 0..N / 2 {
                let mag = self.spec[k].norm() / N as f32 * 2.0;
                self.smooth[k] = 0.8 * self.smooth[k] + 0.2 * mag;
                self.db[k] = 20.0 * self.smooth[k].max(1e-9).log10();
            }
        }
    }

    pub fn draw_scope(&self, p: &Painter, rect: Rect) {
        screen(p, rect);
        let mid = rect.center().y;
        for y in [
            rect.top() + rect.height() * 0.25,
            mid,
            rect.top() + rect.height() * 0.75,
        ] {
            p.line_segment(
                [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                Stroke::new(1.0, LCD_DIM),
            );
        }
        // Trigger on a rising zero crossing, so a steady drone stands still.
        let start = (N - SCOPE * 2..N - SCOPE)
            .rev()
            .find(|&i| self.sample(i - 1) < 0.0 && self.sample(i) >= 0.0)
            .unwrap_or(N - SCOPE);
        let pts: Vec<Pos2> = (0..SCOPE)
            .map(|k| {
                let v = self.sample(start + k).clamp(-1.0, 1.0);
                Pos2::new(
                    rect.left() + rect.width() * k as f32 / (SCOPE - 1) as f32,
                    mid - v * rect.height() * 0.45,
                )
            })
            .collect();
        p.add(Shape::line(pts.clone(), Stroke::new(3.0, LCD_GLOW.gamma_multiply(0.5))));
        p.add(Shape::line(pts, Stroke::new(1.4, LCD_INK)));
    }

    pub fn draw_spectrum(&self, p: &Painter, rect: Rect, rate: f64) {
        screen(p, rect);
        let (f0, f1) = (30.0f32, 18000.0f32);
        let x_of = |f: f32| rect.left() + rect.width() * (f / f0).ln() / (f1 / f0).ln();
        for (f, l) in [
            (50.0, "50"),
            (100.0, "100"),
            (200.0, "200"),
            (500.0, "500"),
            (1000.0, "1K"),
            (2000.0, "2K"),
            (5000.0, "5K"),
            (10000.0, "10K"),
        ] {
            let x = x_of(f);
            p.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                Stroke::new(1.0, LCD_DIM),
            );
            text(
                p,
                Pos2::new(x + 3.0, rect.bottom() - 3.0),
                Align2::LEFT_BOTTOM,
                l,
                font(F_MONO, 10.0),
                LCD_INK.gamma_multiply(0.45),
                0.0,
            );
        }
        let (db0, db1) = (-100.0f32, -10.0f32);
        let bin_hz = rate as f32 / N as f32;
        let mut pts = Vec::new();
        let cols = rect.width() as usize / 2;
        for c in 0..=cols {
            let t = c as f32 / cols as f32;
            let fa = f0 * (f1 / f0).powf(t);
            let fb = f0 * (f1 / f0).powf((c + 1) as f32 / cols as f32);
            let (ka, kb) = (
                (fa / bin_hz) as usize,
                ((fb / bin_hz) as usize).max((fa / bin_hz) as usize + 1),
            );
            let db = (ka..kb.min(N / 2)).map(|k| self.db[k]).fold(-140.0f32, f32::max);
            let y = rect.bottom() - rect.height() * ((db - db0) / (db1 - db0)).clamp(0.0, 1.0);
            pts.push(Pos2::new(rect.left() + rect.width() * t, y));
        }
        for w in pts.windows(2) {
            let quad = vec![
                w[0],
                w[1],
                Pos2::new(w[1].x, rect.bottom()),
                Pos2::new(w[0].x, rect.bottom()),
            ];
            p.add(Shape::convex_polygon(quad, LCD_INK.gamma_multiply(0.12), Stroke::NONE));
        }
        p.add(Shape::line(pts, Stroke::new(1.4, LCD_INK)));
    }
}

/// An LED screen: dark red glass in a black bezel.
fn screen(p: &Painter, rect: Rect) {
    p.rect_filled(rect.expand(2.0), CornerRadius::same(3), Color32::BLACK);
    p.rect_filled(rect, CornerRadius::same(2), LCD_BG);
}
