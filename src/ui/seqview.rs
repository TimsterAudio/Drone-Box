//! The Sequencer section of the Play view: transport, patterns and timing on the left, the pattern's
//! timeline (notes and lanes) as an LED screen on the right.

use super::controls::*;
use super::seqloop::{quant, set_len, SeqLoop};
use super::theme::*;
use super::widgets::{self, lcd_combo};
use crate::audio::{Cmd, Running};
use drone_core::params;
use drone_core::seq::{self, NUM_PATTERNS, QUANTS};
use drone_core::Patch;
use egui::{Align2, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{json, Value};

/// The section's height, at its smallest: its window can be taller, and the extra goes to the
/// timeline (most of it to the lanes).
pub const HEIGHT: f32 = 300.0;
const PATS: [&str; NUM_PATTERNS] = ["A", "B", "C", "D", "E", "F", "G", "H"];
/// Pattern lengths, in bars.
const BARS: [f64; 12] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0];
/// A lane's height: at least this, and up to the most when there's room for every lane.
const LANE_H: f32 = 24.0;
const LANE_MAX: f32 = 48.0;

/// What the section keeps between frames.
#[derive(Default)]
pub struct SeqView {
    /// The lane list's scroll (in lanes) and the lane shown highlighted.
    scroll: usize,
    sel: Option<String>,
    /// A note being dragged: its index, and whether by its end (to change its length).
    drag: Option<(usize, bool)>,
}

/// What the app should do after drawing.
#[derive(Default)]
pub struct SeqOut {
    /// Start the drone (the sequencer's Play starts it too).
    pub start_drone: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    cx: &mut Cx,
    y: f32,
    height: f32,
    patch: &mut Patch,
    sl: &mut SeqLoop,
    view: &mut SeqView,
    audio: Option<&mut Running>,
    keys_two: bool,
) -> SeqOut {
    let mut out = SeqOut::default();
    let height = height.max(HEIGHT);
    cx.section(54.0, y, 1812.0, height, "Sequencer");
    let th = cx.th;
    let (playing, play_pat, pos, queued) = audio.as_ref().map_or((false, 0, 0.0, None), |a| a.shared.seq());
    let mut cmds: Vec<Cmd> = Vec::new();
    if let Some(len) = sl.take(patch, playing, play_pat, pos) {
        let free = patch.sequencer["time"].as_str() == Some("free");
        let what = if free {
            format!("{} s", len)
        } else {
            format!("{} bars", len / 4.0)
        };
        cx.touch_lcd("Sequencer take", &what);
    }
    let sq = &mut patch.sequencer;
    let chosen = sq["pattern"].as_u64().unwrap_or(0) as usize;
    // While it plays, the pattern on screen is the one playing.
    let cur = if playing { play_pat } else { chosen };

    // Row 1: Play, Rec, patterns, Chain.
    if cx.key(104.0, y + 46.0, 40.0, th.keys.red, Some(playing), "Play", "seq-play") {
        if playing {
            cmds.push(Cmd::SeqStop);
            if sl.rec {
                sl.rec = false;
            }
            cx.touch_lcd("Sequencer", "STOP");
        } else {
            cmds.push(Cmd::SeqPlay);
            out.start_drone = true;
            cx.touch_lcd("Sequencer", "PLAY");
        }
    }
    if cx.key(154.0, y + 46.0, 40.0, th.keys.red, Some(sl.rec), "Rec", "seq-rec") {
        sl.rec = !sl.rec;
        cx.touch_lcd("Sequencer record", if sl.rec { "ON" } else { "OFF" });
    }
    for (k, name) in PATS.iter().enumerate() {
        let x = 204.0 + k as f32 * 28.0;
        let filled = !seq::pattern_empty(&sq["patterns"][k]);
        let lit = k == cur || (queued == Some(k) && (cx.ui.input(|i| i.time) * 4.0) as i64 % 2 == 0);
        if cx.key(
            x,
            y + 46.0,
            24.0,
            th.keys.orange,
            Some(lit),
            name,
            &format!("seq-pat-{k}"),
        ) {
            sq["pattern"] = json!(k);
            cmds.push(Cmd::SeqQueue(k));
            cx.touch_lcd(
                "Sequencer pattern",
                &format!("{name}{}", if playing { " next" } else { "" }),
            );
        }
        if filled {
            cx.ui
                .painter()
                .circle_filled(cx.at(x + 9.0, y + 37.0), 2.0, th.legend_dim);
        }
    }
    let chain = sq["chain"].as_bool().unwrap_or(false);
    if cx.key(
        204.0 + 8.0 * 28.0 + 20.0,
        y + 46.0,
        34.0,
        th.keys.yellow,
        Some(chain),
        "Chain",
        "seq-chain",
    ) {
        sq["chain"] = json!(!chain);
        cx.touch_lcd("Sequencer chain", if chain { "OFF" } else { "ON" });
    }

    // Row 2: Time, Tempo, Bars.
    cx.group_label(124.0, y + 84.0, "Time");
    let free = sq["time"].as_str() == Some("free");
    let mut t = free as usize;
    if cx.radio(
        &[104.0, 144.0],
        y + 120.0,
        34.0,
        th.keys.cream,
        "Sequencer time",
        &["Tempo", "Free"],
        &mut t,
    ) {
        sq["time"] = json!(if t == 1 { "free" } else { "tempo" });
    }
    let mut bpm = sq["bpm"].as_f64().unwrap_or(90.0);
    if cx.knob(
        240.0,
        y + 116.0,
        SM,
        "Sequencer tempo",
        "Tempo",
        &mut bpm,
        lin(20.0, 300.0, 90.0, 1.0),
        None,
        &|v| format!("{v:.0} BPM"),
    ) {
        sq["bpm"] = json!(bpm.round());
    }
    let len = sq["patterns"][cur]["len"].as_f64().unwrap_or(16.0);
    // A take's length needn't be one of the steps: show it as it is until the knob moves.
    let exact = BARS.iter().position(|b| (b * 4.0 - len).abs() < 1e-6);
    let mut b = exact.unwrap_or_else(|| BARS.iter().position(|b| b * 4.0 >= len).unwrap_or(BARS.len() - 1));
    let shown = b;
    let bars_of = move |k: usize| {
        if exact.is_none() && k == shown {
            len / 4.0
        } else {
            BARS[k]
        }
    };
    if cx.knob_steps(
        320.0,
        y + 116.0,
        SM,
        "Sequencer length",
        "Length",
        &mut b,
        BARS.len(),
        3,
        None,
        &|k| {
            if free {
                format!("{} s", bars_of(k) * 4.0)
            } else {
                format!("{} bars", bars_of(k))
            }
        },
        &|k| {
            if free {
                format!("{}S", bars_of(k) * 4.0)
            } else {
                format!("{}", bars_of(k))
            }
        },
    ) {
        set_len(&mut sq["patterns"][cur], BARS[b] * 4.0);
    }

    // Take: a recording runs on as one long performance, rather than round the pattern.
    if cx.key(
        404.0,
        y + 120.0,
        34.0,
        th.keys.yellow,
        Some(sl.take),
        "Take",
        "seq-take",
    ) {
        sl.take = !sl.take;
        cx.touch_lcd("Sequencer take", if sl.take { "ON" } else { "OFF" });
    }

    // Row 3: Quantise.
    cx.group_label(200.0, y + 182.0, "Quantise notes");
    let qs: Vec<&str> = QUANTS.iter().map(|q| q.1).collect();
    let mut qi = QUANTS
        .iter()
        .position(|q| Some(q.0) == sq["quant"].as_str())
        .unwrap_or(3);
    let xs: Vec<f32> = (0..QUANTS.len()).map(|k| 120.0 + k as f32 * 40.0).collect();
    if cx.radio(&xs, y + 216.0, 32.0, th.keys.cream, "Sequencer quantise", &qs, &mut qi) {
        sq["quant"] = json!(QUANTS[qi].0);
    }

    // Row 4: Copy, Paste, Clear, and a lane to draw.
    if cx.key(104.0, y + 262.0, 38.0, th.keys.grey, None, "Copy", "seq-copy") {
        sl.clip = Some(sq["patterns"][cur].clone());
        cx.touch_lcd("Sequencer", &format!("Copied {}", PATS[cur]));
    }
    if cx.key(150.0, y + 262.0, 38.0, th.keys.grey, None, "Paste", "seq-paste") {
        if let Some(c) = sl.clip.clone() {
            sq["patterns"][cur] = c;
            cx.touch_lcd("Sequencer", &format!("Pasted into {}", PATS[cur]));
        }
    }
    if cx.key(196.0, y + 262.0, 38.0, th.keys.grey, None, "Clear", "seq-clear") {
        sq["patterns"][cur] = seq::empty_pattern(len / 4.0);
        cx.touch_lcd("Sequencer", &format!("Cleared {}", PATS[cur]));
    }
    let mut names = vec!["+ Lane…".to_string()];
    names.extend(params::all().iter().map(|d| d.name.clone()));
    let rect = Rect::from_min_size(cx.at(250.0, y + 250.0), Vec2::new(250.0, 24.0));
    if let Some(i) = lcd_combo(cx.ui, rect, "seq-add-lane", &names, 0, &th) {
        if i > 0 {
            let d = &params::all()[i - 1];
            let v = d.get(patch);
            let lanes = &mut patch.sequencer["patterns"][cur]["lanes"];
            if lanes.get(&d.id).is_none() {
                lanes[&d.id] = json!([[0.0, params::to_json(v)]]);
            }
            view.sel = Some(d.id.clone());
            cx.touch_lcd("Lane added", &d.name);
        }
    }

    // The timeline.
    let screen = Rect::from_min_max(cx.at(540.0, y + 22.0), cx.at(1850.0, y + height - 14.0));
    timeline(cx, screen, patch, cur, playing.then_some(pos), view, keys_two);

    if let Some(a) = audio {
        for c in cmds {
            a.send(c);
        }
    }
    out
}

/// Change a pattern's length, dropping notes and points beyond it.
/// Snap a beat to the quantise grid (or to a 1/16 when it's off, for clicks).
fn snap(t: f64, q: f64) -> f64 {
    let q = if q > 0.0 { q } else { 0.25 };
    (t / q).floor() * q
}

fn timeline(
    cx: &mut Cx,
    r: Rect,
    patch: &mut Patch,
    cur: usize,
    playhead: Option<f64>,
    view: &mut SeqView,
    keys_two: bool,
) {
    let th = cx.th;
    let d = th.display;
    let p = cx.ui.painter().clone();
    widgets::display_glass(&p, r, &th);
    let q = quant(patch);
    let free = patch.sequencer["time"].as_str() == Some("free");
    let pat = &mut patch.sequencer["patterns"][cur];
    let len = pat["len"].as_f64().unwrap_or(16.0).max(0.25);
    let name_w = 150.0;
    let (x0, x1) = (r.left() + name_w, r.right() - 8.0);
    let tx = |t: f64| x0 + (t / len) as f32 * (x1 - x0);
    let xt = |x: f32| ((x - x0) / (x1 - x0)) as f64 * len;
    let ink = d.ink;
    let dim = d.dim;
    let txt = |s: &str, at: Pos2, align: Align2, c: Color32| {
        let f = if d.paper {
            font(F_CHIVO, 10.0)
        } else {
            font(F_MONO, 11.0)
        };
        widgets::text(&p, at, align, s, f, c, 0.2);
    };

    // Ruler: bars (Tempo) or seconds (Free).
    let ruler = Rect::from_min_max(Pos2::new(x0, r.top() + 4.0), Pos2::new(x1, r.top() + 20.0));
    let step = if len > 64.0 {
        16.0
    } else if len > 16.0 {
        4.0
    } else {
        1.0
    };
    let mut t = 0.0;
    while t < len + 1e-9 {
        let x = tx(t);
        let major = (t / 4.0).fract().abs() < 1e-9;
        p.line_segment(
            [
                Pos2::new(x, ruler.bottom() - if major { 8.0 } else { 4.0 }),
                Pos2::new(x, ruler.bottom()),
            ],
            Stroke::new(1.0, if major { ink } else { dim }),
        );
        if major && t < len {
            let label = if free {
                format!("{}s", t as i64)
            } else {
                format!("{}", (t / 4.0) as i64 + 1)
            };
            txt(&label, Pos2::new(x + 3.0, ruler.top()), Align2::LEFT_TOP, ink);
        }
        t += step;
    }
    txt(
        &format!(
            "{}  {}",
            PATS[cur],
            if free {
                format!("{len} s")
            } else {
                format!("{} bars", len / 4.0)
            }
        ),
        Pos2::new(r.left() + 10.0, r.top() + 6.0),
        Align2::LEFT_TOP,
        ink,
    );

    // The note grid: one row per Keys position, the octave on top.
    let rows = if keys_two { 25 } else { 13 };
    // The notes get a fifth of any height beyond the smallest; the lanes get the rest.
    let grid_h = 132.0 + ((r.height() - (HEIGHT - 36.0)) * 0.2).clamp(0.0, 120.0);
    let grid = Rect::from_min_max(Pos2::new(x0, r.top() + 24.0), Pos2::new(x1, r.top() + 24.0 + grid_h));
    let row_h = grid.height() / rows as f32;
    let ry = |pos: usize| grid.bottom() - (pos.min(rows - 1) as f32 + 1.0) * row_h;
    txt(
        "NOTES",
        Pos2::new(r.left() + 10.0, grid.top() + 2.0),
        Align2::LEFT_TOP,
        dim,
    );
    for k in 0..rows {
        if k % 12 == 0 {
            p.line_segment(
                [Pos2::new(x0, ry(k) + row_h), Pos2::new(x1, ry(k) + row_h)],
                Stroke::new(1.0, dim.gamma_multiply(0.6)),
            );
        }
    }
    let grid_step = if q > 0.0 { q } else { 0.25 };
    if (x1 - x0) / (len / grid_step) as f32 > 6.0 {
        let mut t = 0.0;
        while t < len {
            let x = tx(t);
            p.line_segment(
                [Pos2::new(x, grid.top()), Pos2::new(x, grid.bottom())],
                Stroke::new(1.0, dim.gamma_multiply(0.35)),
            );
            t += grid_step;
        }
    }
    let notes: Vec<(f64, f64, usize, i64, f64)> = pat["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| {
            (
                n["t"].as_f64().unwrap_or(0.0),
                n["d"].as_f64().unwrap_or(0.25),
                n["pos"].as_u64().unwrap_or(0) as usize,
                n["oct"].as_i64().unwrap_or(0),
                n["v"].as_f64().unwrap_or(0.8),
            )
        })
        .collect();
    let note_rect = |n: &(f64, f64, usize, i64, f64)| {
        Rect::from_min_max(
            Pos2::new(tx(n.0), ry(n.2) + 1.0),
            Pos2::new(tx((n.0 + n.1).min(len)).max(tx(n.0) + 3.0), ry(n.2) + row_h - 1.0),
        )
    };
    for n in &notes {
        let nr = note_rect(n);
        p.rect_filled(
            nr,
            CornerRadius::same(1),
            lerp_colour(dim, ink, 0.35 + 0.65 * n.4 as f32),
        );
        if n.3 != 0 && row_h >= 8.0 {
            txt(
                &format!("{:+}", n.3),
                nr.left_center() + Vec2::new(2.0, 0.0),
                Align2::LEFT_CENTER,
                d.bg,
            );
        }
    }
    // Editing notes: click to add, click a note to delete it, drag to move, drag its end to resize.
    let resp = cx
        .ui
        .interact(grid, Id::new(("seq-grid", cur)), Sense::click_and_drag());
    if let Some(at) = resp.interact_pointer_pos() {
        let hit = notes.iter().position(|n| note_rect(n).expand(1.0).contains(at));
        let row = (((grid.bottom() - at.y) / row_h).floor().max(0.0) as usize).min(rows - 1);
        if resp.drag_started() {
            view.drag = hit.map(|i| (i, at.x > note_rect(&notes[i]).right() - 5.0));
        }
        if resp.dragged() {
            if let Some((i, end)) = view.drag {
                if let Some(n) = pat["notes"].get_mut(i) {
                    if end {
                        let d =
                            (snap(xt(at.x), q) + grid_step - n["t"].as_f64().unwrap_or(0.0)).max(grid_step.min(0.25));
                        n["d"] = json!(d.min(len));
                    } else {
                        n["t"] = json!(snap(xt(at.x), q).clamp(0.0, len - grid_step.min(len)));
                        n["pos"] = json!(row);
                    }
                }
            }
        }
        if resp.drag_stopped() {
            view.drag = None;
            sort_notes(pat);
        }
        if resp.clicked() {
            match hit {
                Some(i) => {
                    if let Some(a) = pat["notes"].as_array_mut() {
                        a.remove(i);
                    }
                }
                None => {
                    let t = snap(xt(at.x), q).clamp(0.0, len - 0.01);
                    if let Some(a) = pat["notes"].as_array_mut() {
                        a.push(json!({"t": t, "d": grid_step, "pos": row, "oct": 0, "v": 0.8}));
                    }
                    sort_notes(pat);
                }
            }
        }
    }

    // Lanes: one per control, named on the left; drag to draw, Shift + drag to rub out.
    let lanes_top = grid.bottom() + 8.0;
    let ids: Vec<String> = pat["lanes"]
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    let room = r.bottom() - 6.0 - lanes_top;
    let lane_h = (room / ids.len().max(1) as f32).clamp(LANE_H, LANE_MAX);
    let visible = ((room / lane_h).floor() as usize).max(1);
    if ids.is_empty() {
        txt(
            "LANES: RECORD A CONTROL (REC + PLAY), OR ADD ONE WITH + LANE",
            Pos2::new(r.left() + 10.0, lanes_top + 4.0),
            Align2::LEFT_TOP,
            dim,
        );
    }
    let lanes_rect = Rect::from_min_max(Pos2::new(r.left(), lanes_top), Pos2::new(r.right(), r.bottom()));
    if pointer_over(cx.ui, lanes_rect) {
        let w = widgets::wheel(cx.ui);
        if w < 0.0 {
            view.scroll = (view.scroll + 1).min(ids.len().saturating_sub(visible));
        } else if w > 0.0 {
            view.scroll = view.scroll.saturating_sub(1);
        }
    }
    view.scroll = view.scroll.min(ids.len().saturating_sub(visible));
    let mut remove: Option<String> = None;
    for (row, id) in ids.iter().enumerate().skip(view.scroll).take(visible) {
        let ly = lanes_top + (row - view.scroll) as f32 * lane_h;
        let lr = Rect::from_min_max(Pos2::new(x0, ly), Pos2::new(x1, ly + lane_h - 3.0));
        let def = params::by_id(id).map(|i| &params::all()[i]);
        let name = def.map_or(id.as_str(), |d| d.name.as_str());
        let selected = view.sel.as_deref() == Some(id.as_str());
        let col = if selected {
            lerp_colour(ink, Color32::WHITE, 0.25)
        } else {
            ink
        };
        p.rect_filled(
            lr,
            CornerRadius::same(1),
            dim.gamma_multiply(if selected { 0.45 } else { 0.22 }),
        );
        let short: String = name.chars().take(20).collect();
        txt(
            &short.to_uppercase(),
            Pos2::new(r.left() + 22.0, lr.center().y),
            Align2::LEFT_CENTER,
            col,
        );
        let xr = Rect::from_center_size(Pos2::new(r.left() + 10.0, lr.center().y), Vec2::splat(14.0));
        let xresp = cx.ui.interact(xr, Id::new(("seq-lane-x", cur, id)), Sense::click());
        txt(
            "×",
            xr.center(),
            Align2::CENTER_CENTER,
            if xresp.hovered() { Color32::WHITE } else { dim },
        );
        if xresp.clicked() {
            remove = Some(id.clone());
        }
        let Some(def) = def else { continue };
        let pts: Vec<(f64, f64)> = pat["lanes"][id]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|q| Some((q[0].as_f64()?, q[1].as_f64()?)))
            .collect();
        if !pts.is_empty() {
            let vy = |v: f64| lr.bottom() - 2.0 - def.to_pos(v) as f32 * (lr.height() - 4.0);
            let mut line = Vec::new();
            let n = ((x1 - x0) / 3.0) as usize;
            for k in 0..=n {
                let t = len * k as f64 / n as f64;
                line.push(Pos2::new(tx(t), vy(seq::lane_value(def, &pts, t))));
            }
            p.add(egui::Shape::line(line, Stroke::new(1.5, col)));
            for (t, v) in &pts {
                p.circle_filled(Pos2::new(tx(*t), vy(*v)), 1.8, col);
            }
        }
        let resp = cx
            .ui
            .interact(lr, Id::new(("seq-lane", cur, id)), Sense::click_and_drag());
        if resp.clicked() || resp.drag_started() {
            view.sel = Some(id.clone());
        }
        if let Some(at) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
            let t = xt(at.x).clamp(0.0, len);
            let shift = cx.ui.input(|i| i.modifiers.shift);
            let v = def.from_pos(((lr.bottom() - 2.0 - at.y) / (lr.height() - 4.0)) as f64);
            if let Some(a) = pat["lanes"][id].as_array_mut() {
                // Clear a small window round the pointer, then (unless rubbing out) put a point there.
                let w = len / ((x1 - x0) as f64 / 4.0);
                a.retain(|q| (q[0].as_f64().unwrap_or(0.0) - t).abs() > w);
                if !shift {
                    let at = a.partition_point(|q| q[0].as_f64().unwrap_or(0.0) < t);
                    a.insert(at, json!([(t * 1e4).round() / 1e4, params::to_json(v)]));
                }
            }
            cx.touch_lcd(&format!("Lane {}", def.name), &format!("{v:.3}"));
        }
    }
    if ids.len() > visible {
        txt(
            &format!(
                "{}–{} OF {} LANES · SCROLL",
                view.scroll + 1,
                (view.scroll + visible).min(ids.len()),
                ids.len()
            ),
            Pos2::new(r.left() + 10.0, r.bottom() - 4.0),
            Align2::LEFT_BOTTOM,
            dim,
        );
    }
    if let Some(id) = remove {
        if let Some(o) = pat["lanes"].as_object_mut() {
            o.remove(&id);
        }
        cx.touch_lcd("Lane deleted", &id);
    }
    // Empty lanes go (a lane rubbed out entirely).
    if let Some(o) = pat["lanes"].as_object_mut() {
        o.retain(|_, v| v.as_array().is_some_and(|a| !a.is_empty()));
    }

    // The playhead.
    if let Some(pos) = playhead {
        let x = tx(pos.min(len));
        let c = if d.paper { th.accent } else { Color32::WHITE };
        p.line_segment(
            [Pos2::new(x, r.top() + 4.0), Pos2::new(x, r.bottom() - 4.0)],
            Stroke::new(1.5, c),
        );
    }
}

/// Whether the pointer is over `rect` (in this ui's layer). Unlike `Ui::rect_contains_pointer`, this
/// works on a layer with a transform of its own (a section in its own window): egui only finds its own
/// areas under the pointer, so it never reports one of those.
fn pointer_over(ui: &egui::Ui, rect: Rect) -> bool {
    let to_global = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or_default();
    let rect = (to_global * rect).intersect(to_global * ui.clip_rect());
    ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| rect.contains(p))
}

fn sort_notes(pat: &mut Value) {
    if let Some(a) = pat["notes"].as_array_mut() {
        a.sort_by(|x, y| {
            x["t"]
                .as_f64()
                .unwrap_or(0.0)
                .total_cmp(&y["t"].as_f64().unwrap_or(0.0))
        });
    }
}
