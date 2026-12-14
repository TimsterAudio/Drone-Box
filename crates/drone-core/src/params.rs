//! The parameter registry: every control that can move by itself, with a stable id, the name the panel
//! shows, its range, and how it reads and writes both the patch (`Patch`) and the engine's settings
//! (`Params`).
//!
//! The sequencer's lanes are keyed by these ids, and the engine moves them through `ParamDef::apply`.
//! The same list is meant for anything else that moves controls from outside: a plug-in host's
//! automation, MIDI learn. Ids are saved in patches: add new ones, never rename one.

use crate::engine::Params;
use crate::fx::FX_KINDS;
use crate::keys::{KEYS_FILTERS, PRESSURE};
use crate::patch::{
    index_of, Patch, FILTER_TYPES, LFO_DIVS, LFO_DIV_DEFAULT_INDEX, LFO_SHAPES, LFO_TARGETS, NOISE_COLOURS, NUM_OSC,
    RATIOS, WAVES,
};
use serde_json::{json, Value};
use std::sync::OnceLock;

/// What a parameter moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    OscOn(usize),
    OscWave(usize),
    OscOctave(usize),
    OscInterval(usize),
    OscDetune(usize),
    OscPan(usize),
    OscDrift(usize),
    OscFold(usize),
    OscFm(usize),
    OscLevel(usize),
    RootNote,
    RootOctave,
    A4,
    Glide,
    NoiseColour,
    NoiseLevel,
    NoisePan,
    LfoTarget(usize),
    LfoShape(usize),
    LfoRate(usize),
    LfoDepth(usize),
    /// Tempo sync on or off, and the division it keeps time in (an index into `LFO_DIVS`).
    LfoSync(usize),
    LfoDiv(usize),
    FilterType,
    Cutoff,
    Resonance,
    FilterDrive,
    FadeIn,
    FadeOut,
    DelayTime,
    DelayFeedback,
    DelayTone,
    DelayMix,
    ReverbMix,
    Volume,
    KeysWave,
    KeysFilter,
    /// A number in the patch's `keys`, by its key there.
    Keys(&'static str),
    FxOn(usize),
    /// Slot, effect, and the setting's index in that effect's `params`.
    Fx(usize, usize, usize),
    /// An expression plate pressed, its height and its sideways (`crate::expr`). They aren't in the
    /// patch: only the sequencer moves them, and the engine works out what they play.
    PlateOn(usize),
    PlateY(usize),
    PlateX(usize),
    KeysPressure,
    KeysLfoShape,
    /// The reverb's decay: the panel builds a new reverb once it settles (the engine can't).
    ReverbDecay,
    /// The drone's Play / Stop. Not in the patch; the engine starts and stops when its lane moves.
    DronePlay,
}

/// One parameter.
#[derive(Clone, Debug)]
pub struct ParamDef {
    /// Stable, saved in patches (sequencer lanes): `filter.cutoff`, `osc3.level`, `fx2.tape.time`.
    pub id: String,
    /// The name the panel reports when it's touched (and shows on the display).
    pub name: String,
    pub min: f64,
    pub max: f64,
    /// Glides in proportion (frequencies, times) rather than in steps of the same size.
    pub log: bool,
    /// Takes whole values only (a wave, a type, on and off): lanes hold, they don't glide.
    pub discrete: bool,
    pub target: Target,
}

impl ParamDef {
    fn new(id: impl Into<String>, name: impl Into<String>, min: f64, max: f64, target: Target) -> ParamDef {
        ParamDef {
            id: id.into(),
            name: name.into(),
            min,
            max,
            log: false,
            discrete: false,
            target,
        }
    }

    fn log(mut self) -> ParamDef {
        self.log = true;
        self
    }

    fn steps(mut self) -> ParamDef {
        self.discrete = true;
        self
    }

    /// An expression plate's (pressed, height, sideways): only the sequencer moves these.
    pub fn is_plate(&self) -> bool {
        matches!(self.target, Target::PlateOn(_) | Target::PlateY(_) | Target::PlateX(_))
    }

    pub fn clamp(&self, v: f64) -> f64 {
        let v = if v.is_finite() {
            v.clamp(self.min, self.max)
        } else {
            self.min
        };
        if self.discrete {
            v.round()
        } else {
            v
        }
    }

    /// 0..1 along the control's travel (log parameters in proportion), for gliding between points.
    pub fn to_pos(&self, v: f64) -> f64 {
        let v = self.clamp(v);
        if self.log && self.min > 0.0 {
            (v / self.min).ln() / (self.max / self.min).ln()
        } else {
            (v - self.min) / (self.max - self.min)
        }
    }

    pub fn from_pos(&self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        let v = if self.log && self.min > 0.0 {
            self.min * (self.max / self.min).powf(t)
        } else {
            self.min + (self.max - self.min) * t
        };
        self.clamp(v)
    }

    /// The value in a patch.
    pub fn get(&self, p: &Patch) -> f64 {
        use Target::*;
        let idx = |list: &[(&str, &str)], s: &str| index_of(list, s).unwrap_or(0) as f64;
        match self.target {
            OscOn(i) => p.oscs[i].on as u8 as f64,
            OscWave(i) => idx(&WAVES, &p.oscs[i].wave),
            OscOctave(i) => p.oscs[i].oct,
            OscInterval(i) => idx(&RATIOS, &p.oscs[i].ratio),
            OscDetune(i) => p.oscs[i].detune,
            OscPan(i) => p.oscs[i].pan,
            OscDrift(i) => p.oscs[i].drift,
            OscFold(i) => p.oscs[i].fold,
            OscFm(i) => p.oscs[i].fm,
            OscLevel(i) => p.oscs[i].level,
            RootNote => p.root.note,
            RootOctave => p.root.octave,
            A4 => p.root.a4,
            Glide => p.root.glide,
            NoiseColour => idx(&NOISE_COLOURS, &p.noise.color),
            NoiseLevel => p.noise.level,
            NoisePan => p.noise.pan,
            LfoTarget(i) => idx(&LFO_TARGETS, &p.lfos[i].target),
            LfoShape(i) => idx(&LFO_SHAPES, &p.lfos[i].shape),
            LfoRate(i) => p.lfos[i].rate,
            LfoDepth(i) => p.lfos[i].depth,
            LfoSync(i) => p.lfos[i].sync as u8 as f64,
            LfoDiv(i) => index_of(&LFO_DIVS, &p.lfos[i].div).unwrap_or(LFO_DIV_DEFAULT_INDEX) as f64,
            FilterType => idx(&FILTER_TYPES, &p.filter.kind),
            Cutoff => p.filter.cutoff,
            Resonance => p.filter.q,
            FilterDrive => p.filter.drive,
            FadeIn => p.env.attack,
            FadeOut => p.env.release,
            DelayTime => p.delay.time,
            DelayFeedback => p.delay.feedback,
            DelayTone => p.delay.tone,
            DelayMix => p.delay.mix,
            ReverbMix => p.reverb.mix,
            Volume => p.master.volume,
            KeysWave => idx(&WAVES, p.keys["wave"].as_str().unwrap_or("")),
            KeysFilter => idx(&KEYS_FILTERS, p.keys["filter"].as_str().unwrap_or("")),
            Keys(k) => p.keys[k].as_f64().unwrap_or(self.min),
            FxOn(s) => p.fx["slots"][s]["on"].as_bool().unwrap_or(true) as u8 as f64,
            Fx(s, kind, j) => {
                let k = &FX_KINDS[kind];
                let slot = &p.fx["slots"][s];
                if slot["type"].as_str() == Some(k.id) {
                    slot[k.params[j].key].as_f64().unwrap_or(k.params[j].default)
                } else {
                    k.params[j].default
                }
            }
            PlateOn(_) | PlateY(_) | PlateX(_) | DronePlay => 0.0,
            KeysPressure => idx(&PRESSURE, p.keys["pressure"].as_str().unwrap_or("both")),
            KeysLfoShape => idx(&LFO_SHAPES, p.keys["lfoShape"].as_str().unwrap_or("")),
            ReverbDecay => p.reverb.decay,
        }
    }

    /// Set the value in a patch (clamped). An effect setting only lands if that slot holds the effect.
    pub fn set(&self, p: &mut Patch, v: f64) {
        use Target::*;
        let v = self.clamp(v);
        let pick = |list: &[(&str, &str)]| list[(v as usize).min(list.len() - 1)].0.to_string();
        match self.target {
            OscOn(i) => p.oscs[i].on = v >= 0.5,
            OscWave(i) => p.oscs[i].wave = pick(&WAVES),
            OscOctave(i) => p.oscs[i].oct = v,
            OscInterval(i) => p.oscs[i].ratio = pick(&RATIOS),
            OscDetune(i) => p.oscs[i].detune = v,
            OscPan(i) => p.oscs[i].pan = v,
            OscDrift(i) => p.oscs[i].drift = v,
            OscFold(i) => p.oscs[i].fold = v,
            OscFm(i) => p.oscs[i].fm = v,
            OscLevel(i) => p.oscs[i].level = v,
            RootNote => p.root.note = v,
            RootOctave => p.root.octave = v,
            A4 => p.root.a4 = v,
            Glide => p.root.glide = v,
            NoiseColour => p.noise.color = pick(&NOISE_COLOURS),
            NoiseLevel => p.noise.level = v,
            NoisePan => p.noise.pan = v,
            LfoTarget(i) => p.lfos[i].target = pick(&LFO_TARGETS),
            LfoShape(i) => p.lfos[i].shape = pick(&LFO_SHAPES),
            LfoRate(i) => p.lfos[i].rate = v,
            LfoDepth(i) => p.lfos[i].depth = v,
            LfoSync(i) => p.lfos[i].sync = v >= 0.5,
            LfoDiv(i) => p.lfos[i].div = pick(&LFO_DIVS),
            FilterType => p.filter.kind = pick(&FILTER_TYPES),
            Cutoff => p.filter.cutoff = v,
            Resonance => p.filter.q = v,
            FilterDrive => p.filter.drive = v,
            FadeIn => p.env.attack = v,
            FadeOut => p.env.release = v,
            DelayTime => p.delay.time = v,
            DelayFeedback => p.delay.feedback = v,
            DelayTone => p.delay.tone = v,
            DelayMix => p.delay.mix = v,
            ReverbMix => p.reverb.mix = v,
            Volume => p.master.volume = v,
            KeysWave => p.keys["wave"] = json!(pick(&WAVES)),
            KeysFilter => p.keys["filter"] = json!(pick(&KEYS_FILTERS)),
            Keys(k) => p.keys[k] = json!(v),
            FxOn(s) => p.fx["slots"][s]["on"] = json!(v >= 0.5),
            Fx(s, kind, j) => {
                let k = &FX_KINDS[kind];
                if p.fx["slots"][s]["type"].as_str() == Some(k.id) {
                    p.fx["slots"][s][k.params[j].key] = json!(v);
                }
            }
            PlateOn(_) | PlateY(_) | PlateX(_) | DronePlay => {}
            KeysPressure => p.keys["pressure"] = json!(pick(&PRESSURE)),
            KeysLfoShape => p.keys["lfoShape"] = json!(pick(&LFO_SHAPES)),
            ReverbDecay => p.reverb.decay = v,
        }
    }

    /// Set the value in the engine's settings, as `Params::from_patch` would have from a patch holding
    /// it. Never allocates: it's called on the audio thread.
    pub fn apply(&self, q: &mut Params, v: f64) {
        use Target::*;
        let v = self.clamp(v);
        let u = v as u8;
        let mut pitch = false;
        match self.target {
            OscOn(i) => q.oscs[i].on = v >= 0.5,
            OscWave(i) => q.oscs[i].wave = u,
            OscOctave(i) => {
                q.oscs[i].oct = v;
                pitch = true;
            }
            OscInterval(i) => {
                q.oscs[i].ratio = interval_ratio(v as usize);
                pitch = true;
            }
            OscDetune(i) => q.oscs[i].detune = v,
            OscPan(i) => q.oscs[i].pan = v,
            OscDrift(i) => q.oscs[i].drift = v,
            OscFold(i) => q.oscs[i].fold = v,
            OscFm(i) => q.oscs[i].fm = v,
            OscLevel(i) => q.oscs[i].level = v,
            RootNote => {
                q.root_note = v;
                pitch = true;
            }
            RootOctave => {
                q.root_octave = v;
                pitch = true;
            }
            A4 => {
                q.a4 = v;
                pitch = true;
            }
            Glide => q.glide = v,
            NoiseColour => q.noise_color = u,
            NoiseLevel => q.noise_level = v,
            NoisePan => q.noise_pan = v,
            LfoTarget(i) => q.lfos[i].target = u,
            LfoShape(i) => q.lfos[i].shape = u,
            LfoRate(i) => q.lfos[i].rate = v,
            LfoDepth(i) => q.lfos[i].depth = v,
            LfoSync(i) => q.lfos[i].sync = v >= 0.5,
            LfoDiv(i) => q.lfos[i].div = u,
            FilterType => q.filter = u,
            Cutoff => q.cutoff = v,
            Resonance => q.q = v,
            FilterDrive => q.drive = v,
            FadeIn => q.attack = v,
            FadeOut => q.release = v,
            DelayTime => q.delay_time = v,
            DelayFeedback => q.feedback = v,
            DelayTone => q.tone = v,
            DelayMix => q.delay_mix = v,
            ReverbMix => q.reverb_mix = v,
            Volume => q.volume = v,
            KeysWave => q.keys.wave = u,
            KeysFilter => q.keys.filter = u,
            Keys(k) => {
                let kp = &mut q.keys;
                match k {
                    "glide" => kp.glide = v,
                    "attack" => kp.attack = v,
                    "release" => kp.release = v,
                    "level" => kp.level = v,
                    "pan" => kp.pan = v,
                    "tone" => kp.tone = v,
                    "reso" => kp.reso = v,
                    "drive" => kp.drive = v,
                    "lfoRate" => kp.lfo_rate = v,
                    "vibrato" => kp.vibrato = v,
                    "lfoFilter" => kp.lfo_filter = v,
                    "lfoLevel" => kp.lfo_level = v,
                    "voices" => kp.voices = u,
                    "octave" => q.keys_octave = v,
                    _ => {}
                }
            }
            FxOn(s) => q.fx.slots[s].on = v >= 0.5,
            Fx(s, kind, j) => {
                if q.fx.slots[s].kind as usize == kind {
                    q.fx.slots[s].v[j] = v;
                }
            }
            PlateOn(i) => q.plates[i].on = v >= 0.5,
            PlateY(i) => q.plates[i].y = v,
            PlateX(i) => q.plates[i].x = v,
            KeysPressure => q.keys.pressure = u,
            KeysLfoShape => q.keys.lfo_shape = u,
            ReverbDecay | DronePlay => {}
        }
        if pitch {
            q.refresh_pitch();
        }
    }
}

/// The ratio of interval `i` (in `RATIOS`, the same twelve as the Keys'), without allocating.
fn interval_ratio(i: usize) -> f64 {
    crate::engine::KEY_RATIOS[i.min(11)]
}

/// Every parameter, in a fixed order (an index into this list is how the engine refers to one).
pub fn all() -> &'static [ParamDef] {
    static ALL: OnceLock<Vec<ParamDef>> = OnceLock::new();
    ALL.get_or_init(build)
}

pub fn by_id(id: &str) -> Option<usize> {
    all().iter().position(|d| d.id == id)
}

/// The parameter the panel reports under `name` (see `ParamDef::name`).
pub fn by_name(name: &str) -> Option<usize> {
    all().iter().position(|d| d.name == name)
}

/// How many parameters there are.
pub fn count() -> usize {
    all().len()
}

fn build() -> Vec<ParamDef> {
    use Target::*;
    let n = |k: usize| (k - 1) as f64;
    let mut v = Vec::new();
    for i in 0..NUM_OSC {
        let (o, name) = (format!("osc{}", i + 1), format!("Osc {}", i + 1));
        let prev = (i + NUM_OSC - 1) % NUM_OSC + 1;
        v.push(ParamDef::new(format!("{o}.on"), format!("{name} mute"), 0.0, 1.0, OscOn(i)).steps());
        v.push(
            ParamDef::new(
                format!("{o}.wave"),
                format!("{name} wave"),
                0.0,
                n(WAVES.len()),
                OscWave(i),
            )
            .steps(),
        );
        v.push(ParamDef::new(format!("{o}.octave"), format!("{name} octave"), -2.0, 3.0, OscOctave(i)).steps());
        v.push(
            ParamDef::new(
                format!("{o}.interval"),
                format!("{name} interval"),
                0.0,
                n(RATIOS.len()),
                OscInterval(i),
            )
            .steps(),
        );
        v.push(ParamDef::new(
            format!("{o}.detune"),
            format!("{name} detune"),
            -25.0,
            25.0,
            OscDetune(i),
        ));
        v.push(ParamDef::new(
            format!("{o}.pan"),
            format!("{name} pan"),
            -1.0,
            1.0,
            OscPan(i),
        ));
        v.push(ParamDef::new(
            format!("{o}.drift"),
            format!("{name} drift"),
            0.0,
            20.0,
            OscDrift(i),
        ));
        v.push(ParamDef::new(
            format!("{o}.fold"),
            format!("{name} fold"),
            0.0,
            1.0,
            OscFold(i),
        ));
        v.push(ParamDef::new(
            format!("{o}.fm"),
            format!("{name} FM from {prev}"),
            0.0,
            1.0,
            OscFm(i),
        ));
        v.push(ParamDef::new(
            format!("{o}.level"),
            format!("{name} level"),
            0.0,
            1.0,
            OscLevel(i),
        ));
    }
    v.push(ParamDef::new("root.note", "Root note", 0.0, 11.0, RootNote).steps());
    v.push(ParamDef::new("root.octave", "Root octave", 0.0, 4.0, RootOctave).steps());
    v.push(ParamDef::new("root.a4", "A4 reference", 400.0, 480.0, A4));
    v.push(ParamDef::new("root.glide", "Glide", 0.01, 10.0, Glide).log());
    v.push(ParamDef::new("noise.colour", "Noise colour", 0.0, n(NOISE_COLOURS.len()), NoiseColour).steps());
    v.push(ParamDef::new("noise.level", "Noise level", 0.0, 1.0, NoiseLevel));
    v.push(ParamDef::new("noise.pan", "Noise pan", -1.0, 1.0, NoisePan));
    for i in 0..2 {
        let (l, name) = (format!("lfo{}", i + 1), format!("LFO {}", i + 1));
        v.push(
            ParamDef::new(
                format!("{l}.dest"),
                format!("{name} dest"),
                0.0,
                n(LFO_TARGETS.len()),
                LfoTarget(i),
            )
            .steps(),
        );
        v.push(
            ParamDef::new(
                format!("{l}.wave"),
                format!("{name} wave"),
                0.0,
                n(LFO_SHAPES.len()),
                LfoShape(i),
            )
            .steps(),
        );
        v.push(ParamDef::new(format!("{l}.rate"), format!("{name} rate"), 0.005, 12.0, LfoRate(i)).log());
        v.push(ParamDef::new(
            format!("{l}.depth"),
            format!("{name} depth"),
            0.0,
            1.0,
            LfoDepth(i),
        ));
    }
    v.push(ParamDef::new("filter.type", "Filter type", 0.0, n(FILTER_TYPES.len()), FilterType).steps());
    v.push(ParamDef::new("filter.cutoff", "Filter cutoff", 40.0, 18000.0, Cutoff).log());
    v.push(ParamDef::new("filter.reso", "Filter resonance", 0.1, 20.0, Resonance).log());
    v.push(ParamDef::new(
        "filter.drive",
        "Filter drive (ladder)",
        0.0,
        1.0,
        FilterDrive,
    ));
    v.push(ParamDef::new("swell.in", "Swell fade in", 0.05, 60.0, FadeIn).log());
    v.push(ParamDef::new("swell.out", "Swell fade out", 0.05, 60.0, FadeOut).log());
    v.push(ParamDef::new("delay.time", "Delay time", 0.02, 4.0, DelayTime).log());
    v.push(ParamDef::new(
        "delay.feedback",
        "Delay feedback",
        0.0,
        0.92,
        DelayFeedback,
    ));
    v.push(ParamDef::new("delay.tone", "Delay tone", 200.0, 12000.0, DelayTone).log());
    v.push(ParamDef::new("delay.amount", "Delay amount", 0.0, 1.0, DelayMix));
    v.push(ParamDef::new("reverb.amount", "Reverb amount", 0.0, 1.0, ReverbMix));
    v.push(ParamDef::new("master.volume", "Volume", 0.0, 1.0, Volume));
    v.push(ParamDef::new("keys.wave", "Keys wave", 0.0, n(WAVES.len()), KeysWave).steps());
    v.push(
        ParamDef::new(
            "keys.filter",
            "Keys filter type",
            0.0,
            n(KEYS_FILTERS.len()),
            KeysFilter,
        )
        .steps(),
    );
    for (key, name, min, max, log) in [
        ("glide", "Keys glide", 0.005, 5.0, true),
        ("attack", "Keys attack", 0.005, 10.0, true),
        ("release", "Keys release", 0.01, 20.0, true),
        ("level", "Keys level", 0.0, 1.0, false),
        ("pan", "Keys pan", -1.0, 1.0, false),
        ("tone", "Keys cutoff", 0.0, 1.0, false),
        ("reso", "Keys resonance", 0.1, 20.0, true),
        ("drive", "Keys drive", 0.0, 1.0, false),
        ("lfoRate", "Keys LFO rate", 0.05, 12.0, true),
        ("vibrato", "Keys LFO to pitch (vibrato)", 0.0, 1.0, false),
        ("lfoFilter", "Keys LFO to filter", 0.0, 1.0, false),
        ("lfoLevel", "Keys LFO to level (tremolo)", 0.0, 1.0, false),
    ] {
        let d = ParamDef::new(format!("keys.{key}"), name, min, max, Keys(key));
        v.push(if log { d.log() } else { d });
    }
    for s in 0..crate::fx::FX_SLOTS {
        for (kind, k) in FX_KINDS.iter().enumerate().skip(1) {
            v.push(
                ParamDef::new(
                    format!("fx{}.{}.on", s + 1, k.id),
                    format!("FX {} {}", s + 1, k.name),
                    0.0,
                    1.0,
                    FxOn(s),
                )
                .steps(),
            );
            for (j, q) in k.params.iter().enumerate() {
                let d = ParamDef::new(
                    format!("fx{}.{}.{}", s + 1, k.id, q.key),
                    format!("FX {} {} {}", s + 1, k.name, q.label.to_lowercase()),
                    q.min,
                    q.max,
                    Fx(s, kind, j),
                );
                v.push(if q.log { d.log() } else { d });
            }
        }
    }
    // Added in 0.8.1.
    v.push(ParamDef::new("keys.octave", "Keys octave", 0.0, 4.0, Keys("octave")).steps());
    v.push(ParamDef::new("keys.voices", "Keys voices", 1.0, 4.0, Keys("voices")).steps());
    v.push(ParamDef::new("keys.pressure", "Keys pressure", 0.0, n(PRESSURE.len()), KeysPressure).steps());
    v.push(ParamDef::new("keys.lfoShape", "Keys LFO wave", 0.0, n(LFO_SHAPES.len()), KeysLfoShape).steps());
    v.push(ParamDef::new("reverb.decay", "Reverb decay", 0.5, 15.0, ReverbDecay).log());
    v.push(ParamDef::new("drone.play", "Play / Stop", 0.0, 1.0, DronePlay).steps());
    for i in 0..crate::expr::PLATES {
        let name = crate::expr::plate_name(i);
        let key = name.to_lowercase().replace(' ', "");
        v.push(ParamDef::new(format!("plate.{key}.on"), format!("{name} plate"), 0.0, 1.0, PlateOn(i)).steps());
        v.push(ParamDef::new(
            format!("plate.{key}.y"),
            format!("{name} plate height"),
            0.0,
            1.0,
            PlateY(i),
        ));
        v.push(ParamDef::new(
            format!("plate.{key}.x"),
            format!("{name} plate sideways"),
            -1.0,
            1.0,
            PlateX(i),
        ));
    }
    // Added in 0.8.1: tempo-synced LFOs.
    for i in 0..2 {
        let (l, name) = (format!("lfo{}", i + 1), format!("LFO {}", i + 1));
        v.push(ParamDef::new(format!("{l}.sync"), format!("{name} sync"), 0.0, 1.0, LfoSync(i)).steps());
        v.push(
            ParamDef::new(
                format!("{l}.div"),
                format!("{name} division"),
                0.0,
                n(LFO_DIVS.len()),
                LfoDiv(i),
            )
            .steps(),
        );
    }
    v
}

/// A plate's three parameters (pressed, height, sideways), by index.
pub fn plate_params(i: usize) -> [usize; 3] {
    static AT: OnceLock<usize> = OnceLock::new();
    let first = *AT.get_or_init(|| by_id("plate.osc1.on").unwrap_or(0));
    let k = first + 3 * i;
    [k, k + 1, k + 2]
}

/// A parameter's value as JSON, for a lane point.
pub fn to_json(v: f64) -> Value {
    json!((v * 1e5).round() / 1e5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::factory;

    #[test]
    fn ids_and_names_are_unique() {
        let a = all();
        for (i, d) in a.iter().enumerate() {
            assert_eq!(by_id(&d.id), Some(i), "{}", d.id);
            if !matches!(d.target, Target::FxOn(_)) {
                assert_eq!(by_name(&d.name), Some(i), "{}", d.name);
            }
            assert!(d.min < d.max, "{}", d.id);
        }
    }

    /// Setting a value in the patch and building the engine's settings gives the same as applying it
    /// to the settings directly: the two paths agree for every parameter.
    #[test]
    fn apply_matches_the_patch_path() {
        let base = factory().remove(0);
        let mut p = base.clone();
        // Give every effect slot an effect, so the effect parameters have somewhere to land.
        for s in 0..crate::fx::FX_SLOTS {
            p.fx["slots"][s] = crate::fx::default_slot(1 + s % (FX_KINDS.len() - 1));
        }
        for d in all() {
            if d.is_plate() {
                continue; // plates aren't in the patch (see `plates_are_engine_only`)
            }
            for t in [0.0, 0.37, 1.0] {
                let v = d.from_pos(t);
                let mut via_patch = p.clone();
                d.set(&mut via_patch, v);
                let want = Params::from_patch(&via_patch);
                let mut got = Params::from_patch(&p);
                d.apply(&mut got, v);
                assert_eq!(got, want, "{} at {v}", d.id);
                assert!(
                    (d.get(&via_patch) - d.clamp(v)).abs() < 1e-9 || d.get(&via_patch) == d.get(&p),
                    "{}",
                    d.id
                );
            }
        }
    }

    #[test]
    fn plates_are_engine_only() {
        let p = factory().remove(0);
        for i in 0..crate::expr::PLATES {
            let [on, y, x] = plate_params(i);
            assert!(all()[on].is_plate() && all()[on].discrete && all()[y].id.ends_with(".y"));
            let mut q = Params::from_patch(&p);
            all()[on].apply(&mut q, 1.0);
            all()[y].apply(&mut q, 0.4);
            all()[x].apply(&mut q, -0.5);
            assert_eq!(
                q.plates[i],
                crate::expr::PlatePos {
                    on: true,
                    y: 0.4,
                    x: -0.5
                }
            );
            let mut p2 = p.clone();
            all()[on].set(&mut p2, 1.0);
            assert_eq!(p2.to_json(), p.to_json(), "the patch is untouched");
        }
        assert_eq!(all()[plate_params(crate::expr::BLOOM_PLATE)[2]].id, "plate.bloom.x");
    }

    #[test]
    fn positions_round_trip() {
        for d in all() {
            for t in [0.0, 0.25, 0.5, 1.0] {
                let v = d.from_pos(t);
                if !d.discrete {
                    assert!((d.to_pos(v) - t).abs() < 1e-9, "{}", d.id);
                }
            }
        }
    }
}
