//! The panel's controls bound to patch values, at design coordinates (1920 × 900): knobs, faders and
//! rows of LED keys, each with its legend and red readout, as on the browser panel.
//!
//! Every control reports what it changed (or was touched) to the LED display.

use super::theme::*;
use super::widgets::{self, Spec};
use egui::{Align2, Color32, Id, Pos2, Rect, Ui, Vec2};

/// Knob sizes: radius in design pixels (the browser's sm, md and lg knobs).
pub const SM: f32 = 18.0;
pub const MD: f32 = 22.0;
pub const LG: f32 = 29.0;

/// What a control did this frame, for the LED display.
pub struct Touch {
    pub name: String,
    pub value: String,
    pub changed: bool,
}

pub struct Cx<'a> {
    pub ui: &'a mut Ui,
    pub th: Theme,
    pub o: Vec2,
    pub touch: &'a mut Option<Touch>,
}

impl Cx<'_> {
    pub fn at(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(x, y) + self.o
    }

    pub fn legend(&self, x: f32, y: f32, s: &str) {
        widgets::legend(self.ui.painter(), self.at(x, y), Align2::CENTER_TOP, s, &self.th);
    }

    /// A small legend above a group of keys.
    pub fn group_label(&self, x: f32, y: f32, s: &str) {
        if self.th.style.upper {
            widgets::text(
                self.ui.painter(),
                self.at(x, y),
                Align2::CENTER_TOP,
                &s.to_uppercase(),
                font(F_LEGEND, 10.0),
                self.th.legend_dim,
                1.6,
            );
        } else {
            widgets::styled(
                self.ui.painter(),
                self.at(x, y),
                Align2::CENTER_TOP,
                s,
                11.0,
                self.th.legend_dim,
                &self.th,
            );
        }
    }

    pub fn readout(&self, x: f32, y: f32, s: &str, min_w: f32) {
        widgets::readout(self.ui.painter(), self.at(x, y), s, min_w, &self.th);
    }

    pub fn section(&self, x: f32, y: f32, w: f32, h: f32, title: &str) {
        // In looks that colour their sections: oscillators and sources, modulation, then tone and space.
        let tint = match title {
            "Oscillators" | "Noise" | "Swell" | "Keys" => 0,
            "Monitor" | "Delay" | "Expression" => 1,
            t if t.starts_with("LFO") => 1,
            _ => 2,
        };
        widgets::section_n(
            self.ui.painter(),
            Rect::from_min_size(self.at(x, y), Vec2::new(w, h)),
            title,
            &self.th,
            false,
            tint,
        );
    }

    /// How far a knob's legend sits below its usual place: numbered knobs print their scale there.
    fn knob_drop(&self, spec: &Spec, r: f32) -> f32 {
        let positions = (spec.max - spec.min) / spec.step.max(1e-6);
        let stepped = !spec.log && spec.step > 0.0 && positions <= 12.0;
        if self.th.style.knob == KnobShape::Numbered && !stepped && r >= 20.0 {
            4.0
        } else {
            0.0
        }
    }

    fn report(&mut self, name: &str, value: String, changed: bool) {
        *self.touch = Some(Touch {
            name: name.to_string(),
            value,
            changed,
        });
    }

    /// A continuous knob. Returns true when the value changed.
    #[allow(clippy::too_many_arguments)]
    pub fn knob(
        &mut self,
        x: f32,
        y: f32,
        r: f32,
        name: &str,
        label: &str,
        v: &mut f64,
        spec: Spec,
        fam: Option<Color32>,
        fmt: &dyn Fn(f64) -> String,
    ) -> bool {
        let mut f = *v as f32;
        let id = Id::new(("knob", name));
        let resp = widgets::knob(self.ui, self.at(x, y), r, id, &mut f, &spec, fam, &self.th);
        let changed = resp.changed();
        if changed {
            *v = f as f64;
        }
        if changed || resp.dragged() || resp.gained_focus() {
            self.report(name, fmt(*v), changed);
        }
        let drop = self.knob_drop(&spec, r);
        self.legend(x, y + r + 12.0 + drop, label);
        self.readout(x, y + r + 26.0 + drop, &fmt(*v), 2.0 * r + 14.0);
        changed
    }

    /// A stepped knob choosing one of `n` options by index. `long` names the option for the display,
    /// `short` for the readout.
    #[allow(clippy::too_many_arguments)]
    pub fn knob_steps(
        &mut self,
        x: f32,
        y: f32,
        r: f32,
        name: &str,
        label: &str,
        idx: &mut usize,
        n: usize,
        default: usize,
        fam: Option<Color32>,
        long: &dyn Fn(usize) -> String,
        short: &dyn Fn(usize) -> String,
    ) -> bool {
        let spec = Spec {
            min: 0.0,
            max: (n - 1) as f32,
            default: default as f32,
            log: false,
            step: 1.0,
        };
        let mut f = *idx as f32;
        let id = Id::new(("knob", name));
        let resp = widgets::knob(self.ui, self.at(x, y), r, id, &mut f, &spec, fam, &self.th);
        let new = (f.round().max(0.0) as usize).min(n - 1);
        let changed = new != *idx;
        *idx = new;
        if changed || resp.dragged() || resp.gained_focus() {
            self.report(name, long(*idx), changed);
        }
        self.legend(x, y + r + 12.0, label);
        self.readout(x, y + r + 26.0, &short(*idx), 2.0 * r + 14.0);
        changed
    }

    /// A vertical fader whose slot runs from `top` to `bottom`.
    #[allow(clippy::too_many_arguments)]
    pub fn fader(
        &mut self,
        x: f32,
        top: f32,
        bottom: f32,
        name: &str,
        label: &str,
        v: &mut f64,
        spec: Spec,
        line: Option<Color32>,
        fmt: &dyn Fn(f64) -> String,
    ) -> bool {
        let mut f = *v as f32;
        let rect = Rect::from_min_max(self.at(x - 15.0, top - 12.0), self.at(x + 15.0, bottom + 12.0));
        let resp = widgets::fader(self.ui, rect, Id::new(("fader", name)), &mut f, &spec, line, &self.th);
        let changed = resp.changed();
        if changed {
            *v = f as f64;
        }
        if changed || resp.dragged() || resp.gained_focus() {
            self.report(name, fmt(*v), changed);
        }
        self.legend(x, bottom + 20.0, label);
        self.readout(x, bottom + 34.0, &fmt(*v), 46.0);
        changed
    }

    /// One LED key. Returns true when clicked.
    #[allow(clippy::too_many_arguments)]
    pub fn key(&mut self, x: f32, y: f32, w: f32, colour: KeyColour, led: Option<bool>, label: &str, id: &str) -> bool {
        let rect = Rect::from_center_size(self.at(x, y), Vec2::new(w, 19.0));
        widgets::key(self.ui, rect, Id::new(("key", id)), colour, led, label, &self.th).clicked()
    }

    /// A radio row of LED keys at the given x centres. Returns true when the choice changed.
    #[allow(clippy::too_many_arguments)]
    pub fn radio(
        &mut self,
        xs: &[f32],
        y: f32,
        w: f32,
        colour: KeyColour,
        name: &str,
        labels: &[&str],
        idx: &mut usize,
    ) -> bool {
        let mut changed = false;
        if self.th.look.hifi() {
            // The hi-fi looks choose with a segmented control across the row.
            let (first, last) = (xs[0], xs[xs.len() - 1]);
            let gap = if xs.len() > 1 {
                (last - first) / (xs.len() - 1) as f32 - w
            } else {
                0.0
            };
            let rect = Rect::from_min_max(
                self.at(first - w / 2.0 - gap.min(8.0) / 2.0, y - 8.0),
                self.at(last + w / 2.0 + gap.min(8.0) / 2.0, y + 16.0),
            );
            if let Some(i) = widgets::segmented(self.ui, rect, Id::new(("seg", name)), labels, *idx, &self.th) {
                *idx = i;
                self.report(name, labels[i].to_string(), true);
                return true;
            }
            return false;
        }
        for (i, (&x, &label)) in xs.iter().zip(labels).enumerate() {
            if self.key(x, y, w, colour, Some(i == *idx), label, &format!("{name}/{i}")) && i != *idx {
                *idx = i;
                changed = true;
                self.report(name, label.to_string(), true);
            }
        }
        changed
    }
}

// ---------------------------------------------------------------- value formats (as the browser's)

pub fn fmt_hz(f: f64) -> String {
    if f >= 1000.0 {
        format!("{:.2} kHz", f / 1000.0)
    } else if f < 100.0 {
        format!("{f:.2} Hz")
    } else {
        format!("{f:.1} Hz")
    }
}

pub fn fmt_sec(s: f64) -> String {
    if s < 1.0 {
        format!("{} ms", (s * 1000.0).round())
    } else if s < 10.0 {
        format!("{s:.2} s")
    } else {
        format!("{s:.1} s")
    }
}

pub fn fmt_pct(v: f64) -> String {
    format!("{}%", (v * 100.0).round())
}

pub fn fmt_pan(v: f64) -> String {
    if v.abs() < 0.02 {
        "C".into()
    } else {
        format!("{}{}", if v < 0.0 { "L" } else { "R" }, (v.abs() * 100.0).round())
    }
}

pub fn fmt_cents(v: f64) -> String {
    format!("{}{v:.1}¢", if v > 0.0 { "+" } else { "" })
}

pub fn fmt_oct(n: i32) -> String {
    format!("{}{n}", if n > 0 { "+" } else { "" })
}

/// A linear spec. A `step` of 0 means 1% of the range: the browser's value grid for linear controls.
pub fn lin(min: f32, max: f32, default: f64, step: f32) -> Spec {
    Spec {
        min,
        max,
        default: default as f32,
        log: false,
        step: if step > 0.0 { step } else { (max - min) / 100.0 },
    }
}

/// A logarithmic spec.
pub fn log(min: f32, max: f32, default: f64) -> Spec {
    Spec {
        min,
        max,
        default: default as f32,
        log: true,
        step: 0.0,
    }
}
