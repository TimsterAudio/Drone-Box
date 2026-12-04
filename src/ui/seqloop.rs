//! The panel's side of the sequencer and the looper (the engine plays both; see
//! `drone_core::seq` and `drone_core::looper`).
//!
//! - **Sequencer:** the patch's `sequencer` is compiled and sent to the engine whenever it changes.
//!   While the sequencer plays, the values its lanes hold are copied back into the patch, so the knobs
//!   move. Recording writes what you touch into the current pattern: a control's lane is overwritten
//!   from where you took hold of it to where you are (touch automation), and Keys notes are added where
//!   you play them, quantised.
//! - **Looper:** the app's looper settings (not part of patches) become `LooperParams`; a track's buffer
//!   is allocated here when it first records, and kept here too, for drawing and exporting.

use crate::audio::{Cmd, Running};
use drone_core::expr::{PlatePos, PLATES};
use drone_core::looper::{self, LoopBuf, LooperParams, Sync, TrackParams, TRACKS};
use drone_core::params;
use drone_core::seq::{self, SeqData, QUANTS};
use drone_core::Patch;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// A Keys note as the panel played it, for recording.
#[derive(Clone, Copy, Debug)]
pub enum NoteLog {
    /// Note id, Keys position (with any octaves above folded in), pressure, pitch (Hz).
    On(u32, usize, f64, f64),
    /// A held note slid (to this pitch) or was pressed harder or softer.
    Move(u32, f64, f64),
    Off(u32),
}

/// A looper track's settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackSettings {
    pub level: f64,
    pub pan: f64,
    pub half: bool,
    pub reverse: bool,
    pub decay: f64,
    /// Record the audio input rather than the synth.
    pub input: bool,
}

impl Default for TrackSettings {
    fn default() -> Self {
        TrackSettings {
            level: 0.8,
            pan: 0.0,
            half: false,
            reverse: false,
            decay: 1.0,
            input: false,
        }
    }
}

/// The looper's settings, remembered with the app's (loops themselves aren't: export them as WAVs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoopSettings {
    /// 0 Free, 1 Master, 2 Bars.
    pub sync: u8,
    pub monitor: f64,
    /// Added to the measured input latency, in milliseconds (or the whole of it, if `auto` is off).
    pub offset_ms: f64,
    pub auto_latency: bool,
    /// The longest loop, in seconds.
    pub max_secs: u32,
    pub tracks: [TrackSettings; TRACKS],
}

impl Default for LoopSettings {
    fn default() -> Self {
        LoopSettings {
            sync: 1,
            monitor: 0.0,
            offset_ms: 0.0,
            auto_latency: true,
            max_secs: 60,
            tracks: [TrackSettings::default(); TRACKS],
        }
    }
}

pub const MAX_SECS: [u32; 4] = [30, 60, 120, 300];
pub const SYNCS: [&str; 3] = ["Free", "Master", "Bars"];

impl LoopSettings {
    pub fn sync(&self) -> Sync {
        match self.sync {
            0 => Sync::Free,
            2 => Sync::Bars,
            _ => Sync::Master,
        }
    }
}

/// A control being recorded: when it was last touched, and where.
struct Touch {
    at: f64,
    pos: f64,
    pattern: usize,
    /// The last point kept (thinning continuous moves to one point every 40 ms).
    kept: f64,
}

/// A note being recorded: its pattern, where it is there, when it started and at what pitch, and when
/// its last move was kept (seconds after it started).
struct RecNote {
    pattern: usize,
    t: f64,
    pos: usize,
    oct: i64,
    started: f64,
    hz: f64,
    last_move: f64,
    /// The last move kept: cents and pressure (a hand held still adds nothing).
    last: (f64, f64),
}

impl RecNote {
    /// This note in its pattern.
    fn find<'a>(&self, patch: &'a mut Patch) -> Option<&'a mut Value> {
        patch.sequencer["patterns"][self.pattern]["notes"]
            .as_array_mut()?
            .iter_mut()
            .rev()
            .find(|n| {
                n["t"].as_f64() == Some(self.t)
                    && n["pos"].as_u64() == Some(self.pos as u64)
                    && n["oct"].as_i64() == Some(self.oct)
            })
    }
}

#[derive(Default)]
pub struct SeqLoop {
    /// Recording (the sequencer's Rec).
    pub rec: bool,
    /// Take: recording runs on past the pattern's end, and the pattern becomes as long as the take.
    pub take: bool,
    /// The take being recorded: its pattern, and how far it has got (beats).
    taking: Option<(usize, f64)>,
    /// What was last sent to the engine.
    sent: Option<Value>,
    sent_loop: Option<LooperParams>,
    touches: HashMap<usize, Touch>,
    notes: HashMap<u32, RecNote>,
    /// Lanes the panel has just been told about (by index), and when a hand was last on each control.
    held: HashMap<usize, f64>,
    /// Each track's buffer (the engine has it too).
    pub bufs: [Option<Arc<LoopBuf>>; TRACKS],
    /// A pattern copied, for Paste.
    pub clip: Option<Value>,
    /// Where the plates were held last frame.
    last_plates: [PlatePos; PLATES],
}

impl SeqLoop {
    /// Send the engine the sequencer (when the patch's changed) and the looper settings (when they
    /// changed). `force` resends both (a new audio output).
    pub fn sync(&mut self, patch: &Patch, ls: &LoopSettings, audio: &mut Running, force: bool) {
        if force {
            self.sent = None;
            self.sent_loop = None;
            self.bufs = Default::default();
        }
        if self.sent.as_ref() != Some(&patch.sequencer) {
            self.sent = Some(patch.sequencer.clone());
            audio.send(Cmd::Seq(Box::new(SeqData::from_value(&patch.sequencer))));
        }
        let lp = self.looper_params(ls, audio);
        if self.sent_loop != Some(lp) {
            self.sent_loop = Some(lp);
            audio.send(Cmd::LoopParams(lp));
        }
    }

    /// The input's latency in frames: as measured (the two streams' delays and the frames waiting
    /// between them) plus the offset, or the offset alone.
    pub fn latency_ms(ls: &LoopSettings, audio: &Running) -> f64 {
        use std::sync::atomic::Ordering::Relaxed;
        let sh = &audio.shared;
        let measured = if ls.auto_latency && matches!(audio.input, Ok(Some(_))) {
            (sh.in_delay_us.load(Relaxed) + sh.out_delay_us.load(Relaxed)) as f64 / 1000.0
                + sh.in_fill.load(Relaxed) as f64 / audio.rate * 1000.0
        } else {
            0.0
        };
        // Round to whole milliseconds, so small jitter doesn't keep resending the settings.
        (measured + ls.offset_ms).max(0.0).round()
    }

    fn looper_params(&self, ls: &LoopSettings, audio: &Running) -> LooperParams {
        let mut p = LooperParams {
            sync: ls.sync(),
            monitor: ls.monitor,
            latency: (Self::latency_ms(ls, audio) / 1000.0 * audio.rate) as usize,
            ..Default::default()
        };
        for (t, s) in p.tracks.iter_mut().zip(ls.tracks.iter()) {
            *t = TrackParams {
                level: s.level,
                pan: s.pan,
                half: s.half,
                reverse: s.reverse,
                decay: s.decay,
                input: s.input,
            };
        }
        p
    }

    // ------------------------------------------------------------ sequencer

    /// Copy the lanes' values into the patch while the sequencer plays (not for controls in your hand).
    pub fn mirror(&mut self, patch: &mut Patch, audio: &Running, now: f64) {
        use std::sync::atomic::Ordering::Relaxed;
        if !audio.shared.seq_playing.load(Relaxed) {
            return;
        }
        let all = params::all();
        for (i, slot) in audio.shared.lanes.iter().enumerate() {
            let v = f64::from_bits(slot.load(Relaxed));
            if v.is_nan() || self.held.get(&i).is_some_and(|t| now - t < 0.5) {
                continue;
            }
            let d = &all[i];
            if (d.get(patch) - v).abs() > 1e-9 {
                d.set(patch, v);
            }
        }
    }

    /// Where the sequencer's Play / Stop lane has the drone, while it plays one (not just after your
    /// own press).
    pub fn lane_play(&self, audio: &Running) -> Option<bool> {
        use std::sync::atomic::Ordering::Relaxed;
        let i = params::by_id("drone.play")?;
        if !audio.shared.seq_playing.load(Relaxed) || self.held.get(&i).is_some_and(|t| crate::ui::app::now() - t < 0.5)
        {
            return None;
        }
        let v = f64::from_bits(audio.shared.lanes.get(i)?.load(Relaxed));
        (!v.is_nan()).then_some(v >= 0.5)
    }

    /// A control was touched (by its panel name). While playing, its lane stands back; while
    /// recording, its new value is written into the lane.
    pub fn touched(&mut self, name: &str, patch: &mut Patch, audio: &mut Running, now: f64) {
        let Some(i) = params::by_name(name) else { return };
        let v = params::all()[i].get(patch);
        self.touch_param(i, v, patch, audio, now);
    }

    /// Your hands on the plates, every frame: while the sequencer plays, a plate you hold stands its
    /// lanes back, and while it records, the plate's pressed, height and sideways go into them.
    pub fn plates(&mut self, at: &[PlatePos; PLATES], patch: &mut Patch, audio: &mut Running, now: f64) {
        let last = std::mem::replace(&mut self.last_plates, *at);
        if !audio.shared.seq().0 {
            return;
        }
        for (i, (p, was)) in at.iter().zip(last).enumerate() {
            if !p.on && !was.on {
                continue;
            }
            let [on, y, x] = params::plate_params(i);
            self.touch_param(on, if p.on { 1.0 } else { 0.0 }, patch, audio, now);
            if p.on {
                self.touch_param(y, p.y, patch, audio, now);
                self.touch_param(x, p.x, patch, audio, now);
            }
        }
    }

    /// Parameter `i` was moved to `v` (see `touched`).
    pub fn touch_param(&mut self, i: usize, v: f64, patch: &mut Patch, audio: &mut Running, now: f64) {
        let (playing, pattern, pos, _) = audio.shared.seq();
        if !playing {
            return;
        }
        self.held.insert(i, now);
        audio.send(Cmd::SeqHold(i));
        if !self.rec {
            return;
        }
        let d = &params::all()[i];
        write_lane(
            patch,
            pattern,
            &d.id,
            d.discrete,
            pos,
            v,
            self.touches.get(&i),
            now,
            bps(patch),
        );
        let fresh = self
            .touches
            .get(&i)
            .is_none_or(|t| now - t.at > 0.4 || t.pattern != pattern);
        let kept = match self.touches.get(&i) {
            Some(t) if !fresh && !d.discrete && (pos - t.kept) / bps(patch) < 0.04 && pos >= t.kept => t.kept,
            _ => pos,
        };
        self.touches.insert(
            i,
            Touch {
                at: now,
                pos,
                pattern,
                kept,
            },
        );
    }

    /// Keys notes played while recording go into the current pattern.
    pub fn notes(&mut self, log: &[NoteLog], patch: &mut Patch, audio: &Running, now: f64) {
        let (playing, pattern, pos, _) = audio.shared.seq();
        if !(self.rec && playing) {
            self.notes.clear();
            return;
        }
        let (q, bps) = (quant(patch), bps(patch));
        for e in log {
            match *e {
                NoteLog::On(id, pos_k, p, hz) => {
                    let (mut k, mut oct) = (pos_k, 0);
                    while k > 24 {
                        k -= 12;
                        oct += 1;
                    }
                    let pat = &mut patch.sequencer["patterns"][pattern];
                    let len = pat["len"].as_f64().unwrap_or(16.0);
                    let mut t = pos;
                    if q > 0.0 {
                        t = ((t / q).round() * q) % len;
                    }
                    let t = (t * 1e4).round() / 1e4;
                    if let Some(notes) = pat["notes"].as_array_mut() {
                        let at = notes.partition_point(|n| n["t"].as_f64().unwrap_or(0.0) <= t);
                        notes.insert(
                            at,
                            json!({"t": t, "d": if q > 0.0 { q } else { 0.25 }, "pos": k, "oct": oct,
                                   "v": (p * 1000.0).round() / 1000.0}),
                        );
                    }
                    self.notes.insert(
                        id,
                        RecNote {
                            pattern,
                            t,
                            pos: k,
                            oct,
                            started: now,
                            hz,
                            last_move: f64::NEG_INFINITY,
                            last: (0.0, (p * 1000.0).round() / 1000.0),
                        },
                    );
                }
                NoteLog::Move(id, hz, p) => {
                    // Kept every 30 ms at most: the engine glides between them.
                    let Some(r) = self.notes.get_mut(&id) else { continue };
                    let since = now - r.started;
                    if since - r.last_move < 0.03 {
                        continue;
                    }
                    let cents = (1200.0 * (hz.max(1.0) / r.hz.max(1.0)).log2() * 10.0).round() / 10.0;
                    let p = (p * 1e3).round() / 1e3;
                    if (cents, p) == r.last {
                        continue;
                    }
                    r.last_move = since;
                    r.last = (cents, p);
                    let mv = json!([(since * bps * 1e4).round() / 1e4, cents, p]);
                    if let Some(n) = r.find(patch) {
                        if n["m"].as_array().is_none_or(|m| m.len() < seq::MAX_MOVES) {
                            if !n["m"].is_array() {
                                n["m"] = json!([]);
                            }
                            if let Some(m) = n["m"].as_array_mut() {
                                m.push(mv);
                            }
                        }
                    }
                }
                NoteLog::Off(id) => {
                    let Some(r) = self.notes.remove(&id) else { continue };
                    let len = patch.sequencer["patterns"][r.pattern]["len"].as_f64().unwrap_or(16.0);
                    let mut d = (now - r.started) * bps;
                    if q > 0.0 {
                        d = (d / q).round().max(1.0) * q;
                    }
                    let d = (d.clamp(0.02, len) * 1e4).round() / 1e4;
                    if let Some(n) = r.find(patch) {
                        n["d"] = json!(d);
                    }
                }
            }
        }
    }

    /// Keep a take going (call every frame): while Rec and Take are on and the sequencer plays, the
    /// pattern runs on to the longest length; when the take ends it's cut to the bar after where it got
    /// to (a "bar" of 4 s in Free time). Returns the take's length when one has just ended.
    pub fn take(&mut self, patch: &mut Patch, playing: bool, pattern: usize, pos: f64) -> Option<f64> {
        match self.taking {
            None if self.rec && self.take && playing => {
                let pat = &mut patch.sequencer["patterns"][pattern];
                pat["len"] = json!(seq::MAX_LEN);
                self.taking = Some((pattern, pos));
                None
            }
            Some((k, _)) if self.rec && self.take && playing && k == pattern => {
                self.taking = Some((k, pos));
                None
            }
            Some((k, got)) => {
                // Ended (or the pattern changed under it).
                self.taking = None;
                let len = ((got.max(0.01) / 4.0).ceil() * 4.0).clamp(4.0, seq::MAX_LEN);
                set_len(&mut patch.sequencer["patterns"][k], len);
                Some(len)
            }
            None => None,
        }
    }

    /// When recording stops: drop points a straight line already describes, to keep patches small.
    pub fn tidy(&mut self, patch: &mut Patch) {
        self.touches.clear();
        self.notes.clear();
        for k in 0..seq::NUM_PATTERNS {
            let Some(lanes) = patch.sequencer["patterns"][k]["lanes"].as_object_mut() else {
                continue;
            };
            for (id, pts) in lanes.iter_mut() {
                let Some(i) = params::by_id(id) else { continue };
                let d = &params::all()[i];
                if d.discrete {
                    continue;
                }
                if let Some(arr) = pts.as_array_mut() {
                    simplify(arr, d);
                }
            }
        }
    }

    // ------------------------------------------------------------ looper

    /// Press a track's loop key: on an empty track, first give it a buffer.
    pub fn loop_record(&mut self, k: usize, ls: &LoopSettings, audio: &mut Running) {
        let st = audio.shared.tracks[k].get();
        if st.state == looper::State::Empty && self.bufs[k].is_none() {
            let frames = (ls.max_secs as f64 * audio.rate) as usize;
            let buf = LoopBuf::new(frames);
            self.bufs[k] = Some(buf.clone());
            audio.send(Cmd::LoopBuffer(k, buf));
        }
        audio.send(Cmd::LoopAction(k, looper::Action::Record));
    }

    pub fn loop_clear(&mut self, k: usize, audio: &mut Running) {
        audio.send(Cmd::LoopAction(k, looper::Action::Clear));
        // The engine sends its own handle back to be freed; this one goes now.
        self.bufs[k] = None;
    }
}

/// Where the sequencer's lanes hold the plates (none while it's stopped).
pub fn lane_plates(audio: &Running) -> [PlatePos; PLATES] {
    use std::sync::atomic::Ordering::Relaxed;
    let mut out = [PlatePos::default(); PLATES];
    if !audio.shared.seq_playing.load(Relaxed) {
        return out;
    }
    let get = |k: usize| audio.shared.lanes.get(k).map(|s| f64::from_bits(s.load(Relaxed)));
    for (i, o) in out.iter_mut().enumerate() {
        let [on, y, x] = params::plate_params(i);
        let v = |k| get(k).filter(|v| !v.is_nan());
        *o = PlatePos {
            on: v(on).is_some_and(|v| v >= 0.5),
            y: v(y).unwrap_or(0.0),
            x: v(x).unwrap_or(0.0),
        };
    }
    out
}

/// Set a pattern's length, dropping what falls past its end.
pub fn set_len(p: &mut Value, len: f64) {
    p["len"] = json!(len);
    if let Some(n) = p["notes"].as_array_mut() {
        n.retain(|n| n["t"].as_f64().unwrap_or(0.0) < len);
    }
    if let Some(lanes) = p["lanes"].as_object_mut() {
        for pts in lanes.values_mut() {
            if let Some(a) = pts.as_array_mut() {
                a.retain(|q| q[0].as_f64().unwrap_or(0.0) <= len);
            }
        }
        lanes.retain(|_, v| v.as_array().is_some_and(|a| !a.is_empty()));
    }
}

/// Beats per second in the patch's sequencer time.
pub fn bps(patch: &Patch) -> f64 {
    if patch.sequencer["time"].as_str() == Some("free") {
        1.0
    } else {
        patch.sequencer["bpm"].as_f64().unwrap_or(90.0) / 60.0
    }
}

/// The quantise grid, in beats (0: off). Free time doesn't quantise.
pub fn quant(patch: &Patch) -> f64 {
    if patch.sequencer["time"].as_str() == Some("free") {
        return 0.0;
    }
    let id = patch.sequencer["quant"].as_str().unwrap_or("16");
    QUANTS.iter().find(|q| q.0 == id).map_or(0.25, |q| q.2)
}

/// Write one recorded value into a lane at `pos` (touch automation: points since the last write are
/// replaced; at a fresh touch, the lane's old value is held up to here first).
#[allow(clippy::too_many_arguments)]
fn write_lane(
    patch: &mut Patch,
    pattern: usize,
    id: &str,
    discrete: bool,
    pos: f64,
    v: f64,
    last: Option<&Touch>,
    now: f64,
    bps: f64,
) {
    let pat = &mut patch.sequencer["patterns"][pattern];
    let len = pat["len"].as_f64().unwrap_or(16.0);
    if !pat["lanes"].is_object() {
        pat["lanes"] = json!({});
    }
    let lane = pat["lanes"]
        .as_object_mut()
        .expect("just made sure")
        .entry(id.to_string())
        .or_insert_with(|| json!([]));
    let Some(pts) = lane.as_array_mut() else { return };
    let t = |p: &Value| p[0].as_f64().unwrap_or(0.0);
    let fresh = last.is_none_or(|l| now - l.at > 0.4 || l.pattern != pattern);
    let def = params::by_id(id).map(|i| &params::all()[i]);
    if fresh {
        if let (Some(d), false, true) = (def, discrete, !pts.is_empty()) {
            let cur: Vec<(f64, f64)> = pts.iter().map(|p| (t(p), p[1].as_f64().unwrap_or(0.0))).collect();
            let old = seq::lane_value(d, &cur, pos);
            insert(pts, (pos - 0.001).max(0.0), old);
        }
    } else if let Some(l) = last {
        if pos >= l.pos {
            pts.retain(|p| !(t(p) > l.pos && t(p) <= pos));
        } else {
            // Wrapped round the loop.
            pts.retain(|p| (t(p) <= l.pos || t(p) > len) && t(p) > pos);
        }
        // Thin a continuous move to a point every 40 ms: a closer one replaces the last.
        if !discrete && pos >= l.kept && (pos - l.kept) / bps < 0.04 {
            if let Some(i) = pts.iter().rposition(|p| t(p) > l.kept && t(p) <= pos) {
                pts.remove(i);
            }
        }
    }
    insert(pts, pos, v);
}

fn insert(pts: &mut Vec<Value>, t: f64, v: f64) {
    let t = (t * 1e4).round() / 1e4;
    let at = pts.partition_point(|p| p[0].as_f64().unwrap_or(0.0) < t);
    let pt = json!([t, params::to_json(v)]);
    if pts.get(at).is_some_and(|p| p[0].as_f64() == Some(t)) {
        pts[at] = pt;
    } else {
        pts.insert(at, pt);
    }
}

/// Drop points that a straight line through their neighbours already describes (within 0.4% of the
/// control's travel).
fn simplify(pts: &mut Vec<Value>, d: &params::ParamDef) {
    if pts.len() < 3 {
        return;
    }
    let p = |v: &Value| (v[0].as_f64().unwrap_or(0.0), d.to_pos(v[1].as_f64().unwrap_or(0.0)));
    let mut keep = vec![pts[0].clone()];
    for i in 1..pts.len() - 1 {
        let (a, b, c) = (p(keep.last().expect("starts with one")), p(&pts[i]), p(&pts[i + 1]));
        let f = (b.0 - a.0) / (c.0 - a.0).max(1e-9);
        if (a.1 + (c.1 - a.1) * f - b.1).abs() > 0.004 {
            keep.push(pts[i].clone());
        }
    }
    keep.push(pts[pts.len() - 1].clone());
    *pts = keep;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch() -> Patch {
        Patch::default()
    }

    #[test]
    fn touch_automation_overwrites_from_where_you_took_hold() {
        let mut p = patch();
        let id = "master.volume";
        p.sequencer["patterns"][0]["lanes"] = json!({id: [[0.0, 0.1], [2.0, 0.1], [3.0, 0.9]]});
        // Take hold at beat 1 and move to beat 2.5: the old points in between go, the old value is held
        // up to the start.
        write_lane(&mut p, 0, id, false, 1.0, 0.5, None, 0.0, 1.5);
        let t1 = Touch {
            at: 0.0,
            pos: 1.0,
            pattern: 0,
            kept: 1.0,
        };
        write_lane(&mut p, 0, id, false, 2.5, 0.7, Some(&t1), 0.1, 1.5);
        let lane = &p.sequencer["patterns"][0]["lanes"][id];
        let ts: Vec<f64> = lane
            .as_array()
            .unwrap()
            .iter()
            .map(|q| q[0].as_f64().unwrap())
            .collect();
        assert_eq!(ts, vec![0.0, 0.999, 1.0, 2.5, 3.0]);
    }

    #[test]
    fn simplify_drops_points_on_a_line() {
        let d = &params::all()[params::by_id("master.volume").unwrap()];
        let mut pts: Vec<Value> = (0..=10).map(|k| json!([k as f64, k as f64 / 10.0])).collect();
        pts.push(json!([11.0, 0.0]));
        simplify(&mut pts, d);
        assert_eq!(pts.len(), 3, "{pts:?}");
    }
}
