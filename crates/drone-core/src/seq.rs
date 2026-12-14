//! The sequencer: eight patterns of Keys notes and control lanes, played by the engine against the
//! Transport, sample-accurately and whether or not the panel is drawing.
//!
//! In the patch it's `sequencer` (native only; the browser version's own `seq` is kept untouched):
//!
//! ```json
//! {"time": "tempo", "bpm": 90, "quant": "16", "chain": false, "pattern": 0,
//!  "patterns": [{"len": 16,
//!                "notes": [{"t": 0, "d": 1, "pos": 0, "oct": 0, "v": 0.8}],
//!                "lanes": {"filter.cutoff": [[0, 800], [8, 3000]]}}, …eight]}
//! ```
//!
//! Times and lengths are in beats (in Free time a beat is a second). A note's `pos` is a Keys position
//! (0–24: the 13 intervals, then the 12 above) and `oct` extra octaves; `v` is its pressure. A note can
//! carry `m`, what the hand did while holding it: `[[beats in, cents from its pitch, pressure], …]`
//! (slides and pressing harder or softer). Lanes are
//! keyed by parameter id (`crate::params`); a lane glides between its points (holds, for discrete
//! controls), and before its first point it holds its last (patterns loop).
//!
//! The panel owns the patch and records and edits it; it compiles it into [`SeqData`] (plain numbers,
//! built off the audio thread) for the engine, which plays it with a [`Sequencer`].

use crate::params::{self, ParamDef};
use serde_json::{json, Map, Value};

pub const NUM_PATTERNS: usize = 8;
/// The longest pattern, in beats (512 bars: a long take, 22¾ minutes at 90 BPM, 1 h 42 at 20).
pub const MAX_LEN: f64 = 2048.0;
/// The most notes in a pattern, and points in a lane (a point every 40 ms for the longest take).
const MAX_NOTES: usize = 16_384;
const MAX_POINTS: usize = 160_000;
/// The most moves one note keeps.
pub const MAX_MOVES: usize = 1024;
/// Quantise grids: (id, name, beats; 0 for off).
pub const QUANTS: [(&str, &str, f64); 5] = [
    ("off", "Off", 0.0),
    ("4", "1/4", 1.0),
    ("8", "1/8", 0.5),
    ("16", "1/16", 0.25),
    ("32", "1/32", 0.125),
];

fn num(v: &Value, or: f64) -> f64 {
    v.as_f64().filter(|x| x.is_finite()).unwrap_or(or)
}

fn round4(x: f64) -> Value {
    json!((x * 1e4).round() / 1e4)
}

/// An empty pattern, `bars` long.
pub fn empty_pattern(bars: f64) -> Value {
    json!({"len": bars * 4.0, "notes": [], "lanes": {}})
}

/// The sequencer in a new patch: eight empty four-bar patterns at 90 BPM.
pub fn default_value() -> Value {
    json!({"time": "tempo", "bpm": 90, "quant": "16", "chain": false, "pattern": 0,
           "patterns": (0..NUM_PATTERNS).map(|_| empty_pattern(4.0)).collect::<Vec<_>>()})
}

/// Check a loaded sequencer the patch way: anything missing or damaged takes its default, values are
/// clamped, notes and points are sorted. Lanes for parameters this version doesn't know are kept.
pub fn normalize(v: &Value) -> Value {
    let mut d = default_value();
    if v["time"].as_str() == Some("free") {
        d["time"] = json!("free");
    }
    d["bpm"] = json!(num(&v["bpm"], 90.0).clamp(20.0, 300.0));
    if let Some(q) = v["quant"].as_str().filter(|q| QUANTS.iter().any(|x| x.0 == *q)) {
        d["quant"] = json!(q);
    }
    d["chain"] = json!(v["chain"].as_bool().unwrap_or(false));
    d["pattern"] = json!((num(&v["pattern"], 0.0).round() as i64).clamp(0, NUM_PATTERNS as i64 - 1));
    if let Some(pats) = v["patterns"].as_array() {
        for (i, p) in pats.iter().take(NUM_PATTERNS).enumerate() {
            d["patterns"][i] = clean_pattern(p);
        }
    }
    d
}

fn clean_pattern(p: &Value) -> Value {
    let len = num(&p["len"], 16.0).clamp(0.25, MAX_LEN);
    let mut notes: Vec<Value> = Vec::new();
    for n in p["notes"].as_array().into_iter().flatten() {
        if notes.len() >= MAX_NOTES {
            break;
        }
        let t = num(&n["t"], -1.0);
        if !(0.0..len).contains(&t) {
            continue;
        }
        let d = num(&n["d"], 0.25).clamp(0.01, len);
        let mut note = json!({
            "t": (t * 1e4).round() / 1e4,
            "d": round4(d),
            "pos": (num(&n["pos"], 0.0).round() as i64).clamp(0, 24),
            "oct": (num(&n["oct"], 0.0).round() as i64).clamp(-3, 3),
            "v": round4(num(&n["v"], 0.8).clamp(0.0, 1.0)),
        });
        let mut moves: Vec<[f64; 3]> = n["m"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let a = m.as_array()?;
                let (dt, c, v) = (a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?);
                (dt.is_finite() && c.is_finite() && v.is_finite() && (0.0..=d).contains(&dt)).then_some([
                    dt,
                    c.clamp(-4800.0, 4800.0),
                    v.clamp(0.0, 1.0),
                ])
            })
            .take(MAX_MOVES)
            .collect();
        moves.sort_by(|a, b| a[0].total_cmp(&b[0]));
        if !moves.is_empty() {
            note["m"] = Value::Array(
                moves
                    .into_iter()
                    .map(|[dt, c, v]| {
                        json!([
                            (dt * 1e4).round() / 1e4,
                            (c * 10.0).round() / 10.0,
                            (v * 1e3).round() / 1e3
                        ])
                    })
                    .collect(),
            );
        }
        notes.push(note);
    }
    notes.sort_by(|a, b| num(&a["t"], 0.0).total_cmp(&num(&b["t"], 0.0)));
    let mut lanes = Map::new();
    if let Some(obj) = p["lanes"].as_object() {
        for (id, pts) in obj {
            let def = params::by_id(id).map(|i| &params::all()[i]);
            let mut clean: Vec<(f64, f64)> = pts
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|pt| {
                    let a = pt.as_array()?;
                    let (t, v) = (a.first()?.as_f64()?, a.get(1)?.as_f64()?);
                    (t.is_finite() && v.is_finite() && (0.0..=len).contains(&t))
                        .then(|| (t, def.map_or(v, |d| d.clamp(v))))
                })
                .take(MAX_POINTS)
                .collect();
            clean.sort_by(|a, b| a.0.total_cmp(&b.0));
            if !clean.is_empty() {
                lanes.insert(
                    id.clone(),
                    Value::Array(
                        clean
                            .into_iter()
                            .map(|(t, v)| json!([(t * 1e4).round() / 1e4, v]))
                            .collect(),
                    ),
                );
            }
        }
    }
    json!({"len": len, "notes": notes, "lanes": lanes})
}

/// Whether a pattern has anything in it.
pub fn pattern_empty(p: &Value) -> bool {
    p["notes"].as_array().is_none_or(|n| n.is_empty()) && p["lanes"].as_object().is_none_or(|l| l.is_empty())
}

// ---------------------------------------------------------------- compiled, for the engine

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub t: f64,
    pub d: f64,
    pub pos: u8,
    pub oct: f64,
    pub v: f64,
    /// Its moves: `Pattern::moves[first..first + count]`.
    pub first: u32,
    pub count: u32,
}

/// A move within a held note: beats after it started, cents from its pitch, pressure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub dt: f64,
    pub cents: f64,
    pub v: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    /// Index in `params::all()`.
    pub param: usize,
    /// (beat, value), sorted.
    pub pts: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pattern {
    pub len: f64,
    pub notes: Vec<Note>,
    pub moves: Vec<Move>,
    pub lanes: Vec<Lane>,
}

impl Pattern {
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.lanes.is_empty()
    }
}

/// Everything the engine plays, as plain data. Built by the panel (it allocates), sent to the audio
/// thread, and sent back to be freed.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SeqData {
    pub free: bool,
    pub bpm: f64,
    pub chain: bool,
    /// The pattern the panel has chosen (where Play starts).
    pub pattern: usize,
    pub patterns: Vec<Pattern>,
}

impl SeqData {
    /// From a patch's (normalized) `sequencer`.
    pub fn from_value(v: &Value) -> SeqData {
        let patterns = (0..NUM_PATTERNS)
            .map(|i| {
                let p = &v["patterns"][i];
                let mut moves = Vec::new();
                let notes = p["notes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|n| {
                        let first = moves.len() as u32;
                        for m in n["m"].as_array().into_iter().flatten().take(MAX_MOVES) {
                            moves.push(Move {
                                dt: num(&m[0], 0.0),
                                cents: num(&m[1], 0.0),
                                v: num(&m[2], 0.8),
                            });
                        }
                        Note {
                            t: num(&n["t"], 0.0),
                            d: num(&n["d"], 0.25),
                            pos: num(&n["pos"], 0.0) as u8,
                            oct: num(&n["oct"], 0.0),
                            v: num(&n["v"], 0.8),
                            first,
                            count: moves.len() as u32 - first,
                        }
                    })
                    .collect();
                let lanes = p["lanes"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(id, pts)| {
                        Some(Lane {
                            param: params::by_id(id)?,
                            pts: pts
                                .as_array()?
                                .iter()
                                .filter_map(|pt| Some((pt[0].as_f64()?, pt[1].as_f64()?)))
                                .collect(),
                        })
                    })
                    .filter(|l| !l.pts.is_empty())
                    .collect();
                Pattern {
                    len: num(&p["len"], 16.0).clamp(0.25, MAX_LEN),
                    notes,
                    moves,
                    lanes,
                }
            })
            .collect();
        SeqData {
            free: v["time"].as_str() == Some("free"),
            bpm: num(&v["bpm"], 90.0).clamp(20.0, 300.0),
            chain: v["chain"].as_bool().unwrap_or(false),
            pattern: (num(&v["pattern"], 0.0) as usize).min(NUM_PATTERNS - 1),
            patterns,
        }
    }
}

/// The index of the last point at or before `t`, if any.
fn find(pts: &[(f64, f64)], t: f64) -> Option<usize> {
    let n = pts.partition_point(|p| p.0 <= t);
    n.checked_sub(1)
}

/// A lane's value at `t`: gliding between points (in the control's own proportion), holding for
/// discrete controls, and before the first point holding the last (the pattern loops).
pub fn lane_value(def: &ParamDef, pts: &[(f64, f64)], t: f64) -> f64 {
    match find(pts, t) {
        None => pts[pts.len() - 1].1,
        Some(i) if def.discrete || i + 1 == pts.len() => pts[i].1,
        Some(i) => {
            let (a, b) = (pts[i], pts[i + 1]);
            let f = ((t - a.0) / (b.0 - a.0).max(1e-9)).clamp(0.0, 1.0);
            def.from_pos(def.to_pos(a.1) + (def.to_pos(b.1) - def.to_pos(a.1)) * f)
        }
    }
}

// ---------------------------------------------------------------- playing, in the engine

/// The most sequencer notes sounding at once (more are skipped).
pub const MAX_ON: usize = 64;
/// The most events in one sample.
const MAX_EVENTS: usize = 128;
/// Lanes are read this often (in samples): about 750 times a second at 48 kHz.
const LANE_EVERY: u32 = 64;
/// Sequencer note ids have this bit set, so they never clash with the panel's.
pub const ID_BIT: u32 = 0x8000_0000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    NoteOn {
        id: u32,
        pos: u8,
        oct: f64,
        v: f64,
    },
    NoteOff(u32),
    /// A held note slid or was pressed harder or softer: its pitch is now `cents` from where it started.
    NoteMove {
        id: u32,
        pos: u8,
        oct: f64,
        cents: f64,
        v: f64,
    },
    /// A lane moved a parameter (an index in `params::all()`).
    Param(usize, f64),
}

/// A note the sequencer is playing.
#[derive(Clone, Copy, Debug, Default)]
struct On {
    id: u32,
    /// The beat to stop at, and the beat it started.
    end: f64,
    start: f64,
    pos: u8,
    oct: f64,
    /// Its moves still to come: `moves[next..last]` in the pattern it came from.
    pattern: usize,
    next: u32,
    last: u32,
}

pub struct Sequencer {
    data: Option<Box<SeqData>>,
    pub playing: bool,
    /// The pattern playing, and the position in it (beats).
    pub pattern: usize,
    pub pos: f64,
    /// The pattern to play after this one.
    pub queued: Option<usize>,
    next_note: usize,
    /// Sounding notes, on the `abs` clock.
    on: [On; MAX_ON],
    n_on: usize,
    abs: f64,
    ids: u32,
    /// Per parameter: the sample until which a hand on the control holds its lane, and the value last
    /// sent.
    hold: Box<[u64]>,
    last: Box<[f64]>,
    now: u64,
    lane_count: u32,
    pub events: [Event; MAX_EVENTS],
    pub n_events: usize,
}

impl Sequencer {
    /// Allocates per-parameter state: build it off the audio thread.
    pub fn new() -> Sequencer {
        let n = params::count();
        Sequencer {
            data: None,
            playing: false,
            pattern: 0,
            pos: 0.0,
            queued: None,
            next_note: 0,
            on: [On::default(); MAX_ON],
            n_on: 0,
            abs: 0.0,
            ids: 0,
            hold: vec![0; n].into_boxed_slice(),
            last: vec![f64::NAN; n].into_boxed_slice(),
            now: 0,
            lane_count: 0,
            events: [Event::NoteOff(0); MAX_EVENTS],
            n_events: 0,
        }
    }

    pub fn data(&self) -> Option<&SeqData> {
        self.data.as_deref()
    }

    /// New patterns (as edited or loaded). Playing carries on from where it is. Returns the old data, to
    /// be freed off the audio thread.
    pub fn set_data(&mut self, d: Box<SeqData>) -> Option<Box<SeqData>> {
        if !self.playing {
            self.pattern = d.pattern;
        }
        let old = self.data.replace(d);
        self.seek_notes();
        // The patterns changed under the notes playing: they hold where they are.
        for o in self.on.iter_mut() {
            o.next = o.last;
        }
        old
    }

    fn current(&self) -> Option<&Pattern> {
        self.data.as_ref().and_then(|d| d.patterns.get(self.pattern))
    }

    /// Point the next note at the first one not yet reached.
    fn seek_notes(&mut self) {
        let pos = self.pos;
        self.next_note = self.current().map_or(0, |p| p.notes.partition_point(|n| n.t < pos));
    }

    pub fn play(&mut self) {
        if let Some(d) = &self.data {
            self.pattern = d.pattern;
        }
        self.playing = true;
        self.pos = 0.0;
        self.abs = 0.0;
        self.queued = None;
        self.next_note = 0;
        self.lane_count = 0;
        self.last.fill(f64::NAN);
    }

    /// Stop, letting go of every note it was playing.
    pub fn stop(&mut self) {
        self.playing = false;
        self.n_events = 0;
        for k in 0..self.n_on {
            self.push(Event::NoteOff(self.on[k].id));
        }
        self.n_on = 0;
        self.queued = None;
    }

    /// Play this pattern next (at once, if stopped).
    pub fn queue(&mut self, pattern: usize) {
        let pattern = pattern.min(NUM_PATTERNS - 1);
        if self.playing {
            self.queued = Some(pattern);
        } else {
            self.pattern = pattern;
            self.pos = 0.0;
            self.seek_notes();
        }
    }

    /// A hand is on this control: its lane stands back for `samples`.
    pub fn hold(&mut self, param: usize, samples: u64) {
        if let Some(h) = self.hold.get_mut(param) {
            *h = self.now + samples;
            self.last[param] = f64::NAN;
        }
    }

    fn push(&mut self, e: Event) {
        if self.n_events < MAX_EVENTS {
            self.events[self.n_events] = e;
            self.n_events += 1;
        }
    }

    /// One sample on, `step` beats. What happened is in `events[..n_events]`.
    #[inline]
    pub fn tick(&mut self, step: f64) {
        self.n_events = 0;
        self.now += 1;
        if !self.playing || self.data.is_none() {
            return;
        }
        self.abs += step;
        self.pos += step;
        // Notes ending.
        let mut k = 0;
        while k < self.n_on {
            if self.on[k].end <= self.abs {
                let id = self.on[k].id;
                self.push(Event::NoteOff(id));
                self.n_on -= 1;
                self.on[k] = self.on[self.n_on];
            } else {
                k += 1;
            }
        }
        // Notes moving.
        for k in 0..self.n_on {
            let mut o = self.on[k];
            let mut moved = None;
            while o.next < o.last {
                let m = self
                    .data
                    .as_ref()
                    .and_then(|d| d.patterns.get(o.pattern))
                    .and_then(|p| p.moves.get(o.next as usize).copied());
                match m {
                    Some(m) if o.start + m.dt <= self.abs => {
                        moved = Some(m);
                        o.next += 1;
                    }
                    Some(_) => break,
                    None => o.next = o.last,
                }
            }
            self.on[k] = o;
            if let Some(m) = moved {
                self.push(Event::NoteMove {
                    id: o.id,
                    pos: o.pos,
                    oct: o.oct,
                    cents: m.cents,
                    v: m.v,
                });
            }
        }
        // The end of the pattern: the queued one, the next with something in it (Chain), or again.
        let len = self.current().map_or(16.0, |p| p.len);
        if self.pos >= len {
            self.pos -= len;
            let data = self.data.as_ref().expect("checked above");
            let mut next = self.pattern;
            if let Some(q) = self.queued.take() {
                next = q;
            } else if data.chain {
                for k in 1..=NUM_PATTERNS {
                    let j = (self.pattern + k) % NUM_PATTERNS;
                    if !data.patterns[j].is_empty() {
                        next = j;
                        break;
                    }
                }
            }
            self.pattern = next;
            let len = self.current().map_or(16.0, |p| p.len);
            if self.pos >= len {
                self.pos = 0.0;
            }
            self.next_note = 0;
        }
        // Notes starting.
        loop {
            let (note, len) = match self.current() {
                Some(p) if self.next_note < p.notes.len() && p.notes[self.next_note].t <= self.pos => {
                    (p.notes[self.next_note], p.len)
                }
                _ => break,
            };
            self.next_note += 1;
            if self.n_on < MAX_ON {
                self.ids = (self.ids + 1) & !ID_BIT;
                let id = ID_BIT | self.ids;
                let end = self.abs + note.d.min(len - note.t).max(0.01);
                self.on[self.n_on] = On {
                    id,
                    end,
                    start: self.abs,
                    pos: note.pos,
                    oct: note.oct,
                    pattern: self.pattern,
                    next: note.first,
                    last: note.first + note.count,
                };
                self.n_on += 1;
                self.push(Event::NoteOn {
                    id,
                    pos: note.pos,
                    oct: note.oct,
                    v: note.v,
                });
            }
        }
        // Lanes, at control rate.
        if self.lane_count == 0 {
            self.lane_count = LANE_EVERY;
            let all = params::all();
            let (pattern, pos, now) = (self.pattern, self.pos, self.now);
            let data = self.data.take().expect("checked above");
            if let Some(p) = data.patterns.get(pattern) {
                for lane in &p.lanes {
                    if self.hold[lane.param] > now {
                        continue;
                    }
                    let v = lane_value(&all[lane.param], &lane.pts, pos);
                    let last = self.last[lane.param];
                    if !(v - last).abs().le(&1e-9) {
                        self.last[lane.param] = v;
                        self.push(Event::Param(lane.param, v));
                    }
                }
            }
            self.data = Some(data);
        }
        self.lane_count -= 1;
    }
}

impl Default for Sequencer {
    fn default() -> Self {
        Sequencer::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(v: Value) -> Box<SeqData> {
        Box::new(SeqData::from_value(&normalize(&v)))
    }

    #[test]
    fn normalize_cleans_and_keeps() {
        let v = json!({"time": "free", "bpm": 999, "quant": "x", "pattern": 12, "patterns": [
            {"len": 8, "notes": [{"t": 3, "d": 1, "pos": 30, "v": 2}, {"t": 99}, {"t": 1, "pos": 2}],
             "lanes": {"filter.cutoff": [[4, 99999], [0, 100], ["x", 1]], "future.thing": [[1, 0.5]], "empty": []}}
        ]});
        let n = normalize(&v);
        assert_eq!(n["time"], json!("free"));
        assert_eq!(n["bpm"], json!(300.0));
        assert_eq!(n["quant"], json!("16"));
        assert_eq!(n["pattern"], json!(7));
        let p = &n["patterns"][0];
        assert_eq!(p["notes"].as_array().unwrap().len(), 2);
        assert_eq!(p["notes"][0]["t"], json!(1.0));
        assert_eq!(p["notes"][1]["pos"], json!(24));
        assert_eq!(p["notes"][1]["v"], json!(1.0));
        assert_eq!(p["lanes"]["filter.cutoff"], json!([[0.0, 100.0], [4.0, 18000.0]]));
        assert_eq!(
            p["lanes"]["future.thing"],
            json!([[1.0, 0.5]]),
            "unknown lanes are kept"
        );
        assert!(p["lanes"].get("empty").is_none());
        assert_eq!(n["patterns"].as_array().unwrap().len(), NUM_PATTERNS);
        assert!(pattern_empty(&n["patterns"][1]));
    }

    #[test]
    fn lanes_glide_in_proportion_and_hold_steps() {
        let cutoff = &params::all()[params::by_id("filter.cutoff").unwrap()];
        let pts = [(0.0, 100.0), (4.0, 10000.0)];
        assert!(
            (lane_value(cutoff, &pts, 2.0) - 1000.0).abs() < 1e-6,
            "halfway in proportion"
        );
        assert_eq!(lane_value(cutoff, &pts, 6.0), 10000.0);
        let wave = &params::all()[params::by_id("osc1.wave").unwrap()];
        assert_eq!(lane_value(wave, &[(1.0, 2.0), (3.0, 5.0)], 2.9), 2.0);
        assert_eq!(
            lane_value(wave, &[(1.0, 2.0), (3.0, 5.0)], 0.5),
            5.0,
            "before the first: the last"
        );
    }

    /// Play `beats` at 4 beats a second at 1 kHz; collect (sample, event).
    fn run(s: &mut Sequencer, samples: usize) -> Vec<(usize, Event)> {
        let mut out = Vec::new();
        for n in 0..samples {
            s.tick(4.0 / 1000.0);
            for e in &s.events[..s.n_events] {
                out.push((n, *e));
            }
        }
        out
    }

    #[test]
    fn a_held_note_slides_and_presses_as_recorded() {
        let mut s = Sequencer::new();
        let v = json!({"patterns": [{"len": 4, "notes": [
            {"t": 1, "d": 2, "pos": 0, "m": [[1.5, 200, 0.9], [0.5, -100, 0.4], [9, 0, 0]]}]}]});
        assert_eq!(
            normalize(&v)["patterns"][0]["notes"][0]["m"].as_array().unwrap().len(),
            2,
            "sorted, inside the note"
        );
        s.set_data(data(v));
        s.play();
        let ev = run(&mut s, 999); // one pass: 1000 samples a pattern
        let moves: Vec<(usize, f64, f64)> = ev
            .iter()
            .filter_map(|e| match e.1 {
                Event::NoteMove { cents, v, .. } => Some((e.0, cents, v)),
                _ => None,
            })
            .collect();
        assert_eq!(moves.len(), 2, "{moves:?}");
        // At beats 1.5 and 2.5: samples 375 and 625 (within a sample).
        assert!(moves[0].0.abs_diff(375) <= 1 && moves[0].1 == -100.0 && moves[0].2 == 0.4);
        assert!(moves[1].0.abs_diff(625) <= 1 && moves[1].1 == 200.0);
    }

    #[test]
    fn plays_notes_on_time_and_loops() {
        let mut s = Sequencer::new();
        s.set_data(data(json!({"patterns": [{"len": 4, "notes": [
            {"t": 0, "d": 1, "pos": 0}, {"t": 2, "d": 0.5, "pos": 7}]}]})));
        s.play();
        let ev = run(&mut s, 1990); // two passes of a 4-beat pattern (the third starts at sample 1999)
        let ons: Vec<usize> = ev
            .iter()
            .filter(|e| matches!(e.1, Event::NoteOn { .. }))
            .map(|e| e.0)
            .collect();
        // Within a sample (beats are counted in floating point).
        let near = |got: &[usize], want: &[usize]| {
            got.len() == want.len() && got.iter().zip(want).all(|(a, b)| a.abs_diff(*b) <= 1)
        };
        assert!(near(&ons, &[0, 499, 999, 1499]), "beats 0 and 2, twice: {ons:?}");
        let offs: Vec<usize> = ev
            .iter()
            .filter(|e| matches!(e.1, Event::NoteOff(_)))
            .map(|e| e.0)
            .collect();
        assert!(
            near(&offs, &[249, 624, 1249, 1624]),
            "a beat and half a beat later: {offs:?}"
        );
    }

    #[test]
    fn queues_and_chains() {
        let mut s = Sequencer::new();
        let one = |pos: u8| json!({"len": 4, "notes": [{"t": 0, "d": 1, "pos": pos}]});
        s.set_data(data(json!({"chain": true, "patterns": [one(0), {"len": 4}, one(5)]})));
        s.play();
        let pos_of = |ev: &[(usize, Event)]| -> Vec<u8> {
            ev.iter()
                .filter_map(|e| match e.1 {
                    Event::NoteOn { pos, .. } => Some(pos),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(pos_of(&run(&mut s, 2990)), vec![0, 5, 0], "Chain skips the empty B");
        s.queue(2);
        let ev = run(&mut s, 1005);
        assert_eq!(pos_of(&ev), vec![5], "the queued pattern starts at the end of this one");
    }

    #[test]
    fn lanes_move_parameters_and_stand_back_for_a_hand() {
        let mut s = Sequencer::new();
        s.set_data(data(
            json!({"patterns": [{"len": 4, "lanes": {"master.volume": [[0, 0], [4, 1]]}}]}),
        ));
        s.play();
        let vol = params::by_id("master.volume").unwrap();
        let ev = run(&mut s, 500);
        let vals: Vec<f64> = ev
            .iter()
            .filter_map(|e| match e.1 {
                Event::Param(p, v) if p == vol => Some(v),
                _ => None,
            })
            .collect();
        assert!(vals.len() > 5 && vals.windows(2).all(|w| w[1] > w[0]), "{vals:?}");
        s.hold(vol, 300);
        let held = run(&mut s, 250);
        assert!(held.iter().all(|e| !matches!(e.1, Event::Param(..))), "held");
    }

    #[test]
    fn stop_lets_every_note_go() {
        let mut s = Sequencer::new();
        s.set_data(data(
            json!({"patterns": [{"len": 4, "notes": [{"t": 0, "d": 4, "pos": 0}, {"t": 0, "d": 4, "pos": 4}]}]}),
        ));
        s.play();
        run(&mut s, 10);
        s.stop();
        assert_eq!(
            s.events[..s.n_events]
                .iter()
                .filter(|e| matches!(e, Event::NoteOff(_)))
                .count(),
            2
        );
    }
}
