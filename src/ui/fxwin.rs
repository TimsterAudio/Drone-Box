//! The Effects window: the patch's effects bank, six slots in a row, at design coordinates
//! (`DESIGN`, scaled to the window like the pop-out sections).

use super::controls::*;
use super::theme::*;
use super::widgets::{self, lcd_combo};
use drone_core::fx::{self, Unit, FX_KINDS, FX_SLOTS, NONE};
use egui::epaint::CubicBezierShape;
use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};
use serde_json::{json, Value};

/// The window's design size.
pub const DESIGN: Vec2 = Vec2::new(1324.0, 640.0);

const SLOT_W: f32 = 200.0;
const SLOT_GAP: f32 = 12.0;
const SLOT_Y: f32 = 238.0;
const SLOT_H: f32 = 382.0;
/// The flowchart of the signal path.
const FLOW: Rect = Rect {
    min: egui::pos2(24.0, 88.0),
    max: egui::pos2(1300.0, 214.0),
};

fn fmt_signed(v: f64) -> String {
    format!("{:+}%", (v * 100.0).round())
}

/// The bank: the flowchart, Clear, and the six slots. Edits `fx` (the patch's `fx`).
pub fn draw(cx: &mut Cx, fx: &mut Value) {
    let th = cx.th;
    // Title
    let p = cx.ui.painter().clone();
    let (face, title) = if th.style.upper {
        (font(F_LOGO, 22.0), "EFFECTS".to_string())
    } else {
        (font(F_HANKEN_BOLD, 24.0), "Effects".to_string())
    };
    widgets::text(&p, cx.at(24.0, 26.0), Align2::LEFT_TOP, &title, face, th.legend, 1.5);
    widgets::styled(
        &p,
        cx.at(26.0, 62.0),
        Align2::LEFT_TOP,
        "Six slots, each on the drone, the Keys, both, or the whole mix. Saved with the patch.",
        10.5,
        th.legend_dim,
        &th,
    );

    flow(cx, fx);
    if cx.key(1266.0, 44.0, 52.0, th.keys.grey, None, "Clear all", "fx-clear") {
        for i in 0..FX_SLOTS {
            fx["slots"][i] = fx::default_slot(0);
        }
        cx.touch_lcd("Effects", "Cleared");
    }

    let names: Vec<String> = FX_KINDS.iter().map(|k| k.name.to_string()).collect();
    let mut swap: Option<(usize, usize)> = None;
    for i in 0..FX_SLOTS {
        let x0 = 24.0 + i as f32 * (SLOT_W + SLOT_GAP);
        cx.section(x0, SLOT_Y, SLOT_W, SLOT_H, &format!("FX {}", i + 1));
        let kind = fx["slots"][i]["type"].as_str().and_then(fx::kind_index).unwrap_or(0);
        // The effect in this slot.
        let rect = Rect::from_min_size(cx.at(x0 + 12.0, SLOT_Y + 22.0), Vec2::new(SLOT_W - 24.0, 26.0));
        if let Some(k) = lcd_combo(cx.ui, rect, &format!("fx-type-{i}"), &names, kind, &th) {
            fx["slots"][i] = fx::default_slot(k);
            cx.touch_lcd(&format!("FX {}", i + 1), FX_KINDS[k].name);
        }
        if kind as u8 == NONE {
            widgets::styled(
                cx.ui.painter(),
                cx.at(x0 + SLOT_W / 2.0, SLOT_Y + SLOT_H / 2.0),
                Align2::CENTER_CENTER,
                "Empty: pick an effect",
                10.5,
                th.legend_dim,
                &th,
            );
            continue;
        }
        // Its input.
        let mut input = fx["slots"][i]["in"]
            .as_str()
            .and_then(fx::input_index)
            .unwrap_or(fx::IN_BOTH as usize);
        let labels: Vec<&str> = fx::INPUTS.iter().map(|i| i.1).collect();
        let xs: Vec<f32> = (0..4).map(|k| x0 + 34.0 + k as f32 * 44.0).collect();
        if cx.radio(
            &xs,
            SLOT_Y + 80.0,
            36.0,
            th.keys.orange,
            &format!("FX {} input", i + 1),
            &labels,
            &mut input,
        ) {
            fx["slots"][i]["in"] = json!(fx::INPUTS[input].0);
        }
        // On, and moving it earlier or later in the row.
        let on = fx["slots"][i]["on"].as_bool().unwrap_or(true);
        if cx.key(
            x0 + 40.0,
            SLOT_Y + 136.0,
            34.0,
            th.keys.yellow,
            Some(on),
            "On",
            &format!("fx-on-{i}"),
        ) {
            fx["slots"][i]["on"] = json!(!on);
            cx.touch_lcd(
                &format!("FX {} {}", i + 1, FX_KINDS[kind].name),
                if on { "OFF" } else { "ON" },
            );
        }
        if i > 0
            && cx.key(
                x0 + 120.0,
                SLOT_Y + 136.0,
                28.0,
                th.keys.cream,
                None,
                "Earlier",
                &format!("fx-l-{i}"),
            )
        {
            swap = Some((i, i - 1));
        }
        if i + 1 < FX_SLOTS
            && cx.key(
                x0 + 162.0,
                SLOT_Y + 136.0,
                28.0,
                th.keys.cream,
                None,
                "Later",
                &format!("fx-r-{i}"),
            )
        {
            swap = Some((i, i + 1));
        }
        // Its settings: up to three knobs a row.
        let params = FX_KINDS[kind].params;
        let rows: Vec<&[fx::FxParam]> = match params.len() {
            0..=3 => vec![params],
            4 => vec![&params[..2], &params[2..]],
            _ => vec![&params[..3], &params[3..]],
        };
        for (r, row) in rows.iter().enumerate() {
            let y = SLOT_Y + 210.0 + r as f32 * 98.0;
            let step = SLOT_W / row.len() as f32;
            for (k, q) in row.iter().enumerate() {
                let x = x0 + step * (k as f32 + 0.5);
                let mut v = fx["slots"][i][q.key].as_f64().unwrap_or(q.default);
                let spec = if q.log {
                    log(q.min as f32, q.max as f32, q.default)
                } else {
                    lin(q.min as f32, q.max as f32, q.default, 0.0)
                };
                let fam = match q.key {
                    "rate" => th.fam_mod,
                    "time" => th.fam_pitch,
                    _ => th.fam_tone,
                };
                let fmt: &dyn Fn(f64) -> String = match q.unit {
                    Unit::Pct => &fmt_pct,
                    Unit::Hz => &fmt_hz,
                    Unit::Sec => &fmt_sec,
                    Unit::Signed => &fmt_signed,
                };
                let name = format!("FX {} {} {}", i + 1, FX_KINDS[kind].name, q.label.to_lowercase());
                if cx.knob(x, y, SM, &name, q.label, &mut v, spec, Some(fam), fmt) {
                    fx["slots"][i][q.key] = json!(v);
                }
            }
        }
        if !on {
            // Switched off: its settings stay, dimmed.
            let veil = Rect::from_min_max(
                cx.at(x0 + 1.0, SLOT_Y + 164.0),
                cx.at(x0 + SLOT_W - 1.0, SLOT_Y + SLOT_H - 1.0),
            );
            cx.ui
                .painter()
                .rect_filled(veil, CornerRadius::same(3), th.panel.gamma_multiply(0.6));
        }
    }
    if let Some((a, b)) = swap {
        let slots = fx["slots"].as_array_mut().expect("a normalized bank has its slots");
        slots.swap(a, b);
        cx.touch_lcd(&format!("FX {}", a + 1), &format!("Moved to {}", b + 1));
    }
}

/// A slot in the flowchart.
struct Node {
    slot: usize,
    name: &'static str,
    input: u8,
    on: bool,
}

/// The signal path as a horizontal flowchart: the drone and the Keys through their slots, joining for
/// the Delay, the dry sound and the Reverb, then the Mix slots and the output.
fn flow(cx: &mut Cx, fx: &Value) {
    let th = cx.th;
    let p = cx.ui.painter().clone();
    let r = FLOW.translate(cx.o);
    let nodes: Vec<Node> = (0..FX_SLOTS)
        .filter_map(|i| {
            let s = &fx["slots"][i];
            let kind = s["type"].as_str().and_then(fx::kind_index).unwrap_or(0);
            (kind as u8 != NONE).then(|| Node {
                slot: i,
                name: FX_KINDS[kind].name,
                input: s["in"].as_str().and_then(fx::input_index).unwrap_or(2) as u8,
                on: s["on"].as_bool().unwrap_or(true),
            })
        })
        .collect();
    let pre: Vec<&Node> = nodes.iter().filter(|n| n.input != fx::IN_MIX).collect();
    let post: Vec<&Node> = nodes.iter().filter(|n| n.input == fx::IN_MIX).collect();

    // Columns, left to right: the sources, the slots on the drone and Keys, the join, Delay / Dry /
    // Reverb, the Mix slots, the output.
    let weights: Vec<f32> = std::iter::once(0.9)
        .chain(pre.iter().map(|_| 1.0))
        .chain([0.55, 1.1, 0.55])
        .chain(post.iter().map(|_| 1.0))
        .chain(std::iter::once(0.9))
        .collect();
    let unit = r.width() / weights.iter().sum::<f32>();
    let mut edges = vec![r.left()];
    for w in &weights {
        edges.push(edges.last().unwrap() + w * unit);
    }
    let centre = |c: usize| (edges[c] + edges[c + 1]) / 2.0;
    let (y_d, y_k, y_m) = (r.top() + r.height() * 0.28, r.top() + r.height() * 0.72, r.center().y);
    let (y_dl, y_rv) = (r.top() + r.height() * 0.17, r.top() + r.height() * 0.83);

    let c_drone = th.fam_tone;
    // Looks that colour every family the same still tell the two lanes apart.
    let c_keys = if th.fam_pitch == c_drone {
        th.legend_dim
    } else {
        th.fam_pitch
    };
    let c_mix = th.legend_dim;
    let line = |c: Color32| Stroke::new(2.0, c);
    let curve = |a: Pos2, b: Pos2, c: Color32| {
        let dx = (b.x - a.x) * 0.5;
        p.add(CubicBezierShape::from_points_stroke(
            [a, a + Vec2::new(dx, 0.0), b - Vec2::new(dx, 0.0), b],
            false,
            Color32::TRANSPARENT,
            line(c),
        ));
    };

    // The sources.
    let x_src = edges[1];
    for (y, label, c) in [(y_d, "Drone", c_drone), (y_k, "Keys", c_keys)] {
        p.circle_filled(Pos2::new(edges[0] + 8.0, y), 4.0, c);
        widgets::styled(
            &p,
            Pos2::new(edges[0] + 18.0, y),
            Align2::LEFT_CENTER,
            label,
            11.0,
            th.legend,
            &th,
        );
    }
    // The two lanes, straight through their slots to the join.
    let join = edges[1 + pre.len()];
    let lane_start = (edges[0] + 66.0).min(x_src);
    p.line_segment([Pos2::new(lane_start, y_d), Pos2::new(join, y_d)], line(c_drone));
    p.line_segment([Pos2::new(lane_start, y_k), Pos2::new(join, y_k)], line(c_keys));
    // They join, then split three ways: Delay, the dry sound and Reverb, then come back together.
    let x_join = centre(1 + pre.len());
    curve(Pos2::new(join, y_d), Pos2::new(x_join, y_m), c_drone);
    curve(Pos2::new(join, y_k), Pos2::new(x_join, y_m), c_keys);
    let (a, b) = (edges[2 + pre.len()], edges[3 + pre.len()]);
    let sum = centre(3 + pre.len());
    for y in [y_dl, y_rv] {
        curve(Pos2::new(x_join, y_m), Pos2::new(a + 8.0, y), c_mix);
        curve(Pos2::new(b - 8.0, y), Pos2::new(sum, y_m), c_mix);
        p.line_segment([Pos2::new(a + 8.0, y), Pos2::new(b - 8.0, y)], line(c_mix));
    }
    p.line_segment([Pos2::new(x_join, y_m), Pos2::new(sum, y_m)], line(c_mix));
    let out = centre(edges.len() - 2);
    p.line_segment([Pos2::new(sum, y_m), Pos2::new(out, y_m)], line(c_mix));
    for x in [x_join, sum] {
        p.circle_filled(Pos2::new(x, y_m), 4.0, c_mix);
    }
    let block = |x: f32, y: f32, w: f32, h: f32, title: &str, sub: &str, on: bool, accent: Color32| {
        let b = Rect::from_center_size(Pos2::new(x, y), Vec2::new(w, h));
        let fill = if th.look.hifi() { th.raised } else { th.panel };
        p.rect_filled(b, CornerRadius::same(6), fill);
        let edge = if on { accent } else { accent.gamma_multiply(0.35) };
        p.rect_stroke(b, CornerRadius::same(6), Stroke::new(1.5, edge), StrokeKind::Inside);
        let ink = if on {
            th.legend
        } else {
            th.legend_dim.gamma_multiply(0.7)
        };
        let (ty, sy) = if sub.is_empty() {
            (b.center().y, 0.0)
        } else {
            (b.center().y - 6.0, b.center().y + 8.0)
        };
        widgets::styled(
            &p,
            Pos2::new(b.center().x, ty),
            Align2::CENTER_CENTER,
            title,
            11.0,
            ink,
            &th,
        );
        if !sub.is_empty() {
            widgets::styled(
                &p,
                Pos2::new(b.center().x, sy),
                Align2::CENTER_CENTER,
                sub,
                9.0,
                th.legend_dim,
                &th,
            );
        }
    };
    block((a + b) / 2.0, y_dl, (b - a) - 16.0, 26.0, "Delay", "", true, c_mix);
    block((a + b) / 2.0, y_rv, (b - a) - 16.0, 26.0, "Reverb", "", true, c_mix);
    widgets::styled(
        &p,
        Pos2::new((a + b) / 2.0, y_m - 9.0),
        Align2::CENTER_CENTER,
        "Dry",
        9.0,
        th.legend_dim,
        &th,
    );
    // The slots on the drone and the Keys: a Both slot spans the two lanes.
    for (k, n) in pre.iter().enumerate() {
        let x = centre(1 + k);
        let w = unit - 14.0;
        let sub = format!("FX {}", n.slot + 1);
        match n.input {
            fx::IN_DRONE => block(x, y_d, w, 32.0, n.name, &sub, n.on, c_drone),
            fx::IN_KEYS => block(x, y_k, w, 32.0, n.name, &sub, n.on, c_keys),
            _ => block(x, y_m, w, y_k - y_d + 26.0, n.name, &sub, n.on, th.legend),
        }
    }
    for (k, n) in post.iter().enumerate() {
        let x = centre(4 + pre.len() + k);
        block(
            x,
            y_m,
            unit - 14.0,
            32.0,
            n.name,
            &format!("FX {}", n.slot + 1),
            n.on,
            c_mix,
        );
    }
    // Volume and out.
    let xo = centre(edges.len() - 2);
    block(xo, y_m, unit * 0.9 - 10.0, 32.0, "Out", "Volume", true, th.legend);
}
