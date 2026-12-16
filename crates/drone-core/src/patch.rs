//! The patch format, shared with the browser version: the same JSON, field for field, so patches and
//! exported `.dronebox.json` files move freely between the two.
//!
//! Loading follows the browser's `normalize()`: whatever comes in is merged onto [`default_value`], one
//! field at a time and only where the type matches, so partial, older or damaged patches never break the
//! app. The Keys, expression plates and sequencer (`keys`, `expr`, `seq`) aren't played by the native
//! engine yet, but they are checked the same way and kept, so nothing is lost on a round trip.
//!
//! `fx` (the effects bank) is native only: the browser version ignores it. See `crate::fx`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub const NUM_OSC: usize = 6;
/// Keys strips: the 12 intervals plus the octave.
pub const NUM_KEYS: usize = 13;

pub const NOTE_NAMES: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
/// Just-intonation intervals: (ratio, label).
pub const RATIOS: [(&str, &str); 12] = [
    ("1/1", "1/1 · unison"),
    ("16/15", "16/15 · min 2nd"),
    ("9/8", "9/8 · maj 2nd"),
    ("6/5", "6/5 · min 3rd"),
    ("5/4", "5/4 · maj 3rd"),
    ("4/3", "4/3 · 4th"),
    ("7/5", "7/5 · tritone"),
    ("3/2", "3/2 · 5th"),
    ("8/5", "8/5 · min 6th"),
    ("5/3", "5/3 · maj 6th"),
    ("7/4", "7/4 · harm. 7th"),
    ("15/8", "15/8 · maj 7th"),
];
/// Oscillator waves: (id, name). The order is the engine's wave index.
pub const WAVES: [(&str, &str); 7] = [
    ("sine", "Sine"),
    ("triangle", "Triangle"),
    ("warm", "Warm"),
    ("sawtooth", "Saw"),
    ("hollow", "Hollow"),
    ("square", "Square"),
    ("organ", "Organ"),
];
pub const LFO_TARGETS: [(&str, &str); 5] = [
    ("off", "Off"),
    ("filter", "Filter"),
    ("pitch", "Pitch"),
    ("volume", "Volume"),
    ("pan", "Pan"),
];
/// The LFO shapes. Pump is the native app's own (the browser version plays it as a sine).
pub const LFO_SHAPES: [(&str, &str); 5] = [
    ("sine", "Sine"),
    ("triangle", "Triangle"),
    ("square", "Square"),
    ("sawtooth", "Saw"),
    ("pump", "Pump"),
];
/// Tempo-synced LFO lengths: (id in the patch, name), slowest first. One LFO cycle lasts
/// `LFO_DIV_BEATS` beats of the Transport (in Free time a beat is a second).
pub const LFO_DIVS: [(&str, &str); 13] = [
    ("4bars", "4 bars"),
    ("2bars", "2 bars"),
    ("1bar", "1 bar"),
    ("1/2", "1/2"),
    ("1/4d", "1/4."),
    ("1/4", "1/4"),
    ("1/8d", "1/8."),
    ("1/4t", "1/4T"),
    ("1/8", "1/8"),
    ("1/8t", "1/8T"),
    ("1/16", "1/16"),
    ("1/16t", "1/16T"),
    ("1/32", "1/32"),
];
pub const LFO_DIV_BEATS: [f64; 13] = [
    16.0,
    8.0,
    4.0,
    2.0,
    1.5,
    1.0,
    0.75,
    2.0 / 3.0,
    0.5,
    1.0 / 3.0,
    0.25,
    1.0 / 6.0,
    0.125,
];
/// The length a newly synced LFO starts on: a quarter note.
pub const LFO_DIV_DEFAULT: &str = "1/4";
/// `LFO_DIV_DEFAULT`'s place in `LFO_DIVS`.
pub const LFO_DIV_DEFAULT_INDEX: usize = 5;
pub const FILTER_TYPES: [(&str, &str); 5] = [
    ("lowpass", "LPF"),
    ("bandpass", "BPF"),
    ("highpass", "HPF"),
    ("notch", "Notch"),
    ("ladder", "Ladder"),
];
pub const NOISE_COLOURS: [(&str, &str); 3] = [("white", "White"), ("pink", "Pink"), ("brown", "Brown")];

/// The index of `id` in a list of (id, name) pairs, if it's there.
pub fn index_of(list: &[(&str, &str)], id: &str) -> Option<usize> {
    list.iter().position(|(i, _)| *i == id)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Root {
    pub note: f64,
    pub octave: f64,
    pub a4: f64,
    pub glide: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Osc {
    pub on: bool,
    pub wave: String,
    pub ratio: String,
    pub oct: f64,
    pub detune: f64,
    pub level: f64,
    pub pan: f64,
    pub drift: f64,
    pub fold: f64,
    pub fm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Noise {
    pub color: String,
    pub level: f64,
    pub pan: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    #[serde(rename = "type")]
    pub kind: String,
    pub cutoff: f64,
    pub q: f64,
    pub drive: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lfo {
    pub target: String,
    pub shape: String,
    pub rate: f64,
    pub depth: f64,
    /// Native only (0.8.1): keep time with the Transport, one cycle every `div` (see `LFO_DIVS`),
    /// instead of running free at `rate`. The browser version ignores both and runs at `rate`.
    #[serde(default)]
    pub sync: bool,
    #[serde(default = "lfo_div_default")]
    pub div: String,
}

fn lfo_div_default() -> String {
    LFO_DIV_DEFAULT.to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Env {
    pub attack: f64,
    pub release: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delay {
    pub time: f64,
    pub feedback: f64,
    pub tone: f64,
    pub mix: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reverb {
    pub decay: f64,
    pub mix: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Master {
    pub volume: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub name: String,
    pub root: Root,
    pub oscs: [Osc; NUM_OSC],
    pub noise: Noise,
    pub filter: Filter,
    pub lfos: [Lfo; 2],
    pub env: Env,
    pub delay: Delay,
    pub reverb: Reverb,
    pub master: Master,
    /// The Keys (added in 0.3). Not played natively yet; kept as loaded.
    pub keys: Value,
    /// Expression plates (added in 0.4). Not played natively yet; kept as loaded.
    pub expr: Value,
    /// Sequencer (added in 0.5). Not played natively yet; kept as loaded.
    pub seq: Value,
    /// The effects bank (native 0.7; the browser version doesn't have it). See `fx`.
    pub fx: Value,
    /// The native sequencer (0.8; the browser's own is `seq`, kept as it was). See `crate::seq`.
    pub sequencer: Value,
}

impl Default for Patch {
    fn default() -> Self {
        Patch::from_value(&default_value())
    }
}

/// One oscillator, in the browser's `osc()` argument order.
#[allow(clippy::too_many_arguments)]
pub fn osc(
    wave: &str,
    ratio: &str,
    oct: f64,
    detune: f64,
    level: f64,
    pan: f64,
    drift: f64,
    on: bool,
    fold: f64,
    fm: f64,
) -> Value {
    json!({"on": on, "wave": wave, "ratio": ratio, "oct": oct, "detune": detune, "level": level,
           "pan": pan, "drift": drift, "fold": fold, "fm": fm})
}

/// The browser's `defaultPatch()`.
pub fn default_value() -> Value {
    let mut oscs = vec![osc("sine", "1/1", 0.0, 0.0, 0.7, 0.0, 2.0, true, 0.0, 0.0)];
    for _ in 1..NUM_OSC {
        oscs.push(osc("sine", "1/1", 0.0, 0.0, 0.5, 0.0, 2.0, false, 0.0, 0.0));
    }
    let mut plates: Vec<Value> = (0..NUM_OSC).map(|_| json!({"y": "fold", "x": "bend"})).collect();
    plates.push(json!({"y": "cut", "x": "res"}));
    plates.push(json!({"y": "throw", "x": "bal"}));
    plates.push(json!({"y": "bloom", "x": "off"}));
    json!({
        "name": "Init",
        "root": {"note": 0, "octave": 2, "a4": 440, "glide": 0.5},
        "oscs": oscs,
        "noise": {"color": "pink", "level": 0, "pan": 0},
        "filter": {"type": "lowpass", "cutoff": 4000, "q": 0.7, "drive": 0},
        "lfos": [
            {"target": "filter", "shape": "sine", "rate": 0.08, "depth": 0.25, "sync": false, "div": LFO_DIV_DEFAULT},
            {"target": "pan", "shape": "sine", "rate": 0.05, "depth": 0.4, "sync": false, "div": LFO_DIV_DEFAULT}
        ],
        "env": {"attack": 4, "release": 6},
        "delay": {"time": 0.6, "feedback": 0.35, "tone": 3000, "mix": 0.15},
        "reverb": {"decay": 5, "mix": 0.35},
        "master": {"volume": 0.7},
        "keys": {"wave": "triangle", "octave": 2, "scale": "all", "glide": 0.15, "vibrato": 0.1, "tone": 0.6,
                 "attack": 0.05, "release": 1.5, "level": 0.6, "pan": 0, "pressure": "both", "latch": false,
                 "voices": 4, "filter": "lowpass", "reso": 0.7, "drive": 0,
                 "lfoShape": "sine", "lfoRate": 5.5, "lfoFilter": 0, "lfoLevel": 0,
                 "tune": vec![0; NUM_KEYS]},
        "expr": {"release": "spring", "attack": 0.3, "ret": 1.5, "swell": true, "plates": plates},
        "seq": {"mode": "tempo", "bpm": 80, "chain": false, "quant": "16", "pat": 0,
                "patterns": (0..4).map(|_| json!({"len": 16, "notes": [], "lanes": {}})).collect::<Vec<_>>()},
        "fx": crate::fx::default_value(),
        "sequencer": crate::seq::default_value()
    })
}

fn same_kind(a: &Value, b: &Value) -> bool {
    matches!(
        (a, b),
        (Value::Number(_), Value::Number(_)) | (Value::String(_), Value::String(_)) | (Value::Bool(_), Value::Bool(_))
    )
}

/// The browser's `merge()`: copy each field of `base` from `src` where `src` has it with the same type.
/// Arrays are skipped (they're handled one by one by the caller); objects are merged field by field.
fn merge(base: &mut Value, src: &Value) {
    let (Some(b), Some(s)) = (base.as_object_mut(), src.as_object()) else {
        return;
    };
    for (k, bv) in b.iter_mut() {
        let Some(sv) = s.get(k) else { continue };
        match bv {
            Value::Array(_) => {}
            Value::Object(_) => merge(bv, sv),
            _ => {
                if same_kind(bv, sv) {
                    *bv = sv.clone();
                }
            }
        }
    }
}

/// JavaScript truthiness, for `if (p.oscs[i])` and friends.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// A JSON number, written as an integer when it is one (as JavaScript writes it), so a loaded patch
/// saves back the same way.
fn jnum(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

fn num(x: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    x.and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(lo, hi))
}

/// The browser's `cleanPattern()`: a saved sequencer pattern, checked field by field.
pub fn clean_pattern(src: &Value, dp: &Value) -> Value {
    let Some(src) = src.as_object() else { return dp.clone() };
    let dlen = dp["len"].as_f64().unwrap_or(16.0);
    let len = match src.get("len").and_then(Value::as_f64) {
        Some(l) if l > 0.0 => num(src.get("len"), 0.25, 3600.0).unwrap_or(dlen),
        _ => dlen,
    };
    let mut notes = Vec::new();
    if let Some(arr) = src.get("notes").and_then(Value::as_array) {
        for n in arr {
            if notes.len() >= 2000 {
                break;
            }
            let Some(o) = n.as_object() else { continue };
            let t = num(o.get("t"), 0.0, len);
            let d = num(o.get("d"), 0.01, len);
            let idx = o
                .get("idx")
                .and_then(Value::as_f64)
                .map(f64::round)
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(0.0, (NUM_KEYS - 1) as f64));
            let oct = o
                .get("oct")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
                .map(|v| v.round().clamp(-3.0, 3.0))
                .unwrap_or(0.0);
            let p = match o.get("p") {
                None | Some(Value::Null) => Some(0.75),
                v => num(v, 0.0, 1.0),
            };
            if let (Some(t), Some(d), Some(idx), Some(p)) = (t, d, idx, p) {
                notes.push(json!({"t": jnum(t), "d": jnum(d), "idx": jnum(idx), "oct": jnum(oct), "p": jnum(p)}));
            }
        }
    }
    let mut lanes = Map::new();
    if let Some(obj) = src.get("lanes").and_then(Value::as_object) {
        for (k, pts) in obj {
            let Some(pts) = pts.as_array() else { continue };
            let mut ok: Vec<Value> = pts
                .iter()
                .filter(|q| {
                    q.as_array().is_some_and(|q| {
                        q.len() >= 2
                            && num(q.first(), 0.0, len).is_some()
                            && q[1..].iter().all(|x| match x {
                                Value::Number(n) => n.as_f64().is_some_and(f64::is_finite),
                                Value::String(s) => s.encode_utf16().count() < 40,
                                _ => false,
                            })
                    })
                })
                .take(20000)
                .cloned()
                .collect();
            if !ok.is_empty() {
                ok.sort_by(|a, b| a[0].as_f64().unwrap_or(0.0).total_cmp(&b[0].as_f64().unwrap_or(0.0)));
                lanes.insert(k.chars().take(60).collect(), Value::Array(ok));
            }
        }
    }
    json!({"len": jnum(len), "notes": notes, "lanes": lanes})
}

/// The browser's `normalize()`, returning the merged JSON.
pub fn normalize_value(p: &Value) -> Value {
    let mut d = default_value();
    if !p.is_object() {
        return d;
    }
    merge(&mut d, p);
    let each = |d: &mut Value, key: &str, n: usize| {
        if let Some(arr) = p[key].as_array() {
            for i in 0..n {
                if let Some(v) = arr.get(i).filter(|v| truthy(v)) {
                    merge(&mut d[key][i], v);
                }
            }
        }
    };
    each(&mut d, "oscs", NUM_OSC);
    each(&mut d, "lfos", 2);
    if let Some(pats) = p["seq"]["patterns"].as_array() {
        for i in 0..4 {
            let dp = d["seq"]["patterns"][i].clone();
            d["seq"]["patterns"][i] = clean_pattern(pats.get(i).unwrap_or(&Value::Null), &dp);
        }
    }
    if let Some(plates) = p["expr"]["plates"].as_array() {
        for i in 0..9 {
            if let Some(v) = plates.get(i).filter(|v| truthy(v)) {
                merge(&mut d["expr"]["plates"][i], v);
            }
        }
    }
    d["fx"] = crate::fx::normalize(&p["fx"]);
    d["sequencer"] = crate::seq::normalize(&p["sequencer"]);
    if let Some(tune) = p["keys"]["tune"].as_array() {
        d["keys"]["tune"] = (0..NUM_KEYS)
            .map(|i| {
                jnum(
                    tune.get(i)
                        .and_then(Value::as_f64)
                        .map(|c| c.clamp(-50.0, 50.0))
                        .unwrap_or(0.0),
                )
            })
            .collect();
    }
    d
}

impl Patch {
    /// Load any JSON as a patch, the browser's way (see the module notes). Never fails.
    pub fn from_value(v: &Value) -> Patch {
        let d = normalize_value(v);
        // The merged value always has the default's shape and types, so this can't fail.
        serde_json::from_value(d).expect("a normalized patch always deserializes")
    }

    /// Load a patch from JSON text. Fails only if the text isn't JSON.
    pub fn from_json(text: &str) -> Result<Patch, String> {
        let v: Value =
            serde_json::from_str(text).map_err(|_| "That file doesn't look like a Drone Box patch.".to_string())?;
        if !v.is_object() {
            return Err("That file doesn't look like a Drone Box patch.".into());
        }
        Ok(Patch::from_value(&v))
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| default_value())
    }

    /// Pretty JSON, as the browser's Export writes it.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// The root note's frequency.
    pub fn root_hz(&self) -> f64 {
        let midi = 12.0 * (self.root.octave + 1.0) + self.root.note;
        self.root.a4 * 2f64.powf((midi - 69.0) / 12.0)
    }

    /// An oscillator's frequency: root × interval × octave.
    pub fn osc_hz(&self, i: usize) -> f64 {
        let o = &self.oscs[i];
        self.root_hz() * parse_ratio(&o.ratio) * 2f64.powf(o.oct)
    }
}

/// "3/2" → 1.5. Anything unreadable plays the root (1/1).
pub fn parse_ratio(r: &str) -> f64 {
    let mut it = r.split('/').map(|s| s.trim().parse::<f64>());
    match (it.next(), it.next()) {
        (Some(Ok(a)), Some(Ok(b))) if b != 0.0 && (a / b).is_finite() => a / b,
        (Some(Ok(a)), None) if a.is_finite() => a,
        _ => 1.0,
    }
}

/// The browser's `preset()`: the default patch with whole sections replaced, then normalized.
fn preset(name: &str, over: Value) -> Patch {
    let mut p = default_value();
    if let (Some(d), Some(o)) = (p.as_object_mut(), over.as_object()) {
        for (k, v) in o {
            d.insert(k.clone(), v.clone());
        }
        d.insert("name".into(), json!(name));
    }
    Patch::from_value(&p)
}

/// The factory patches, the same as the browser's `FACTORY`.
pub fn factory() -> Vec<Patch> {
    let o = osc;
    vec![
        preset(
            "Tanpura Fifths",
            json!({
                "root": {"note": 0, "octave": 2, "a4": 440, "glide": 0.5},
                "oscs": [o("warm","1/1",0.,0.,0.7,-0.2,2.,true,0.,0.), o("warm","3/2",0.,1.5,0.5,0.25,3.,true,0.,0.), o("warm","1/1",1.,3.,0.35,0.4,3.,true,0.,0.),
                         o("sine","1/1",-1.,0.,0.55,0.,1.,true,0.,0.), o("sine","5/4",1.,-2.,0.12,-0.5,4.,true,0.,0.), o("hollow","3/2",1.,-1.,0.15,0.6,4.,false,0.,0.)],
                "filter": {"type": "lowpass", "cutoff": 1800, "q": 1.2},
                "lfos": [{"target":"filter","shape":"sine","rate":0.07,"depth":0.3},{"target":"pan","shape":"triangle","rate":0.03,"depth":0.5}],
                "env": {"attack": 6, "release": 8}, "delay": {"time": 0.45, "feedback": 0.4, "tone": 2500, "mix": 0.2}, "reverb": {"decay": 6, "mix": 0.45}
            }),
        ),
        preset(
            "Dark Cathedral",
            json!({
                "root": {"note": 9, "octave": 1, "a4": 440, "glide": 1},
                "oscs": [o("organ","1/1",0.,0.,0.6,0.,1.,true,0.,0.), o("organ","3/2",0.,-1.,0.45,-0.3,2.,true,0.,0.), o("organ","1/1",1.,2.,0.4,0.3,2.,true,0.,0.),
                         o("organ","6/5",1.,0.,0.25,-0.5,3.,true,0.,0.), o("sine","1/1",-1.,0.,0.5,0.,0.,true,0.,0.), o("triangle","3/2",1.,1.,0.2,0.5,3.,true,0.,0.)],
                "filter": {"type": "lowpass", "cutoff": 900, "q": 3},
                "lfos": [{"target":"filter","shape":"sine","rate":0.02,"depth":0.5},{"target":"volume","shape":"sine","rate":0.15,"depth":0.2}],
                "env": {"attack": 10, "release": 12}, "delay": {"time": 1.2, "feedback": 0.3, "tone": 1200, "mix": 0.12}, "reverb": {"decay": 11, "mix": 0.6}
            }),
        ),
        preset(
            "Beating Sines",
            json!({
                "root": {"note": 4, "octave": 2, "a4": 440, "glide": 0.3},
                "oscs": [o("sine","1/1",0.,0.,0.5,-0.6,0.,true,0.,0.), o("sine","1/1",0.,2.,0.5,0.6,0.,true,0.,0.), o("sine","1/1",0.,-3.,0.4,0.,0.,true,0.,0.),
                         o("sine","1/1",1.,1.,0.35,-0.3,1.,true,0.,0.), o("sine","3/2",0.,-1.,0.3,0.3,1.,true,0.,0.), o("sine","1/1",1.,-4.,0.3,0.8,1.,true,0.,0.)],
                "filter": {"type": "lowpass", "cutoff": 12000, "q": 0.7},
                "lfos": [{"target":"pitch","shape":"sine","rate":0.04,"depth":0.15},{"target":"pan","shape":"sine","rate":0.06,"depth":0.3}],
                "env": {"attack": 3, "release": 5}, "delay": {"time": 0.8, "feedback": 0.2, "tone": 4000, "mix": 0.08}, "reverb": {"decay": 4, "mix": 0.3}
            }),
        ),
        preset(
            "Harmonic Seventh",
            json!({
                "root": {"note": 2, "octave": 2, "a4": 440, "glide": 0.5},
                "oscs": [o("sawtooth","1/1",0.,0.,0.5,0.,2.,true,0.,0.), o("sawtooth","5/4",0.,1.,0.35,-0.4,3.,true,0.,0.), o("sawtooth","3/2",0.,-1.,0.35,0.4,3.,true,0.,0.),
                         o("sawtooth","7/4",0.,0.,0.3,0.,3.,true,0.,0.), o("sine","1/1",-1.,0.,0.5,0.,0.,true,0.,0.), o("warm","1/1",1.,2.,0.25,0.7,4.,true,0.,0.)],
                "filter": {"type": "lowpass", "cutoff": 1100, "q": 7},
                "lfos": [{"target":"filter","shape":"triangle","rate":0.05,"depth":0.6},{"target":"pan","shape":"sine","rate":0.09,"depth":0.5}],
                "env": {"attack": 5, "release": 7}, "delay": {"time": 0.375, "feedback": 0.55, "tone": 1800, "mix": 0.22}, "reverb": {"decay": 7, "mix": 0.45}
            }),
        ),
        preset(
            "Folded Fifths",
            json!({
                "root": {"note": 7, "octave": 1, "a4": 440, "glide": 0.5},
                "oscs": [o("triangle","1/1",0.,0.,0.55,-0.2,2.,true,0.35,0.), o("triangle","3/2",0.,2.,0.4,0.3,3.,true,0.3,0.),
                         o("sine","1/1",1.,-1.,0.3,-0.5,3.,true,0.5,0.), o("warm","1/1",-1.,0.,0.45,0.,1.,true,0.,0.),
                         o("sine","3/2",1.,1.,0.15,0.6,4.,true,0.6,0.), o("sine","1/1",0.,0.,0.5,0.,2.,false,0.,0.)],
                "filter": {"type": "ladder", "cutoff": 2200, "q": 2, "drive": 0.2},
                "lfos": [{"target":"filter","shape":"sine","rate":0.04,"depth":0.35},{"target":"pan","shape":"sine","rate":0.05,"depth":0.5}],
                "env": {"attack": 5, "release": 7}, "delay": {"time": 0.6, "feedback": 0.35, "tone": 2200, "mix": 0.15}, "reverb": {"decay": 7, "mix": 0.45}
            }),
        ),
        preset(
            "Metallic FM",
            json!({
                "root": {"note": 2, "octave": 2, "a4": 440, "glide": 0.5},
                "oscs": [o("sine","1/1",0.,0.,0.5,0.,1.,true,0.,0.), o("sine","7/4",0.,0.,0.35,-0.4,1.,true,0.,0.45),
                         o("sine","1/1",1.,1.,0.25,0.4,2.,true,0.,0.3), o("sine","3/2",-1.,0.,0.4,0.,1.,true,0.,0.),
                         o("sine","5/4",1.,-1.,0.15,-0.6,2.,true,0.,0.5), o("sine","1/1",2.,0.,0.3,0.6,2.,false,0.,0.)],
                "filter": {"type": "lowpass", "cutoff": 6000, "q": 0.7},
                "lfos": [{"target":"pitch","shape":"sine","rate":0.03,"depth":0.1},{"target":"pan","shape":"sine","rate":0.04,"depth":0.5}],
                "env": {"attack": 6, "release": 9}, "delay": {"time": 0.75, "feedback": 0.45, "tone": 3500, "mix": 0.18}, "reverb": {"decay": 9, "mix": 0.55}
            }),
        ),
        preset(
            "Ladder Wind",
            json!({
                "root": {"note": 9, "octave": 1, "a4": 440, "glide": 1},
                "oscs": [o("warm","1/1",0.,0.,0.35,-0.2,2.,true,0.,0.), o("sine","1/1",-1.,0.,0.45,0.,1.,true,0.,0.), o("warm","3/2",0.,1.5,0.2,0.3,3.,true,0.,0.),
                         o("sine","1/1",0.,0.,0.5,0.,2.,false,0.,0.), o("sine","1/1",0.,0.,0.5,0.,2.,false,0.,0.), o("sine","1/1",0.,0.,0.5,0.,2.,false,0.,0.)],
                "noise": {"color": "pink", "level": 0.55, "pan": 0},
                "filter": {"type": "ladder", "cutoff": 500, "q": 9, "drive": 0.35},
                "lfos": [{"target":"filter","shape":"sine","rate":0.03,"depth":0.55},{"target":"pan","shape":"triangle","rate":0.07,"depth":0.6}],
                "env": {"attack": 8, "release": 10}, "delay": {"time": 0.9, "feedback": 0.35, "tone": 1500, "mix": 0.12}, "reverb": {"decay": 8, "mix": 0.5}
            }),
        ),
        preset("Init", json!({})),
    ]
}

/// The browser's Random button: a new, usually consonant patch. `current` supplies what Random keeps
/// (A4, glide, swell and volume); `rnd` returns numbers in 0..1.
pub fn random(current: &Patch, mut rnd: impl FnMut() -> f64) -> Patch {
    let round = |x: f64, d: i32| {
        let m = 10f64.powi(d);
        (x * m).round() / m
    };
    let r = |a: f64, b: f64, rnd: &mut dyn FnMut() -> f64| a + rnd() * (b - a);
    fn pick<T: Copy>(a: &[T], rnd: &mut dyn FnMut() -> f64) -> T {
        a[((rnd() * a.len() as f64) as usize).min(a.len() - 1)]
    }
    let rnd: &mut dyn FnMut() -> f64 = &mut rnd;
    let consonant = ["1/1", "3/2", "4/3", "5/4", "6/5", "5/3", "7/4", "9/8"];
    let mut p = default_value();
    p["name"] = json!("Random");
    let note = (rnd() * 12.0).floor();
    p["root"] =
        json!({"note": note, "octave": pick(&[1, 2, 2, 3], rnd), "a4": current.root.a4, "glide": current.root.glide});
    let waves: Vec<&str> = WAVES.iter().map(|w| w.0).collect();
    let mut oscs = Vec::new();
    for i in 0..NUM_OSC {
        let wave = pick(&waves, rnd);
        let ratio = if i == 0 {
            "1/1"
        } else if i == 1 {
            pick(&["3/2", "4/3", "1/1"], rnd)
        } else {
            pick(&consonant, rnd)
        };
        let oct = if i == 0 {
            0.0
        } else {
            pick(&[-1.0, 0.0, 0.0, 1.0, 1.0, 2.0], rnd)
        };
        let detune = if i == 0 { 0.0 } else { round(r(-6.0, 6.0, rnd), 1) };
        let level = round(r(0.15, if i < 2 { 0.7 } else { 0.45 }, rnd), 2);
        let pan = round(r(-0.7, 0.7, rnd), 2);
        let drift = round(r(0.0, 6.0, rnd), 1);
        let on = i < 3 || rnd() < 0.6;
        oscs.push(osc(wave, ratio, oct, detune, level, pan, drift, on, 0.0, 0.0));
    }
    p["oscs"] = json!(oscs);
    p["filter"] = json!({"type": pick(&["lowpass", "lowpass", "lowpass", "bandpass"], rnd),
                         "cutoff": r(500.0, 5000.0, rnd).round(), "q": round(r(0.5, 8.0, rnd), 1)});
    let lfo0 = json!({"target": "filter", "shape": pick(&["sine", "triangle"], rnd), "rate": round(r(0.01, 0.2, rnd), 3), "depth": round(r(0.1, 0.6, rnd), 2)});
    let lfo1 = json!({"target": pick(&["pan", "volume", "pitch"], rnd), "shape": "sine", "rate": round(r(0.02, 0.3, rnd), 3), "depth": round(r(0.1, 0.5, rnd), 2)});
    p["lfos"] = json!([lfo0, lfo1]);
    p["env"] = json!(current.env);
    p["delay"] = json!({"time": round(r(0.15, 1.5, rnd), 2), "feedback": round(r(0.1, 0.6, rnd), 2),
                        "tone": r(800.0, 5000.0, rnd).round(), "mix": round(r(0.0, 0.3, rnd), 2)});
    p["reverb"] = json!({"decay": round(r(2.0, 12.0, rnd), 1), "mix": round(r(0.2, 0.6, rnd), 2)});
    p["master"] = json!(current.master);
    Patch::from_value(&p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matches_the_browser() {
        let p = Patch::default();
        assert_eq!(p.name, "Init");
        assert_eq!(p.oscs[0].level, 0.7);
        assert!(!p.oscs[1].on);
        assert_eq!(p.lfos[1].target, "pan");
        assert_eq!(p.keys["tune"].as_array().unwrap().len(), NUM_KEYS);
        assert_eq!(p.expr["plates"].as_array().unwrap().len(), 9);
        assert_eq!(p.seq["patterns"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn partial_and_wrong_types_fall_back_to_defaults() {
        let p = Patch::from_json(
            r#"{"name": "Old", "root": {"note": 4, "octave": "two"},
            "oscs": [{"wave": "warm"}, null, 7], "filter": {"cutoff": 900}, "bogus": 1}"#,
        )
        .unwrap();
        assert_eq!(p.name, "Old");
        assert_eq!(p.root.note, 4.0);
        assert_eq!(p.root.octave, 2.0);
        assert_eq!(p.oscs[0].wave, "warm");
        assert_eq!(p.oscs[0].level, 0.7);
        assert_eq!(p.filter.cutoff, 900.0);
        assert_eq!(p.filter.kind, "lowpass");
        assert!(Patch::from_json("not json").is_err());
        assert!(Patch::from_json("[1,2]").is_err());
    }

    #[test]
    fn lfo_sync_defaults_off_and_round_trips() {
        let old = Patch::from_json(r#"{"lfos": [{"target": "volume", "rate": 2}]}"#).unwrap();
        assert!(!old.lfos[0].sync && !old.lfos[1].sync);
        assert_eq!(old.lfos[0].div, LFO_DIV_DEFAULT);
        assert_eq!(LFO_DIVS[LFO_DIV_DEFAULT_INDEX].0, LFO_DIV_DEFAULT);
        assert_eq!(LFO_DIV_BEATS[LFO_DIV_DEFAULT_INDEX], 1.0);
        let p = Patch::from_json(r#"{"lfos": [{"sync": true, "div": "1/16t"}]}"#).unwrap();
        let back = Patch::from_json(&p.to_json()).unwrap();
        assert!(back.lfos[0].sync);
        assert_eq!(back.lfos[0].div, "1/16t");
    }

    #[test]
    fn sequences_and_extras_survive_a_round_trip() {
        let src = json!({"seq": {"bpm": 100, "patterns": [
            {"len": 8, "notes": [{"t": 1, "d": 0.5, "idx": 3, "p": 0.5}, {"t": "x"}], "lanes": {"Filter cutoff": [[2, 900], [1, 600]]}},
            {"len": -3}]},
            "keys": {"tune": [10, 99, "x"], "wave": "sine"}, "expr": {"plates": [{"y": "fm"}]}});
        let p = Patch::from_value(&src);
        let back = Patch::from_json(&p.to_json()).unwrap();
        assert_eq!(p, back);
        assert_eq!(p.seq["bpm"], json!(100));
        let pat = &p.seq["patterns"][0];
        assert_eq!(pat["notes"].as_array().unwrap().len(), 1);
        assert_eq!(pat["notes"][0]["oct"], json!(0));
        assert_eq!(pat["lanes"]["Filter cutoff"][0][0], json!(1));
        assert_eq!(p.seq["patterns"][1]["len"], json!(16));
        assert_eq!(p.keys["tune"][1], json!(50));
        assert_eq!(p.keys["tune"][2], json!(0));
        assert_eq!(p.keys["wave"], json!("sine"));
        assert_eq!(p.expr["plates"][0]["y"], json!("fm"));
        assert_eq!(p.expr["plates"][0]["x"], json!("bend"));
    }

    #[test]
    fn factory_patches() {
        let f = factory();
        assert_eq!(f.len(), 8);
        assert_eq!(f[4].filter.kind, "ladder");
        assert_eq!(f[4].filter.drive, 0.2);
        assert_eq!(f[0].filter.drive, 0.0);
        assert_eq!(f[6].noise.level, 0.55);
        assert!((f[0].root_hz() - 65.406).abs() < 0.01);
        assert!((f[0].osc_hz(1) - 98.11).abs() < 0.01);
    }

    #[test]
    fn random_patches_are_valid() {
        let mut s = 7u64;
        let mut rnd = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64
        };
        let cur = Patch::default();
        for _ in 0..50 {
            let p = random(&cur, &mut rnd);
            assert_eq!(p.name, "Random");
            assert!(p.oscs[0].on && p.oscs[2].on);
            assert!((500.0..=5000.0).contains(&p.filter.cutoff));
            assert!(index_of(&WAVES, &p.oscs[3].wave).is_some());
        }
    }

    #[test]
    fn ratios() {
        assert_eq!(parse_ratio("3/2"), 1.5);
        assert_eq!(parse_ratio("junk"), 1.0);
        assert_eq!(parse_ratio("1/0"), 1.0);
    }
}
