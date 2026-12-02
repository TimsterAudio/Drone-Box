//! The Performance block of the Play view: the expression plates and the Keys, as on the browser panel.
//!
//! Both are played with the mouse, a pen or fingers (several at once on a touch screen): each contact
//! (the mouse, or one touch) plays one strip or one plate. The Keys also play from the computer keyboard.
//! This module keeps the playing state and turns gestures into engine commands; the patch holds the
//! settings, which are edited with the knobs and keys drawn here.

use super::controls::*;
use super::theme::*;
use super::widgets::{self, text};
use crate::audio::Cmd;
use drone_core::expr::{self, ExprVals};
use drone_core::keys::{cutoff_hz, KEYS_FILTERS, MAX_VOICES, PRESSURE};
use drone_core::patch::{index_of, parse_ratio, Patch, LFO_SHAPES, NUM_KEYS, NUM_OSC, RATIOS, WAVES};
use egui::{Align2, Color32, CornerRadius, Key, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

/// The Keys strips: the 12 intervals plus the octave above, so a slide can cross a whole octave.
pub fn key_ratio(i: usize) -> (&'static str, &'static str) {
    if i < 12 {
        RATIOS[i]
    } else {
        ("2/1", "2/1 · octave")
    }
}

/// Keys scales: the strips that play (the others go dark). The octave strip is in every scale.
pub const SCALES: [(&str, &str, &[usize]); 6] = [
    ("all", "All 12", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]),
    ("penta", "Penta", &[0, 2, 4, 7, 9, 12]),
    ("major", "Major", &[0, 2, 4, 5, 7, 9, 11, 12]),
    ("minor", "Minor", &[0, 2, 3, 5, 7, 8, 10, 12]),
    ("bhairav", "Bhairav", &[0, 1, 4, 5, 7, 8, 11, 12]),
    ("harm", "Harmonic", &[0, 4, 7, 10, 12]),
];
/// Computer keys that play the Keys, in order (they walk up the current scale).
const KEY_CODES: [Key; 12] = [
    Key::A,
    Key::S,
    Key::D,
    Key::F,
    Key::G,
    Key::H,
    Key::J,
    Key::K,
    Key::L,
    Key::Semicolon,
    Key::Quote,
    Key::Backslash,
];
const KEY_LABELS: [&str; 12] = ["A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", "\\"];

// ---------------------------------------------------------------- the patch's Keys and plate settings

fn num(v: &Value, key: &str, or: f64) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(or)
}
fn string<'a>(v: &'a Value, key: &str, or: &'a str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or(or)
}
fn boolean(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn scale_degrees(p: &Patch) -> &'static [usize] {
    let id = string(&p.keys, "scale", "all");
    SCALES.iter().find(|s| s.0 == id).map_or(SCALES[0].2, |s| s.2)
}

/// A strip's pitch: root × strip ratio, up the Keys octave (plus any extra octaves), plus its tuning.
pub fn key_hz(p: &Patch, idx: usize, extra_oct: f64) -> f64 {
    let tune = p.keys["tune"].get(idx).and_then(Value::as_f64).unwrap_or(0.0);
    p.root_hz()
        * parse_ratio(key_ratio(idx).0)
        * 2f64.powf(num(&p.keys, "octave", 2.0) + extra_oct)
        * 2f64.powf(tune / 1200.0)
}

/// The Keys positions: one octave is the 12 intervals plus the octave above (13); two octaves add the
/// 12 above that (25). A position is a degree (0–12, as `key_ratio`) and an octave above the Keys octave.
pub fn deg_oct(pos: usize) -> (usize, f64) {
    if pos <= 12 {
        (pos, 0.0)
    } else {
        (pos - 12, 1.0)
    }
}

/// A position's pitch (its degree's tuning applies in both octaves).
pub fn pos_hz(p: &Patch, pos: usize) -> f64 {
    let (deg, oct) = deg_oct(pos);
    key_hz(p, deg, oct)
}

/// The degrees that are black keys in the piano layout (1/1 is C, 16/15 C♯, …, 2/1 the C above).
fn is_black(deg: usize) -> bool {
    matches!(deg % 12, 1 | 3 | 6 | 8 | 10)
}

// ---------------------------------------------------------------- contacts: the mouse and touches

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Start,
    Move,
    End,
}

/// One finger, pen or the mouse, in design coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub id: u64,
    pub pos: Pos2,
    pub phase: Phase,
    /// A pen's (or a pressure-sensing screen's) pressure, 0..1.
    pub force: Option<f32>,
    pub shift: bool,
}

/// This frame's contacts. Touches come one by one (so several fingers play at once); the mouse is used
/// only when no touch is active, since egui also turns the first touch into mouse movements.
/// Where the design coordinates sit in a window: the drawing offset `o`, then the layer's transform (the
/// identity in the main window; a scale and a shift in a pop-out window, which fits its own size).
#[derive(Clone, Copy)]
pub struct Space {
    pub o: Vec2,
    pub t: egui::emath::TSTransform,
}

impl Space {
    pub fn plain(o: Vec2) -> Self {
        Space {
            o,
            t: egui::emath::TSTransform::IDENTITY,
        }
    }
    pub fn to_design(&self, global: Pos2) -> Pos2 {
        self.t.inverse() * global - self.o
    }
    pub fn to_global(&self, design: Pos2) -> Pos2 {
        self.t * (design + self.o)
    }
}

pub fn contacts(ui: &Ui, space: Space, mouse_held: &mut bool) -> Vec<Contact> {
    ui.input(|i| {
        let shift = i.modifiers.shift;
        let mut out = Vec::new();
        let mut touched = false;
        for e in &i.events {
            if let egui::Event::Touch {
                id, phase, pos, force, ..
            } = e
            {
                touched = true;
                let phase = match phase {
                    egui::TouchPhase::Start => Phase::Start,
                    egui::TouchPhase::Move => Phase::Move,
                    _ => Phase::End,
                };
                out.push(Contact {
                    id: id.0.wrapping_add(1),
                    pos: space.to_design(*pos),
                    phase,
                    force: *force,
                    shift,
                });
            }
        }
        if touched || i.any_touches() {
            *mouse_held = false;
            return out;
        }
        let p = &i.pointer;
        let pos = p.interact_pos().or(p.latest_pos());
        if let Some(pos) = pos {
            let pos = space.to_design(pos);
            if p.primary_pressed() {
                *mouse_held = true;
                out.push(Contact {
                    id: 0,
                    pos,
                    phase: Phase::Start,
                    force: None,
                    shift,
                });
            } else if *mouse_held && p.primary_down() {
                if p.delta() != Vec2::ZERO || i.modifiers.shift {
                    out.push(Contact {
                        id: 0,
                        pos,
                        phase: Phase::Move,
                        force: None,
                        shift,
                    });
                }
            } else if *mouse_held {
                *mouse_held = false;
                out.push(Contact {
                    id: 0,
                    pos,
                    phase: Phase::End,
                    force: None,
                    shift,
                });
            }
        }
        out
    })
}

/// True when a popup or window is over this point (a menu's list, the Audio window, a prompt), so a press
/// there isn't meant for the strips or plates.
fn covered(ui: &Ui, space: Space, pos: Pos2) -> bool {
    ui.ctx()
        .layer_id_at(space.to_global(pos))
        .is_some_and(|l| l.order != egui::Order::Background)
}

// ---------------------------------------------------------------- Keys

struct Note {
    id: u32,
    idx: usize,
    p: f64,
    hz: f64,
    /// Tune mode: retuning a strip, from where the drag began.
    tune: Option<(f32, f64)>,
    /// The computer key's position in the scale walk (for Latch).
    k: usize,
    /// Pressed while latched: this press only let the latched note go.
    released: bool,
}

struct Active {
    idx: usize,
    p: f64,
    hz: f64,
    /// When it was sent: until the audio thread has seen it, it counts as sounding.
    t_on: f64,
}

pub struct KeysUi {
    /// Notes started and not yet let go, by id (ids grow, so the last is the newest).
    active: BTreeMap<u32, Active>,
    /// Contact → note.
    held: HashMap<u64, Note>,
    /// "s<strip>" or "k<key>" → note id, while Latch holds it.
    latched: HashMap<String, u32>,
    /// Computer key → note.
    kb_held: HashMap<usize, Note>,
    pub tuning: bool,
    /// Two octaves of positions rather than one, and drawn as a piano keyboard rather than strips
    /// (the app's settings, kept here for drawing and playing).
    pub two: bool,
    pub piano: bool,
    next_id: u32,
    /// Each position's key or strip, in design coordinates, for gestures; and which are black keys.
    keys_at: Vec<(Rect, bool)>,
    bed: Rect,
}

impl Default for KeysUi {
    fn default() -> Self {
        KeysUi {
            active: BTreeMap::new(),
            held: HashMap::new(),
            latched: HashMap::new(),
            kb_held: HashMap::new(),
            tuning: false,
            two: false,
            piano: false,
            next_id: 0,
            keys_at: Vec::new(),
            bed: Rect::NOTHING,
        }
    }
}

pub struct Sink<'a> {
    pub cmds: &'a mut Vec<Cmd>,
    /// The notes that have a voice, or None with no audio output (then every note counts as sounding).
    pub voices: Option<[u32; MAX_VOICES]>,
    pub now: f64,
    pub lcd: &'a mut Option<(String, String)>,
    /// Notes played, for the sequencer to record.
    pub log: &'a mut Vec<super::seqloop::NoteLog>,
}

impl Sink<'_> {
    fn sounding(&self, id: u32, a: &Active) -> bool {
        self.now - a.t_on < 0.15 || self.has_voice(id)
    }
    fn has_voice(&self, id: u32) -> bool {
        self.voices.is_none_or(|v| v.contains(&id))
    }
    fn show(&mut self, name: impl Into<String>, value: impl Into<String>) {
        *self.lcd = Some((name.into(), value.into()));
    }
}

impl KeysUi {
    fn new_id(&mut self) -> u32 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.next_id
    }

    fn note_on(&mut self, st: &Note, out: &mut Sink) {
        if st.tune.is_none() {
            out.log.push(super::seqloop::NoteLog::On(st.id, st.idx, st.p));
        }
        self.active.insert(
            st.id,
            Active {
                idx: st.idx,
                p: st.p,
                hz: st.hz,
                t_on: out.now,
            },
        );
        out.cmds.push(Cmd::KeyOn {
            id: st.id,
            hz: st.hz,
            p: st.p,
        });
        out.show(format!("Keys {}", key_ratio(deg_oct(st.idx).0).0), fmt_hz(st.hz));
    }

    /// How many positions there are: 13, or 25 with two octaves.
    pub fn count(&self) -> usize {
        if self.two {
            25
        } else {
            NUM_KEYS
        }
    }

    fn note_move(&mut self, st: &Note, out: &mut Sink) {
        if let Some(a) = self.active.get_mut(&st.id) {
            a.idx = st.idx;
            a.p = st.p;
            a.hz = st.hz;
        }
        out.cmds.push(Cmd::KeyMove {
            id: st.id,
            hz: Some(st.hz),
            p: st.p,
        });
    }

    fn note_off(&mut self, id: u32, out: &mut Sink) {
        out.log.push(super::seqloop::NoteLog::Off(id));
        let had = out.has_voice(id);
        out.cmds.push(Cmd::KeyOff(id));
        self.active.remove(&id);
        if had {
            // A voice came free: the latest waiting note takes it back (gliding: legato in Mono).
            let latched: Vec<u32> = self.latched.values().copied().collect();
            let waiting = self
                .active
                .iter()
                .rfind(|(i, a)| out.now - a.t_on >= 0.15 && !out.has_voice(**i) && !latched.contains(i))
                .map(|(i, a)| (*i, a.hz, a.p));
            if let Some((i, hz, p)) = waiting {
                out.cmds.push(Cmd::KeyOn { id: i, hz, p });
            }
        }
    }

    pub fn release_latched(&mut self, out: &mut Sink) {
        for (_, id) in self.latched.drain() {
            out.cmds.push(Cmd::KeyOff(id));
            self.active.remove(&id);
        }
    }

    /// Notes stolen while latched are dropped; latched notes that ended are forgotten.
    fn tidy(&mut self, out: &Sink) {
        let latched: Vec<u32> = self.latched.values().copied().collect();
        self.active
            .retain(|id, a| out.sounding(*id, a) || !latched.contains(id));
        let active = &self.active;
        self.latched.retain(|_, id| active.contains_key(id));
    }

    /// The position under `at`: a black key over the white ones, else the nearest key or strip.
    fn strip_at(&self, at: Pos2) -> usize {
        if let Some(i) = self.keys_at.iter().position(|(r, black)| *black && r.contains(at)) {
            return i;
        }
        if let Some(i) = self
            .keys_at
            .iter()
            .position(|(r, black)| !*black && at.x >= r.left() && at.x < r.right())
        {
            return i;
        }
        (0..self.keys_at.len())
            .min_by(|&a, &b| {
                let c = |i: usize| (self.keys_at[i].0.center().x - at.x).abs();
                c(a).total_cmp(&c(b))
            })
            .unwrap_or(0)
    }

    fn in_scale(p: &Patch, pos: usize) -> bool {
        scale_degrees(p).contains(&deg_oct(pos).0)
    }

    fn pressure_at(&self, c: &Contact) -> f64 {
        if let Some(f) = c.force.filter(|f| *f > 0.0) {
            return f as f64;
        }
        (1.0 - (c.pos.y - self.bed.top()) / self.bed.height()).clamp(0.0, 1.0) as f64
    }

    /// A continuous pitch between strip centres (Shift + drag).
    fn free_hz(&self, p: &Patch, x: f32) -> f64 {
        let c: Vec<f32> = self.keys_at.iter().map(|(r, _)| r.center().x).collect();
        let n = c.len();
        if n == 0 {
            return pos_hz(p, 0);
        }
        let hz: Vec<f64> = (0..n).map(|i| pos_hz(p, i)).collect();
        if x <= c[0] {
            return hz[0];
        }
        if x >= c[n - 1] {
            return hz[n - 1];
        }
        let i = (0..n - 1).find(|&k| x >= c[k] && x < c[k + 1]).unwrap_or(0);
        let t = ((x - c[i]) / (c[i + 1] - c[i])) as f64;
        hz[i] * (hz[i + 1] / hz[i]).powf(t)
    }

    /// Mouse, pen and touch on the strips. Height in the strip is pressure (top = full); drag sideways
    /// to glide between strips in the scale; Shift + drag slides freely.
    pub fn gesture(&mut self, c: &Contact, p: &mut Patch, out: &mut Sink) -> bool {
        match c.phase {
            Phase::Start => {
                if !self.bed.contains(c.pos) {
                    return false;
                }
                let idx = self.strip_at(c.pos);
                if self.tuning {
                    let tune = p.keys["tune"]
                        .get(deg_oct(idx).0)
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0);
                    let st = Note {
                        id: self.new_id(),
                        idx,
                        p: 0.7,
                        hz: pos_hz(p, idx),
                        tune: Some((c.pos.y, tune)),
                        k: 0,
                        released: false,
                    };
                    self.note_on(&st, out);
                    self.held.insert(c.id, st);
                    return true;
                }
                if !Self::in_scale(p, idx) && !c.shift {
                    return true;
                }
                let key = format!("s{idx}");
                if boolean(&p.keys, "latch") {
                    if let Some(id) = self.latched.remove(&key) {
                        // Latch: press a held strip again to let it go.
                        self.note_off(id, out);
                        return true;
                    }
                }
                let st = Note {
                    id: self.new_id(),
                    idx,
                    p: 0.0,
                    hz: pos_hz(p, idx),
                    tune: None,
                    k: 0,
                    released: false,
                };
                let st = Note {
                    p: self.pressure_at(c),
                    ..st
                };
                self.note_on(&st, out);
                self.held.insert(c.id, st);
                true
            }
            Phase::Move => {
                let Some(mut st) = self.held.remove(&c.id) else {
                    return false;
                };
                if let Some((y0, c0)) = st.tune {
                    // Tune mode: drag up or down to retune the strip by up to ±50 cents.
                    let step = if c.shift { 0.1 } else { 1.0 };
                    let rate = if c.shift { 0.05 } else { 0.25 };
                    let cents = ((c0 + (y0 - c.pos.y) as f64 * rate) / step).round() * step;
                    let cents = (cents.clamp(-50.0, 50.0) * 10.0).round() / 10.0;
                    let deg = deg_oct(st.idx).0;
                    if let Some(t) = p.keys["tune"].get_mut(deg) {
                        *t = json!(cents);
                    }
                    st.hz = pos_hz(p, st.idx);
                    out.cmds.push(Cmd::KeyMove {
                        id: st.id,
                        hz: Some(st.hz),
                        p: st.p,
                    });
                    out.show(format!("Keys tune {}", key_ratio(deg).0), fmt_cents(cents));
                } else {
                    if c.shift {
                        st.hz = self.free_hz(p, c.pos.x);
                        st.idx = self.strip_at(c.pos);
                    } else {
                        let i = self.strip_at(c.pos);
                        if i != st.idx && Self::in_scale(p, i) {
                            st.idx = i;
                            st.hz = pos_hz(p, i);
                            out.show(format!("Keys {}", key_ratio(deg_oct(i).0).0), fmt_hz(st.hz));
                        }
                    }
                    st.p = self.pressure_at(c);
                    self.note_move(&st, out);
                }
                self.held.insert(c.id, st);
                true
            }
            Phase::End => {
                let Some(st) = self.held.remove(&c.id) else {
                    return false;
                };
                if st.tune.is_none() && boolean(&p.keys, "latch") {
                    self.latched.insert(format!("s{}", st.idx), st.id);
                } else {
                    self.note_off(st.id, out);
                }
                true
            }
        }
    }

    /// The computer keyboard: A S D F G H J K L ; ' \ walk up the current scale (into the next octave
    /// when the scale has fewer than 12 notes); Z / X move the Keys octave.
    pub fn keyboard(&mut self, ui: &Ui, p: &mut Patch, out: &mut Sink) {
        let events: Vec<(Key, bool, bool)> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed,
                        repeat,
                        modifiers,
                        ..
                    } if !modifiers.ctrl && !modifiers.command && !modifiers.alt => Some((*key, *pressed, *repeat)),
                    _ => None,
                })
                .collect()
        });
        for (key, pressed, repeat) in events {
            if key == Key::Z || key == Key::X {
                if pressed && !repeat {
                    let oct = (num(&p.keys, "octave", 2.0) + if key == Key::X { 1.0 } else { -1.0 }).clamp(0.0, 4.0);
                    p.keys["octave"] = json!(oct);
                    out.show("Keys octave", fmt_oct(oct as i32));
                }
                continue;
            }
            let Some(k) = KEY_CODES.iter().position(|c| *c == key) else {
                continue;
            };
            if pressed {
                if repeat || self.kb_held.contains_key(&k) {
                    continue;
                }
                if boolean(&p.keys, "latch") {
                    if let Some(id) = self.latched.remove(&format!("k{k}")) {
                        self.note_off(id, out);
                        self.kb_held.insert(
                            k,
                            Note {
                                id: 0,
                                idx: 0,
                                p: 0.0,
                                hz: 0.0,
                                tune: None,
                                k,
                                released: true,
                            },
                        );
                        continue;
                    }
                }
                let deg = scale_degrees(p);
                let walk = &deg[..deg.len() - 1];
                let idx = walk[k % walk.len()];
                let oct = (k / walk.len()) as f64;
                let st = Note {
                    id: self.new_id(),
                    // As a position, so its key lights (when it's on the keyboard).
                    idx: idx + 12 * oct as usize,
                    p: 0.75,
                    hz: key_hz(p, idx, oct),
                    tune: None,
                    k,
                    released: false,
                };
                self.note_on(&st, out);
                self.kb_held.insert(k, st);
            } else if let Some(st) = self.kb_held.remove(&k) {
                if st.released {
                    continue;
                }
                if boolean(&p.keys, "latch") {
                    self.latched.insert(format!("k{}", st.k), st.id);
                } else {
                    self.note_off(st.id, out);
                }
            }
        }
    }

    /// Let go of every held computer key (the window lost focus).
    pub fn release_keyboard(&mut self, p: &Patch, out: &mut Sink) {
        let held: Vec<Note> = self.kb_held.drain().map(|(_, st)| st).collect();
        for st in held {
            if !st.released && !boolean(&p.keys, "latch") {
                self.note_off(st.id, out);
            }
        }
    }

    /// Forget every note (the engine is told to let them all go).
    pub fn reset(&mut self) {
        self.active.clear();
        self.held.clear();
        self.latched.clear();
        self.kb_held.clear();
    }
}

// ---------------------------------------------------------------- expression plates

const OSC_Y: [(&str, &str); 5] = [
    ("fold", "Fold"),
    ("fm", "FM"),
    ("level", "Swell"),
    ("det", "Detune"),
    ("drift", "Drift"),
];
const OSC_X: [(&str, &str); 4] = [("bend", "Bend"), ("pan", "Pan"), ("det", "Detune"), ("off", "Off")];
const PLATES: usize = NUM_OSC + 3;
/// What an axis of a plate can play: (id, name).
type Choices = &'static [(&'static str, &'static str)];

/// A plate's title, subtitle and what height and sideways can play.
fn plate_spec(i: usize) -> (String, Choices, Choices) {
    match i {
        i if i < NUM_OSC => (format!("OSC {}", i + 1), &OSC_Y, &OSC_X),
        6 => (
            "Filter".into(),
            &[("cut", "Cutoff")],
            &[("res", "Reso"), ("off", "Off")],
        ),
        7 => (
            "Space".into(),
            &[("throw", "Throw")],
            &[("bal", "Dly / Rev"), ("off", "Off")],
        ),
        _ => (
            "Bloom".into(),
            &[("bloom", "Bloom")],
            &[("bend", "Bend"), ("off", "Off")],
        ),
    }
}

/// What a plate's axis plays, checked against its choices (the first if it isn't one of them).
fn plate_axis(p: &Patch, i: usize, axis: &str) -> &'static str {
    let (_, ys, xs) = plate_spec(i);
    let opts = if axis == "y" { ys } else { xs };
    let cur = p.expr["plates"][i][axis].as_str().unwrap_or("");
    opts.iter().find(|o| o.0 == cur).map_or(opts[0].0, |o| o.0)
}

#[derive(Clone, Copy)]
struct PlateState {
    on: bool,
    down: bool,
    y: f64,
    x: f64,
    px: f64,
    t0: f64,
}

struct PlateGesture {
    i: usize,
    x0: f32,
    cx: f32,
    cy: f32,
    moved: bool,
    was_held: bool,
}

pub struct ExprUi {
    state: [Option<PlateState>; PLATES],
    held: HashMap<u64, PlateGesture>,
    /// Offsets that have been played: they return to 0 over the Return time.
    used: [bool; expr::N],
    sent: Option<ExprVals>,
    rects: [Rect; PLATES],
}

impl Default for ExprUi {
    fn default() -> Self {
        ExprUi {
            state: [None; PLATES],
            held: HashMap::new(),
            used: [false; expr::N],
            sent: None,
            rects: [Rect::NOTHING; PLATES],
        }
    }
}

/// Each plate's offsets: (offset index, value). y is 0..1 (height), x is -1..1 (sideways).
fn contrib(p: &Patch, solo: u8, i: usize, y: f64, x: f64) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    let e = &p.expr;
    let (py, px) = (plate_axis(p, i, "y"), plate_axis(p, i, "x"));
    let open_cents = |f: f64| (1200.0 * (18000.0 / f.max(20.0)).log2()).max(0.0);
    if i < NUM_OSC {
        let o = &p.oscs[i];
        let audible = if solo != 0 { solo & (1 << i) != 0 } else { o.on };
        let base = if audible { o.level } else { 0.0 };
        let at = |f: usize| expr::osc(i, f);
        if py == "level" {
            out.push((at(expr::LEVEL), (1.0 - base) * y));
        } else if e["swell"].as_bool().unwrap_or(true) {
            out.push((at(expr::LEVEL), (0.8 - base).max(0.0))); // pressing brings the oscillator in
        }
        match py {
            "fold" => out.push((at(expr::FOLD), (1.0 - o.fold) * y)),
            "fm" => {
                let f = o.fm + (1.0 - o.fm) * y;
                out.push((at(expr::FM), (f * f - o.fm * o.fm) * 4.0));
            }
            "det" => out.push((at(expr::DET), y * 25.0)),
            "drift" => out.push((at(expr::DRIFT), y * 20.0)),
            _ => {}
        }
        match px {
            "bend" => out.push((at(expr::DET), x * 50.0)),
            "det" => out.push((at(expr::DET), x * 25.0)),
            "pan" => out.push((at(expr::PAN), x)),
            _ => {}
        }
    } else if i == NUM_OSC {
        out.push((expr::F_CUT, y * open_cents(p.filter.cutoff)));
        if px == "res" {
            out.push((expr::F_RES, x * 6.0));
            out.push((expr::F_LRES, x * 0.4));
        }
    } else if i == NUM_OSC + 1 {
        // Space: a dub-style throw. The dry drone ducks while the sends rise past the panel's maximum and
        // the delay feedback climbs, so the sound moves into the space; let go and it rings out.
        let bal = if px == "bal" { x } else { 0.0 };
        let fd = if bal < 0.0 { 1.0 + bal } else { 1.0 };
        let fr = if bal > 0.0 { 1.0 - bal } else { 1.0 };
        out.push((expr::SP_DRY, -0.6 * y));
        out.push((expr::SP_DLY, y * (1.3 - p.delay.mix).max(0.0) * fd));
        out.push((expr::SP_FB, y * (0.85 - p.delay.feedback).max(0.0) * fd));
        out.push((expr::SP_REV, y * (1.6 - p.reverb.mix).max(0.0) * fr));
    } else {
        // Bloom: fold, filter and reverb together.
        for (j, o) in p.oscs.iter().enumerate() {
            out.push((expr::osc(j, expr::FOLD), 0.5 * y * (1.0 - o.fold)));
        }
        out.push((expr::F_CUT, 0.6 * y * open_cents(p.filter.cutoff)));
        out.push((expr::SP_REV, 0.5 * y * (1.0 - p.reverb.mix)));
        if px == "bend" {
            for j in 0..NUM_OSC {
                out.push((expr::osc(j, expr::DET), x * 30.0));
            }
        }
    }
    out
}

/// The text a plate shows for an axis value.
fn plate_fmt(p: &Patch, i: usize, axis: &str, v: f64) -> String {
    let t = plate_axis(p, i, axis);
    let pct = format!("{}%", (v.abs() * 100.0).round());
    let sgn = |n: f64| {
        let s = if n >= 0.0 { "+" } else { "−" };
        if n != 0.0 && n.abs() < 10.0 {
            format!("{s}{:.1}", n.abs())
        } else {
            format!("{s}{:.0}", n.abs())
        }
    };
    match t {
        "det" => format!("DETUNE {}¢", sgn(v * 25.0)),
        "drift" => format!("DRIFT {}¢", (v * 20.0).round()),
        "bend" => format!("BEND {}¢", sgn(v * if i < NUM_OSC { 50.0 } else { 30.0 })),
        "pan" => format!("PAN {}", fmt_pan(v)),
        "cut" => fmt_hz((p.filter.cutoff * (18000.0 / p.filter.cutoff).powf(v)).min(18000.0)),
        "res" => format!("RESO {}", sgn(v * 6.0)),
        "bal" => {
            if v < 0.0 {
                format!("REV {pct}")
            } else {
                format!("DLY {pct}")
            }
        }
        "off" => String::new(),
        _ => {
            let (_, ys, _) = plate_spec(i);
            let name = ys.iter().find(|o| o.0 == t).map_or(t, |o| o.1);
            format!("{} {pct}", name.to_uppercase())
        }
    }
}

impl ExprUi {
    /// Every plate's offsets, for the engine. A plate rises with the Attack time just after it's pressed,
    /// then follows the hand closely; a released plate's offsets return over the Return time.
    pub fn apply(&mut self, p: &Patch, solo: u8, now: f64, cmds: &mut Vec<Cmd>) {
        let e = &p.expr;
        let attack = num(e, "attack", 0.3);
        let ret = num(e, "ret", 1.5);
        let mut vals = ExprVals::default();
        let mut set = [false; expr::N];
        for i in 0..PLATES {
            let Some(st) = self.state[i].filter(|s| s.on) else {
                continue;
            };
            let tc = if now - st.t0 < attack {
                (attack / 4.0).max(0.01)
            } else {
                0.03
            };
            for (k, v) in contrib(p, solo, i, st.y, st.x) {
                self.used[k] = true;
                if !set[k] {
                    set[k] = true;
                    vals.v[k] = 0.0;
                    vals.tc[k] = tc as f32;
                }
                vals.v[k] += v as f32;
                vals.tc[k] = vals.tc[k].min(tc as f32);
            }
        }
        for ((tc, set), used) in vals.tc.iter_mut().zip(set).zip(self.used) {
            if !set && used {
                *tc = (ret / 4.0).max(0.01) as f32;
            }
        }
        if self.sent != Some(vals) {
            self.sent = Some(vals);
            cmds.push(Cmd::Expr(vals));
        }
    }

    /// Let go of every held plate (Clear, or switching to Spring).
    pub fn release_all(&mut self) {
        for s in self.state.iter_mut().flatten() {
            if !s.down {
                s.on = false;
            }
        }
    }

    /// Forget everything (a new patch).
    pub fn reset(&mut self) {
        self.state = [None; PLATES];
        self.held.clear();
    }

    /// Mouse, pen and touch on the plates: each contact plays one plate.
    pub fn gesture(&mut self, c: &Contact, p: &Patch, now: f64, lcd: &mut Option<(String, String)>) -> bool {
        match c.phase {
            Phase::Start => {
                let Some(i) = (0..PLATES).find(|&i| self.rects[i].contains(c.pos)) else {
                    return false;
                };
                // The chips at a plate's foot are menus, not part of the plate.
                if c.pos.y > self.rects[i].bottom() - 44.0 {
                    return false;
                }
                let r = self.rects[i];
                let prev = self.state[i];
                let was_held = prev.is_some_and(|s| s.on);
                let y = (1.0 - (c.pos.y - r.top()) / r.height()).clamp(0.0, 1.0) as f64;
                let x = if was_held { prev.unwrap().x } else { 0.0 };
                let px = ((c.pos.x - r.left()) / r.width()) as f64;
                self.state[i] = Some(PlateState {
                    on: true,
                    down: true,
                    y,
                    x,
                    px,
                    t0: if was_held { 0.0 } else { now },
                });
                self.held.insert(
                    c.id,
                    PlateGesture {
                        i,
                        x0: c.pos.x - x as f32 * r.width(),
                        cx: c.pos.x,
                        cy: c.pos.y,
                        moved: false,
                        was_held,
                    },
                );
                *lcd = Some((plate_spec(i).0, plate_fmt(p, i, "y", y)));
                true
            }
            Phase::Move => {
                let Some(g) = self.held.get_mut(&c.id) else {
                    return false;
                };
                let r = self.rects[g.i];
                if (c.pos.x - g.cx).abs() > 4.0 || (c.pos.y - g.cy).abs() > 4.0 {
                    g.moved = true;
                }
                let Some(st) = self.state[g.i].as_mut() else {
                    return true;
                };
                st.y = (1.0 - (c.pos.y - r.top()) / r.height()).clamp(0.0, 1.0) as f64;
                st.x = ((c.pos.x - g.x0) / r.width()).clamp(-1.0, 1.0) as f64; // one plate-width each way = full
                st.px = ((c.pos.x - r.left()) / r.width()).clamp(0.0, 1.0) as f64;
                let xs = if plate_axis(p, g.i, "x") != "off" && st.x.abs() > 0.01 {
                    format!("  {}", plate_fmt(p, g.i, "x", st.x))
                } else {
                    String::new()
                };
                *lcd = Some((plate_spec(g.i).0, plate_fmt(p, g.i, "y", st.y) + &xs));
                true
            }
            Phase::End => {
                let Some(g) = self.held.remove(&c.id) else { return false };
                if let Some(st) = self.state[g.i].as_mut() {
                    st.down = false;
                    // Spring: let go and it returns. Hold: it stays; tap a held plate (without sliding) to
                    // let it go.
                    let hold = string(&p.expr, "release", "spring") == "hold";
                    if !hold || (g.was_held && !g.moved) {
                        st.on = false;
                    }
                }
                true
            }
        }
    }
}

// ---------------------------------------------------------------- drawing

/// The Performance block's state.
#[derive(Default)]
pub struct Perf {
    pub keys: KeysUi,
    pub expr: ExprUi,
    /// Whether the mouse is pressed in the main window and in each pop-out window.
    pub mouse_held: bool,
    pub mouse_expr: bool,
    pub mouse_keys: bool,
}

/// Brushed metal, for the plates.
fn metal(p: &egui::Painter, r: Rect) {
    p.rect_filled(
        r.translate(Vec2::new(0.0, 3.0)),
        CornerRadius::same(4),
        Color32::from_black_alpha(140),
    );
    p.rect_filled(r.expand(1.0), CornerRadius::same(5), Color32::BLACK);
    let top = Color32::from_rgb(0x5c, 0x5a, 0x55);
    let bot = Color32::from_rgb(0x34, 0x33, 0x30);
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.right_bottom(), bot);
    mesh.colored_vertex(r.left_bottom(), bot);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
    let mut y = r.top() + 2.0;
    let mut k = 0u32;
    while y < r.bottom() - 1.0 {
        k = k.wrapping_mul(1103515245).wrapping_add(12345);
        let a = 6 + (k >> 16) % 10;
        p.line_segment(
            [Pos2::new(r.left() + 2.0, y), Pos2::new(r.right() - 2.0, y)],
            Stroke::new(1.0, Color32::from_white_alpha(a as u8)),
        );
        y += 2.0;
    }
    p.rect_stroke(
        r,
        CornerRadius::same(4),
        Stroke::new(1.0, Color32::from_white_alpha(28)),
        StrokeKind::Inside,
    );
}

/// A glow rising from the bottom of `r` to `height` (0..1).
fn glow(p: &egui::Painter, r: Rect, height: f32, col: Color32) {
    let top = r.bottom() - r.height() * height.clamp(0.0, 1.0);
    let g = Rect::from_min_max(
        Pos2::new(r.left() + 1.0, top),
        Pos2::new(r.right() - 1.0, r.bottom() - 1.0),
    );
    let mut mesh = egui::epaint::Mesh::default();
    let a = col.gamma_multiply(0.25);
    let b = col.gamma_multiply(0.85);
    mesh.colored_vertex(g.left_top(), a);
    mesh.colored_vertex(g.right_top(), a);
    mesh.colored_vertex(g.right_bottom(), b);
    mesh.colored_vertex(g.left_bottom(), b);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

fn dot(p: &egui::Painter, c: Pos2) {
    p.circle_filled(c, 9.0, Color32::from_white_alpha(30));
    p.circle_filled(c, 6.0, Color32::WHITE);
}

/// A small tab on a section's top edge, lit when on.
pub fn tab(cx: &mut Cx, x: f32, y: f32, label: &str, on: bool, id: &str) -> bool {
    let th = cx.th;
    let hifi = th.look.hifi();
    let (shown, f, spacing) = if hifi {
        (label.to_string(), font(F_HANKEN_SEMI, 11.5), 0.0)
    } else {
        (label.to_uppercase(), font(F_LEGEND_BOLD, 10.5), 1.6)
    };
    let w = cx
        .ui
        .painter()
        .layout_no_wrap(shown.clone(), f.clone(), Color32::WHITE)
        .size()
        .x
        + 20.0;
    let r = Rect::from_min_size(cx.at(x - w, y - 10.0), Vec2::new(w, 20.0));
    let resp = cx.ui.interact(r, egui::Id::new(("tab", id)), egui::Sense::click());
    let p = cx.ui.painter();
    let radius = CornerRadius::same(if hifi { 6 } else { 3 });
    p.rect_filled(r, radius, if hifi { th.raised } else { th.panel });
    let stroke = match (on, resp.hovered()) {
        (true, _) if hifi => th.accent,
        (true, _) => FOCUS,
        (_, true) => th.legend_dim,
        _ if hifi => th.line,
        _ => th.frame,
    };
    p.rect_stroke(
        r,
        radius,
        Stroke::new(if on { 1.5 } else { 1.0 }, stroke),
        StrokeKind::Inside,
    );
    text(
        p,
        r.center(),
        Align2::CENTER_CENTER,
        &shown,
        f,
        if on { th.legend } else { th.legend_dim },
        spacing,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A knob for a number in the patch's `keys` or `expr`.
#[allow(clippy::too_many_arguments)]
fn knob_json(
    cx: &mut Cx,
    v: &mut Value,
    d: &Value,
    key: &str,
    or: f64,
    at: (f32, f32),
    name: &str,
    label: &str,
    spec: fn(f64) -> widgets::Spec,
    fam: Option<Color32>,
    fmt: &dyn Fn(f64) -> String,
) {
    let mut x = num(v, key, or);
    if cx.knob(at.0, at.1, SM, name, label, &mut x, spec(num(d, key, or)), fam, fmt) {
        v[key] = json!(x);
    }
}

/// A row of LED keys for a string in the patch's `keys` or `expr`.
#[allow(clippy::too_many_arguments)]
fn radio_json(
    cx: &mut Cx,
    v: &mut Value,
    key: &str,
    opts: &[(&str, &str)],
    xs: &[f32],
    y: f32,
    colour: KeyColour,
    name: &str,
    labels: &[&str],
) {
    let cur = string(v, key, opts[0].0).to_string();
    let mut i = opts.iter().position(|o| o.0 == cur).unwrap_or(0);
    if cx.radio(xs, y, 30.0, colour, name, labels, &mut i) {
        v[key] = json!(opts[i].0);
    }
}

/// The LFO wave keys' icons.
pub fn wave_icon(p: &egui::Painter, c: Pos2, shape: usize, col: Color32) {
    let (w, h) = (20.0, 8.0);
    let at = |x: f32, y: f32| Pos2::new(c.x - w / 2.0 + x * w, c.y + h / 2.0 - y * h);
    let pts: Vec<Pos2> = match shape {
        0 => (0..=24)
            .map(|i| {
                let t = i as f32 / 24.0;
                at(t, 0.5 + 0.5 * (t * 2.0 * std::f32::consts::TAU).sin())
            })
            .collect(),
        1 => vec![at(0.0, 0.0), at(0.25, 1.0), at(0.5, 0.0), at(0.75, 1.0), at(1.0, 0.0)],
        2 => vec![
            at(0.0, 0.0),
            at(0.0, 1.0),
            at(0.25, 1.0),
            at(0.25, 0.0),
            at(0.5, 0.0),
            at(0.5, 1.0),
            at(0.75, 1.0),
            at(0.75, 0.0),
            at(1.0, 0.0),
        ],
        _ => vec![at(0.0, 0.0), at(0.5, 1.0), at(0.5, 0.0), at(1.0, 1.0), at(1.0, 0.0)],
    };
    p.add(Shape::line(pts, Stroke::new(1.5, col)));
}

impl Perf {
    /// The Expression section, its top edge at `y`. Height 218.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_expr(
        &mut self,
        cx: &mut Cx,
        y: f32,
        p: &mut Patch,
        d: &Patch,
        solo: u8,
        now: f64,
        cmds: &mut Vec<Cmd>,
    ) {
        cx.section(54.0, y, 1812.0, 218.0, "Expression");
        let th = cx.th;
        let e = &mut p.expr;
        // Controls
        let swell = e["swell"].as_bool().unwrap_or(true);
        if cx.key(
            118.0,
            y + 44.0,
            30.0,
            th.keys.yellow,
            Some(swell),
            "Swell",
            "expr-swell",
        ) {
            e["swell"] = json!(!swell);
            cx.touch_lcd("Expression swell", if swell { "OFF" } else { "ON" });
        }
        if cx.key(162.0, y + 44.0, 30.0, th.keys.grey, None, "Clear", "expr-clear") {
            self.expr.release_all();
            cx.touch_lcd("Expression plates", "Cleared");
        }
        cx.group_label(230.0, y + 26.0, "Release");
        let before = string(e, "release", "spring").to_string();
        radio_json(
            cx,
            e,
            "release",
            &[("spring", "Spring"), ("hold", "Hold")],
            &[211.0, 248.0],
            y + 65.0,
            th.keys.cream,
            "Expression release",
            &["Spring", "Hold"],
        );
        if before == "hold" && string(e, "release", "spring") == "spring" {
            self.expr.release_all();
        }
        knob_json(
            cx,
            e,
            &d.expr,
            "attack",
            0.3,
            (149.0, y + 120.0),
            "Expression attack",
            "Attack",
            |v| log(0.005, 5.0, v),
            None,
            &fmt_sec,
        );
        knob_json(
            cx,
            e,
            &d.expr,
            "ret",
            1.5,
            (215.0, y + 120.0),
            "Expression return",
            "Return",
            |v| log(0.02, 10.0, v),
            None,
            &fmt_sec,
        );
        cx.group_label(182.0, y + 196.0, "Height = amount · slide sideways");

        // Plates
        let xs = [315.0, 485.0, 656.0, 826.0, 996.0, 1167.0, 1352.0, 1522.0, 1693.0];
        let painter = cx.ui.painter().clone();
        painter.line_segment(
            [cx.at(1338.0, y + 24.0), cx.at(1338.0, y + 202.0)],
            Stroke::new(1.0, th.frame),
        );
        let hold = string(&p.expr, "release", "spring") == "hold";
        for (i, &x) in xs.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(x, y + 21.0), Vec2::new(162.0, 184.0));
            self.expr.rects[i] = r;
            let sr = r.translate(cx.o);
            metal(&painter, sr);
            let st = self.expr.state[i].filter(|s| s.on);
            let amber = Color32::from_rgb(0xf0, 0xb0, 0x30);
            if let Some(s) = st {
                glow(&painter, sr, s.y as f32, amber);
                let fx = sr.left() + sr.width() * s.px as f32;
                painter.line_segment(
                    [Pos2::new(fx, sr.top() + 4.0), Pos2::new(fx, sr.bottom() - 4.0)],
                    Stroke::new(1.0, Color32::from_white_alpha(40)),
                );
                dot(&painter, Pos2::new(fx, sr.bottom() - sr.height() * s.y as f32));
            }
            // Its LED: lit while held (Hold).
            let held = st.is_some_and(|s| hold && !s.down);
            let led = Pos2::new(sr.right() - 9.0, sr.top() + 9.0);
            painter.circle_filled(
                led,
                3.0,
                if held {
                    amber
                } else {
                    Color32::from_rgb(0x2a, 0x22, 0x14)
                },
            );
            let (title, _, _) = plate_spec(i);
            let sub = if i < NUM_OSC {
                index_of(&RATIOS, &p.oscs[i].ratio).map_or(String::new(), |k| RATIOS[k].0.to_string())
            } else {
                ["Sweep", "Throw", "Macro"][i - NUM_OSC].to_uppercase()
            };
            let ink = Color32::from_rgb(0xf2, 0xee, 0xe4);
            text(
                &painter,
                Pos2::new(sr.center().x, sr.top() + 18.0),
                Align2::CENTER_CENTER,
                &title.to_uppercase(),
                font(F_LOGO, 14.0),
                ink,
                0.5,
            );
            text(
                &painter,
                Pos2::new(sr.center().x, sr.top() + 34.0),
                Align2::CENTER_CENTER,
                &sub,
                font(F_LEGEND, 9.5),
                ink.gamma_multiply(0.6),
                1.2,
            );
            if let Some(s) = st {
                let f = font(F_MONO, 11.5);
                let yv = plate_fmt(p, i, "y", s.y);
                text(
                    &painter,
                    Pos2::new(sr.center().x, sr.bottom() - 54.0),
                    Align2::CENTER_CENTER,
                    &yv,
                    f.clone(),
                    ink,
                    0.4,
                );
                if plate_axis(p, i, "x") != "off" && s.x.abs() > 0.01 {
                    let xv = plate_fmt(p, i, "x", s.x);
                    text(
                        &painter,
                        Pos2::new(sr.center().x, sr.bottom() - 69.0),
                        Align2::CENTER_CENTER,
                        &xv,
                        f,
                        ink,
                        0.4,
                    );
                }
            }
            // The chips: what height (↕) and sideways (↔) play.
            for (k, axis) in ["y", "x"].into_iter().enumerate() {
                let (_, ys, xs_) = plate_spec(i);
                let opts = if axis == "y" { ys } else { xs_ };
                let cur = plate_axis(p, i, axis);
                let cur_i = opts.iter().position(|o| o.0 == cur).unwrap_or(0);
                let cr = Rect::from_center_size(
                    Pos2::new(sr.center().x, sr.bottom() - 33.0 + k as f32 * 19.0),
                    Vec2::new(74.0, 16.0),
                );
                if let Some(n) = chip(cx.ui, cr, &format!("chip{i}{axis}"), axis, opts, cur_i, &th) {
                    p.expr["plates"][i][axis] = json!(opts[n].0);
                    let what = if axis == "y" { "height" } else { "sideways" };
                    cx.touch_lcd(&format!("{} {what}", plate_spec(i).0), opts[n].1);
                }
            }
        }
        let _ = (solo, now, cmds);
    }

    /// The Keys section, its top edge at `y`. Height 270.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_keys(&mut self, cx: &mut Cx, y: f32, p: &mut Patch, d: &Patch, out: &mut Sink) {
        cx.section(54.0, y, 1812.0, 270.0, "Keys");
        let th = cx.th;
        let painter = cx.ui.painter().clone();
        // Left: Latch, Tune, Voices, Pressure
        let latch = boolean(&p.keys, "latch");
        if cx.key(
            121.0,
            y + 44.0,
            30.0,
            th.keys.yellow,
            Some(latch),
            "Latch",
            "keys-latch",
        ) {
            p.keys["latch"] = json!(!latch);
            if latch {
                self.keys.release_latched(out);
            }
            cx.touch_lcd("Keys latch", if latch { "OFF" } else { "ON" });
        }
        if cx.key(
            166.0,
            y + 44.0,
            30.0,
            th.keys.orange,
            Some(self.keys.tuning),
            "Tune",
            "keys-tune",
        ) {
            self.keys.tuning = !self.keys.tuning;
            cx.touch_lcd("Keys tune mode", if self.keys.tuning { "Drag a strip" } else { "OFF" });
        }
        cx.group_label(143.0, y + 84.0, "Voices");
        let mut v = (num(&p.keys, "voices", 4.0).round().clamp(1.0, 4.0) - 1.0) as usize;
        if cx.radio(
            &[90.0, 126.0, 162.0, 198.0],
            y + 123.0,
            30.0,
            th.keys.cream,
            "Keys voices",
            &["Mono", "2", "3", "4"],
            &mut v,
        ) {
            p.keys["voices"] = json!(v + 1);
        }
        cx.group_label(143.0, y + 164.0, "Pressure");
        let labels: Vec<&str> = PRESSURE.iter().map(|o| o.1).collect();
        radio_json(
            cx,
            &mut p.keys,
            "pressure",
            &PRESSURE,
            &[108.0, 144.0, 180.0],
            y + 205.0,
            th.keys.cream,
            "Keys pressure",
            &labels,
        );
        cx.group_label(144.0, y + 247.0, "Keys A–\\ play · Z / X octave");

        // Voice
        let rule = |x: f32, top: f32| {
            painter.line_segment(
                [Pos2::new(x, y + top) + cx.o, Pos2::new(x, y + 252.0) + cx.o],
                Stroke::new(1.0, th.frame),
            )
        };
        rule(235.0, 40.0);
        rule(526.0, 40.0);
        rule(750.0, 40.0);
        let title = |x: f32, s: &str| {
            if th.style.upper {
                text(
                    &painter,
                    Pos2::new(x, y + 50.0) + cx.o,
                    Align2::LEFT_CENTER,
                    &s.to_uppercase(),
                    font(th.style.title, 10.5),
                    th.legend_dim,
                    2.0,
                )
            } else {
                text(
                    &painter,
                    Pos2::new(x, y + 50.0) + cx.o,
                    Align2::LEFT_CENTER,
                    s,
                    font(th.style.title, 12.0),
                    th.legend_dim,
                    0.0,
                )
            }
        };
        title(250.0, "Voice");
        title(541.0, "Filter");
        title(765.0, "LFO");
        let (pitch, tone, modu) = (Some(th.fam_pitch), Some(th.fam_tone), Some(th.fam_mod));
        let k = &mut p.keys;
        let dk = &d.keys;
        let (r1, r2) = (y + 86.0, y + 172.0);
        let mut w = index_of(&WAVES, string(k, "wave", "triangle")).unwrap_or(1);
        let dw = index_of(&WAVES, string(dk, "wave", "triangle")).unwrap_or(1);
        if cx.knob_steps(
            281.0,
            r1,
            SM,
            "Keys wave",
            "Wave",
            &mut w,
            WAVES.len(),
            dw,
            tone,
            &|i| WAVES[i].1.into(),
            &|i| WAVES[i].1.into(),
        ) {
            k["wave"] = json!(WAVES[w].0);
        }
        let mut oct = num(k, "octave", 2.0).round().clamp(0.0, 4.0) as usize;
        if cx.knob_steps(
            349.0,
            r1,
            SM,
            "Keys octave",
            "Octave",
            &mut oct,
            5,
            num(dk, "octave", 2.0) as usize,
            pitch,
            &|i| fmt_oct(i as i32),
            &|i| fmt_oct(i as i32),
        ) {
            k["octave"] = json!(oct);
        }
        let mut sc = SCALES
            .iter()
            .position(|s| s.0 == string(k, "scale", "all"))
            .unwrap_or(0);
        let dsc = SCALES
            .iter()
            .position(|s| s.0 == string(dk, "scale", "all"))
            .unwrap_or(0);
        if cx.knob_steps(
            415.0,
            r1,
            SM,
            "Keys scale",
            "Scale",
            &mut sc,
            SCALES.len(),
            dsc,
            pitch,
            &|i| SCALES[i].1.into(),
            &|i| SCALES[i].1.into(),
        ) {
            k["scale"] = json!(SCALES[sc].0);
        }
        knob_json(
            cx,
            k,
            dk,
            "glide",
            0.15,
            (481.0, r1),
            "Keys glide",
            "Glide",
            |v| log(0.005, 5.0, v),
            pitch,
            &fmt_sec,
        );
        knob_json(
            cx,
            k,
            dk,
            "attack",
            0.05,
            (281.0, r2),
            "Keys attack",
            "Attack",
            |v| log(0.005, 10.0, v),
            None,
            &fmt_sec,
        );
        knob_json(
            cx,
            k,
            dk,
            "release",
            1.5,
            (349.0, r2),
            "Keys release",
            "Release",
            |v| log(0.01, 20.0, v),
            None,
            &fmt_sec,
        );
        knob_json(
            cx,
            k,
            dk,
            "level",
            0.6,
            (415.0, r2),
            "Keys level",
            "Level",
            |v| lin(0.0, 1.0, v, 0.0),
            None,
            &fmt_pct,
        );
        knob_json(
            cx,
            k,
            dk,
            "pan",
            0.0,
            (481.0, r2),
            "Keys pan",
            "Pan",
            |v| lin(-1.0, 1.0, v, 0.0),
            None,
            &fmt_pan,
        );

        // Filter
        let labels: Vec<&str> = KEYS_FILTERS.iter().map(|o| o.1).collect();
        radio_json(
            cx,
            k,
            "filter",
            &KEYS_FILTERS,
            &[580.0, 616.0, 652.0, 691.0],
            y + 103.0,
            th.keys.orange,
            "Keys filter type",
            &labels,
        );
        knob_json(
            cx,
            k,
            dk,
            "tone",
            0.6,
            (572.0, y + 157.0),
            "Keys cutoff",
            "Cutoff",
            |v| lin(0.0, 1.0, v, 0.0),
            tone,
            &|v| fmt_hz(cutoff_hz(v)),
        );
        knob_json(
            cx,
            k,
            dk,
            "reso",
            0.7,
            (640.0, y + 157.0),
            "Keys resonance",
            "Reso",
            |v| log(0.1, 20.0, v),
            tone,
            &|v| format!("{v:.1}"),
        );
        knob_json(
            cx,
            k,
            dk,
            "drive",
            0.0,
            (705.0, y + 157.0),
            "Keys drive",
            "Drive",
            |v| lin(0.0, 1.0, v, 0.0),
            tone,
            &fmt_pct,
        );

        // LFO
        let cur = string(k, "lfoShape", "sine").to_string();
        let mut s = index_of(&LFO_SHAPES, &cur).unwrap_or(0);
        for (i, &kx) in [840.0, 876.0, 912.0, 948.0].iter().enumerate() {
            if cx.key(
                kx,
                y + 103.0,
                30.0,
                th.keys.cream,
                Some(i == s),
                "",
                &format!("keys-lfo{i}"),
            ) && i != s
            {
                s = i;
                k["lfoShape"] = json!(LFO_SHAPES[i].0);
                cx.touch_lcd("Keys LFO wave", LFO_SHAPES[i].1);
            }
            wave_icon(cx.ui.painter(), cx.at(kx, y + 123.0), i, th.legend);
        }
        knob_json(
            cx,
            k,
            dk,
            "lfoRate",
            5.5,
            (794.0, y + 157.0),
            "Keys LFO rate",
            "Rate",
            |v| log(0.05, 12.0, v),
            modu,
            &|v| format!("{v:.2} Hz"),
        );
        knob_json(
            cx,
            k,
            dk,
            "vibrato",
            0.1,
            (860.0, y + 157.0),
            "Keys LFO to pitch (vibrato)",
            "Pitch",
            |v| lin(0.0, 1.0, v, 0.0),
            modu,
            &fmt_pct,
        );
        knob_json(
            cx,
            k,
            dk,
            "lfoFilter",
            0.0,
            (926.0, y + 157.0),
            "Keys LFO to filter",
            "Filter",
            |v| lin(0.0, 1.0, v, 0.0),
            modu,
            &fmt_pct,
        );
        knob_json(
            cx,
            k,
            dk,
            "lfoLevel",
            0.0,
            (992.0, y + 157.0),
            "Keys LFO to level (tremolo)",
            "Level",
            |v| lin(0.0, 1.0, v, 0.0),
            modu,
            &fmt_pct,
        );

        // One or two octaves, strips or a piano keyboard: tabs on the section's top edge.
        if tab(cx, 1158.0, y, "2 octaves", self.keys.two, "keys-two") {
            self.keys.two = !self.keys.two;
            cx.touch_lcd("Keys range", if self.keys.two { "2 octaves" } else { "1 octave" });
        }
        if tab(cx, 1246.0, y, "Piano", self.keys.piano, "keys-piano") {
            self.keys.piano = !self.keys.piano;
            cx.touch_lcd("Keys layout", if self.keys.piano { "Piano" } else { "Strips" });
        }

        // The strips or keys
        self.keys.tidy(out);
        let bed = Rect::from_min_size(Pos2::new(1039.0, y + 21.0), Vec2::new(816.0, 236.0));
        self.keys.bed = bed;
        let n = self.keys.count();
        let deg = scale_degrees(p);
        let walk = &deg[..deg.len() - 1];
        // The computer keys' letters, by position.
        let mut letter: Vec<Option<&str>> = vec![None; n];
        for (k, l) in KEY_LABELS.iter().enumerate() {
            let pos = walk[k % walk.len()] + 12 * (k / walk.len());
            if pos < n {
                letter[pos] = Some(l);
            }
        }
        if let Some(l) = KEY_LABELS.get(walk.len()) {
            if letter[12].is_none() {
                letter[12] = Some(l); // the key that reaches the octave
            }
        }
        let mut level = vec![None::<f64>; n];
        for (id, a) in &self.keys.active {
            if a.idx < n && out.sounding(*id, a) {
                level[a.idx] = Some(level[a.idx].unwrap_or(0.0).max(a.p));
            }
        }
        // Where each position goes.
        let mut at: Vec<(Rect, bool)> = Vec::with_capacity(n);
        if self.keys.piano {
            let whites = (0..n).filter(|&i| !is_black(deg_oct(i).0)).count();
            let ww = bed.width() / whites as f32;
            let mut w = 0;
            for i in 0..n {
                if is_black(deg_oct(i).0) {
                    let x = bed.left() + w as f32 * ww;
                    let r = Rect::from_min_size(
                        Pos2::new(x - ww * 0.31, bed.top()),
                        Vec2::new(ww * 0.62, bed.height() * 0.6),
                    );
                    at.push((r, true));
                } else {
                    let r = Rect::from_min_size(
                        Pos2::new(bed.left() + w as f32 * ww + 1.5, bed.top()),
                        Vec2::new(ww - 3.0, bed.height()),
                    );
                    at.push((r, false));
                    w += 1;
                }
            }
        } else {
            let step = bed.width() / n as f32;
            for i in 0..n {
                let r = Rect::from_min_size(
                    Pos2::new(bed.left() + i as f32 * step, bed.top()),
                    Vec2::new(step * 0.9, bed.height()),
                );
                at.push((r, false));
            }
        }
        self.keys.keys_at = at.clone();
        let ink = Color32::from_rgb(0xec, 0xe8, 0xdd);
        let narrow = n > NUM_KEYS;
        // Whites (and strips) first, then the black keys over them.
        let order: Vec<usize> = (0..n)
            .filter(|&i| !at[i].1)
            .chain((0..n).filter(|&i| at[i].1))
            .collect();
        for i in order {
            let (r, black) = at[i];
            let r = r.translate(cx.o);
            let (d, _) = deg_oct(i);
            let off = !deg.contains(&d) && !self.keys.tuning;
            let (ratio, name) = key_ratio(d);
            let tune = p.keys["tune"].get(d).and_then(Value::as_f64).unwrap_or(0.0);
            let hz = if self.keys.tuning {
                fmt_cents(tune)
            } else {
                fmt_hz(pos_hz(p, i)).replace(" Hz", "")
            };
            let (label_ink, top_y) = if self.keys.piano && !black {
                (Color32::from_rgb(0x22, 0x21, 0x1f), r.bottom() - 70.0)
            } else {
                (ink, r.top() + 16.0)
            };
            if self.keys.piano {
                piano_key(&painter, r, black);
            } else {
                strip(&painter, r, &th);
            }
            if let Some(pv) = level[i] {
                let h = (0.08 + pv * 0.88) as f32;
                glow(&painter, r, h, th.led);
                dot(&painter, Pos2::new(r.center().x, r.bottom() - r.height() * h));
            }
            let small = narrow || (self.keys.piano && black);
            text(
                &painter,
                Pos2::new(r.center().x, top_y),
                Align2::CENTER_CENTER,
                ratio,
                font(F_LEGEND_BOLD, if small { 10.5 } else { 13.0 }),
                label_ink,
                if small { 0.0 } else { 0.6 },
            );
            if !small {
                let nm = name.split(" · ").nth(1).unwrap_or("").to_uppercase();
                text(
                    &painter,
                    Pos2::new(r.center().x, top_y + 15.0),
                    Align2::CENTER_CENTER,
                    &nm,
                    font(F_LEGEND, 8.5),
                    label_ink.gamma_multiply(0.6),
                    0.8,
                );
            }
            if !narrow || self.keys.tuning {
                let hz_ink = if self.keys.piano && !black {
                    label_ink
                } else if th.display.paper {
                    // A paper display's ink is dark: on the dark strips use the accent.
                    th.accent
                } else {
                    th.display.ink
                };
                text(
                    &painter,
                    Pos2::new(r.center().x, r.bottom() - 36.0),
                    Align2::CENTER_CENTER,
                    &hz.to_uppercase(),
                    font(F_MONO, if small { 9.0 } else { 10.5 }),
                    hz_ink,
                    0.0,
                );
            }
            if let Some(l) = letter[i] {
                let kr = Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - 16.0), Vec2::new(16.0, 14.0));
                painter.rect_stroke(
                    kr,
                    CornerRadius::same(2),
                    Stroke::new(1.0, label_ink.gamma_multiply(0.5)),
                    StrokeKind::Inside,
                );
                text(
                    &painter,
                    kr.center(),
                    Align2::CENTER_CENTER,
                    l,
                    font(F_LEGEND_BOLD, 9.5),
                    label_ink,
                    0.0,
                );
            }
            if self.keys.tuning {
                painter.rect_stroke(r, CornerRadius::same(5), Stroke::new(1.5, FOCUS), StrokeKind::Inside);
            }
            if off {
                let veil = if self.keys.piano && !black {
                    Color32::from_black_alpha(110)
                } else {
                    th.panel.gamma_multiply(0.7)
                };
                painter.rect_filled(r.expand(1.0), CornerRadius::same(5), veil);
            }
        }
        // Double-click a strip in Tune mode to reset its tuning.
        if self.keys.tuning
            && cx
                .ui
                .input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary))
        {
            if let Some(pos) = cx.ui.input(|i| i.pointer.interact_pos()) {
                // Pointer positions are in window coordinates; this section may be in a scaled layer.
                let to_global = cx
                    .ui
                    .ctx()
                    .layer_transform_to_global(cx.ui.layer_id())
                    .unwrap_or_default();
                let pos = to_global.inverse() * pos - cx.o;
                if bed.contains(pos) {
                    let i = deg_oct(self.keys.strip_at(pos)).0;
                    if let Some(t) = p.keys["tune"].get_mut(i) {
                        *t = json!(0);
                    }
                    cx.touch_lcd(&format!("Keys tune {}", key_ratio(i).0), &fmt_cents(0.0));
                }
            }
        }
    }

    /// Route this frame's contacts to the plates and strips.
    pub fn gestures(
        &mut self,
        ui: &Ui,
        space: Space,
        contacts: &[Contact],
        p: &mut Patch,
        show: (bool, bool),
        out: &mut Sink,
    ) {
        for c in contacts {
            if c.phase == Phase::Start && covered(ui, space, c.pos) {
                continue;
            }
            if show.0 {
                let mut lcd = None;
                let used = self.expr.gesture(c, p, out.now, &mut lcd);
                if let Some((a, b)) = lcd {
                    out.show(a, b);
                }
                if used {
                    continue;
                }
            }
            if show.1 {
                self.keys.gesture(c, p, out);
            }
        }
    }
}

/// A Keys strip: a dark, rounded touch plate with a centre hairline.
/// A piano key: ivory, or black and shorter, lit from the top.
fn piano_key(p: &egui::Painter, r: Rect, black: bool) {
    let radius = CornerRadius {
        nw: 0,
        ne: 0,
        sw: 4,
        se: 4,
    };
    p.rect_filled(r.translate(Vec2::new(0.0, 3.0)), radius, Color32::from_black_alpha(140));
    p.rect_filled(r.expand(1.0), radius, Color32::BLACK);
    let (top, bot) = if black {
        (Color32::from_rgb(0x2a, 0x29, 0x27), Color32::from_rgb(0x0c, 0x0c, 0x0c))
    } else {
        (Color32::from_rgb(0xf4, 0xf1, 0xe8), Color32::from_rgb(0xdc, 0xd7, 0xc9))
    };
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.right_bottom(), bot);
    mesh.colored_vertex(r.left_bottom(), bot);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
    if black {
        // The lit front edge of a black key.
        let lip = Rect::from_min_max(
            Pos2::new(r.left() + 2.0, r.bottom() - 7.0),
            Pos2::new(r.right() - 2.0, r.bottom() - 2.0),
        );
        p.rect_filled(lip, CornerRadius::same(2), Color32::from_white_alpha(22));
    }
}

fn strip(p: &egui::Painter, r: Rect, th: &Theme) {
    p.rect_filled(
        r.translate(Vec2::new(0.0, 3.0)),
        CornerRadius::same(5),
        Color32::from_black_alpha(140),
    );
    p.rect_filled(r.expand(1.0), CornerRadius::same(6), Color32::BLACK);
    let top = Color32::from_rgb(0x24, 0x23, 0x22);
    let bot = Color32::from_rgb(0x12, 0x12, 0x12);
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.right_bottom(), bot);
    mesh.colored_vertex(r.left_bottom(), bot);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
    p.line_segment(
        [
            Pos2::new(r.center().x, r.top() + 44.0),
            Pos2::new(r.center().x, r.bottom() - 50.0),
        ],
        Stroke::new(1.0, Color32::from_white_alpha(14)),
    );
    p.rect_stroke(
        r,
        CornerRadius::same(5),
        Stroke::new(1.0, Color32::from_white_alpha(22)),
        StrokeKind::Inside,
    );
    let _ = th;
}

/// A plate's chip: a small menu showing what an axis plays.
fn chip(ui: &mut Ui, r: Rect, id: &str, axis: &str, opts: &[(&str, &str)], cur: usize, th: &Theme) -> Option<usize> {
    let arrow = if axis == "y" { "↕" } else { "↔" };
    let label = format!("{arrow} {}", opts[cur].1.to_uppercase());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(3), Color32::from_rgb(0x16, 0x16, 0x15));
    p.rect_stroke(
        r,
        CornerRadius::same(3),
        Stroke::new(1.0, Color32::from_white_alpha(if opts.len() > 1 { 60 } else { 25 })),
        StrokeKind::Inside,
    );
    text(
        p,
        r.center(),
        Align2::CENTER_CENTER,
        &label,
        font(F_LEGEND_BOLD, 9.5),
        Color32::from_rgb(0xec, 0xe8, 0xdd),
        0.9,
    );
    let _ = th;
    if opts.len() < 2 {
        return None;
    }
    let resp = ui
        .interact(r, egui::Id::new(("chip", id)), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let mut picked = None;
    egui::Popup::menu(&resp).show(|ui| {
        for (i, o) in opts.iter().enumerate() {
            if ui.selectable_label(i == cur, o.1).clicked() && i != cur {
                picked = Some(i);
            }
        }
    });
    picked
}
