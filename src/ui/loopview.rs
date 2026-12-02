//! The Looper section of the Play view: the looper's settings on the left, then four track strips,
//! each with its waveform on an LED screen, its keys and its knobs.

use super::controls::*;
use super::seqloop::{LoopSettings, SeqLoop, MAX_SECS, SYNCS};
use super::theme::*;
use super::widgets;
use crate::audio::{Cmd, Running};
use drone_core::looper::{self, State, TRACKS};
use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

/// The section's height.
pub const HEIGHT: f32 = 262.0;

/// What the app should do after drawing.
#[derive(Default)]
pub struct LoopOut {
    pub export: bool,
}

pub fn draw(cx: &mut Cx, y: f32, ls: &mut LoopSettings, sl: &mut SeqLoop, audio: Option<&mut Running>) -> LoopOut {
    let mut out = LoopOut::default();
    cx.section(54.0, y, 1812.0, HEIGHT, "Looper");
    let th = cx.th;
    let Some(audio) = audio else {
        cx.legend(
            960.0,
            y + HEIGHT / 2.0,
            "The looper needs an audio output: Audio › Setup",
        );
        return out;
    };

    // Settings: Sync, Max length, Monitor, input latency, Export.
    cx.group_label(140.0, y + 26.0, "Sync");
    let mut sync = ls.sync as usize;
    if cx.radio(
        &[96.0, 136.0, 176.0],
        y + 62.0,
        32.0,
        th.keys.cream,
        "Looper sync",
        &SYNCS,
        &mut sync,
    ) {
        ls.sync = sync as u8;
    }
    let mut mi = MAX_SECS.iter().position(|m| *m == ls.max_secs).unwrap_or(1);
    if cx.knob_steps(
        260.0,
        y + 56.0,
        SM,
        "Looper longest loop",
        "Longest",
        &mut mi,
        MAX_SECS.len(),
        1,
        None,
        &|k| format!("{} s (new loops)", MAX_SECS[k]),
        &|k| format!("{} S", MAX_SECS[k]),
    ) {
        ls.max_secs = MAX_SECS[mi];
    }
    let input = &audio.input;
    let in_peak = audio.shared.take_in_peak();
    let in_name = match input {
        Ok(Some(n)) => n.clone(),
        Ok(None) => "No input: Audio › Setup".into(),
        Err(e) => e.clone(),
    };
    cx.knob(
        96.0,
        y + 142.0,
        SM,
        "Looper input monitor",
        "Monitor",
        &mut ls.monitor,
        lin(0.0, 1.0, 0.0, 0.0),
        None,
        &fmt_pct,
    );
    let lat = SeqLoop::latency_ms(ls, audio);
    cx.knob(
        156.0,
        y + 142.0,
        SM,
        "Looper input offset",
        "Offset",
        &mut ls.offset_ms,
        lin(-50.0, 200.0, 0.0, 1.0),
        None,
        &|v| format!("{v:+.0} ms"),
    );
    if cx.key(
        212.0,
        y + 136.0,
        30.0,
        th.keys.grey,
        Some(ls.auto_latency),
        "Auto",
        "loop-auto-lat",
    ) {
        ls.auto_latency = !ls.auto_latency;
        cx.touch_lcd(
            "Input latency",
            if ls.auto_latency {
                "Measured + offset"
            } else {
                "Offset only"
            },
        );
    }
    // The input's name, level and the latency recordings are moved by.
    let p = cx.ui.painter().clone();
    let info = Rect::from_min_size(cx.at(74.0, y + 204.0), Vec2::new(222.0, 44.0));
    widgets::display_glass(&p, info, &th);
    let f = if th.display.paper {
        font(F_HANKEN, 11.0)
    } else {
        font(F_MONO, 11.0)
    };
    let short: String = in_name.chars().take(28).collect();
    widgets::text(
        &p,
        info.left_top() + Vec2::new(8.0, 5.0),
        Align2::LEFT_TOP,
        &short,
        f.clone(),
        th.display.ink,
        0.2,
    );
    widgets::text(
        &p,
        info.left_top() + Vec2::new(8.0, 24.0),
        Align2::LEFT_TOP,
        &format!("LATENCY {lat:.0} MS"),
        f,
        th.display.ink,
        0.2,
    );
    let meter = Rect::from_min_size(info.right_top() + Vec2::new(-64.0, 27.0), Vec2::new(56.0, 8.0));
    p.rect_filled(meter, CornerRadius::same(1), th.display.dim);
    let w = ((in_peak.max(1e-6).log10() * 20.0 + 48.0) / 48.0).clamp(0.0, 1.0);
    p.rect_filled(
        Rect::from_min_size(meter.min, Vec2::new(meter.width() * w, meter.height())),
        CornerRadius::same(1),
        if in_peak > 0.9 { th.led } else { th.display.ink },
    );
    if cx.key(266.0, y + 136.0, 42.0, th.keys.cream, None, "Export", "loop-export") {
        out.export = true;
    }

    // The tracks.
    let master = (0..TRACKS).map(|k| audio.shared.tracks[k].get().len).find(|&n| n > 0);
    for k in 0..TRACKS {
        let x0 = 340.0 + k as f32 * 380.0;
        strip(cx, x0, y, k, ls, sl, audio, master);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn strip(
    cx: &mut Cx,
    x0: f32,
    y: f32,
    k: usize,
    ls: &mut LoopSettings,
    sl: &mut SeqLoop,
    audio: &mut Running,
    master: Option<usize>,
) {
    let th = cx.th;
    let st = audio.shared.tracks[k].get();
    let name = format!("Loop {}", k + 1);
    if k > 0 {
        cx.ui.painter().line_segment(
            [cx.at(x0 - 10.0, y + 20.0), cx.at(x0 - 10.0, y + HEIGHT - 14.0)],
            Stroke::new(1.0, th.frame),
        );
    }
    // The waveform screen.
    let screen = Rect::from_min_size(cx.at(x0, y + 22.0), Vec2::new(360.0, 76.0));
    let p = cx.ui.painter().clone();
    widgets::display_glass(&p, screen, &th);
    let d = th.display;
    let f = if d.paper {
        font(F_HANKEN_SEMI, 11.0)
    } else {
        font(F_MONO, 12.0)
    };
    let state = match st.state {
        State::Empty => "EMPTY",
        State::Armed => "WAITING FOR THE BAR",
        State::Recording => "RECORDING",
        State::Closing => "CLOSING",
        State::Playing => "PLAYING",
        State::Overdub => "OVERDUB",
        State::Stopped => "STOPPED",
    };
    widgets::text(
        &p,
        screen.left_top() + Vec2::new(8.0, 5.0),
        Align2::LEFT_TOP,
        &name.to_uppercase(),
        f.clone(),
        d.ink,
        0.4,
    );
    widgets::text(
        &p,
        screen.right_top() + Vec2::new(-8.0, 5.0),
        Align2::RIGHT_TOP,
        state,
        f.clone(),
        d.ink,
        0.4,
    );
    let rate = audio.rate;
    let secs = |n: usize| n as f64 / rate;
    let wave = Rect::from_min_max(screen.min + Vec2::new(6.0, 22.0), screen.max - Vec2::new(6.0, 14.0));
    if let Some(buf) = &sl.bufs[k] {
        let (frames, show) = match st.state {
            State::Recording | State::Closing | State::Armed => (st.recorded.max(1), st.recorded),
            _ => (st.len.max(1), st.len),
        };
        // Scale the recording so far against the master length (or 10 s), so it grows across.
        let span = match st.state {
            State::Recording | State::Closing => master.unwrap_or((rate * 10.0) as usize).max(frames),
            _ => frames,
        };
        let cols = wave.width() as usize;
        let mid = wave.center().y;
        for c in 0..cols {
            let a = c * span / cols;
            let b = ((c + 1) * span / cols).min(show);
            if a >= show {
                break;
            }
            let pk = buf.peak(st.layer, a, b.max(a + 1)).min(1.0);
            let h = (pk * wave.height() * 0.5).max(0.5);
            let x = wave.left() + c as f32 + 0.5;
            p.line_segment(
                [Pos2::new(x, mid - h), Pos2::new(x, mid + h)],
                Stroke::new(1.0, d.ink.gamma_multiply(0.75)),
            );
        }
        if matches!(st.state, State::Playing | State::Overdub | State::Stopped) && st.len > 0 {
            let x = wave.left() + st.pos as f32 / st.len as f32 * wave.width();
            let c = match (st.state, d.paper) {
                (State::Overdub, _) => th.led,
                (_, true) => th.accent,
                _ => Color32::WHITE,
            };
            p.line_segment(
                [Pos2::new(x, wave.top()), Pos2::new(x, wave.bottom())],
                Stroke::new(1.5, c),
            );
        }
    }
    let foot = match st.state {
        State::Empty => "PRESS REC".to_string(),
        State::Recording | State::Closing => format!("{:.1} S", secs(st.recorded)),
        _ => format!(
            "{:.2} S{}",
            secs(st.len),
            master
                .filter(|m| *m != st.len)
                .map_or(String::new(), |m| format!(" · {:.2}× MASTER", st.len as f64 / m as f64))
        ),
    };
    let small = if d.paper {
        font(F_CHIVO, 9.5)
    } else {
        font(F_MONO, 10.0)
    };
    widgets::text(
        &p,
        screen.left_bottom() + Vec2::new(8.0, -3.0),
        Align2::LEFT_BOTTOM,
        &foot,
        small,
        d.ink.gamma_multiply(0.8),
        0.2,
    );

    // Keys: Rec (Dub), Play / Stop, Undo, Clear.
    let rec_label = match st.state {
        State::Empty | State::Armed => "Rec",
        State::Recording | State::Closing => "Close",
        State::Overdub => "Done",
        _ => "Dub",
    };
    let recording = matches!(
        st.state,
        State::Recording | State::Closing | State::Overdub | State::Armed
    );
    let ky = y + 128.0;
    if cx.key(
        x0 + 24.0,
        ky,
        40.0,
        th.keys.red,
        Some(recording),
        rec_label,
        &format!("loop-rec-{k}"),
    ) {
        sl.loop_record(k, ls, audio);
        cx.touch_lcd(&name, rec_label);
    }
    let playing = matches!(st.state, State::Playing | State::Overdub);
    if cx.key(
        x0 + 74.0,
        ky,
        40.0,
        th.keys.orange,
        Some(playing),
        "Play",
        &format!("loop-play-{k}"),
    ) {
        audio.send(Cmd::LoopAction(k, looper::Action::PlayStop));
        cx.touch_lcd(&name, if playing { "Stop" } else { "Play" });
    }
    if cx.key(
        x0 + 124.0,
        ky,
        40.0,
        th.keys.cream,
        Some(st.can_undo),
        "Undo",
        &format!("loop-undo-{k}"),
    ) {
        audio.send(Cmd::LoopAction(k, looper::Action::Undo));
        cx.touch_lcd(&name, "Undo / redo");
    }
    if cx.key(
        x0 + 174.0,
        ky,
        40.0,
        th.keys.grey,
        None,
        "Clear",
        &format!("loop-clear-{k}"),
    ) {
        sl.loop_clear(k, audio);
        cx.touch_lcd(&name, "Cleared");
    }
    let t = &mut ls.tracks[k];
    // Source, half speed, reverse.
    let mut src = t.input as usize;
    if cx.radio(
        &[x0 + 24.0, x0 + 64.0],
        y + 186.0,
        34.0,
        th.keys.yellow,
        &format!("{name} source"),
        &["Synth", "Input"],
        &mut src,
    ) {
        t.input = src == 1;
    }
    if cx.key(
        x0 + 124.0,
        y + 186.0,
        40.0,
        th.keys.cream,
        Some(t.half),
        "Half",
        &format!("loop-half-{k}"),
    ) {
        t.half = !t.half;
        cx.touch_lcd(&format!("{name} speed"), if t.half { "Half" } else { "Normal" });
    }
    if cx.key(
        x0 + 174.0,
        y + 186.0,
        40.0,
        th.keys.cream,
        Some(t.reverse),
        "Rev",
        &format!("loop-rev-{k}"),
    ) {
        t.reverse = !t.reverse;
        cx.touch_lcd(
            &format!("{name} direction"),
            if t.reverse { "Reverse" } else { "Forward" },
        );
    }
    // Level, Pan, Decay.
    let kx = |i: usize| x0 + 238.0 + i as f32 * 48.0;
    let mut level = t.level;
    if cx.knob(
        kx(0),
        ky + 14.0,
        SM,
        &format!("{name} level"),
        "Level",
        &mut level,
        lin(0.0, 1.0, 0.8, 0.0),
        None,
        &fmt_pct,
    ) {
        t.level = level;
    }
    let mut pan = t.pan;
    if cx.knob(
        kx(1),
        ky + 14.0,
        SM,
        &format!("{name} pan"),
        "Pan",
        &mut pan,
        lin(-1.0, 1.0, 0.0, 0.0),
        None,
        &fmt_pan,
    ) {
        t.pan = pan;
    }
    let mut decay = t.decay;
    if cx.knob(
        kx(2),
        ky + 14.0,
        SM,
        &format!("{name} decay"),
        "Keep",
        &mut decay,
        lin(0.0, 1.0, 1.0, 0.0),
        Some(th.fam_mod),
        &fmt_pct,
    ) {
        t.decay = decay;
    }
}
