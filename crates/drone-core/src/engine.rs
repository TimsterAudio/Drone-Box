//! The drone engine: the browser version's Web Audio graph, rebuilt sample by sample.
//!
//! ```text
//! 6 × osc → level → pan ─┐
//! noise → level → pan ───┴ bus (×0.22) → filter (biquad or ladder) → amp (tremolo) → swell ─┬─ dry ────────────┐
//!                                                                                Keys ──────┼─────────────────┤
//!                                                                                           ├─ delay ⟲ tone ───┤
//!                                                                                           └─ reverb ─────────┤
//!                                                         sum → master → limiter → out  ◄──────────────────────┘
//! ```
//!
//! The Keys (see `keys`) join after the swell, so they sound whether or not the drone plays, and share the
//! delay and reverb. The expression plates add offsets (see `expr`) to the drone's own settings.
//!
//! The panel never touches the engine's insides: it sends [`Params`] (a plain copy of the patch's
//! numbers), Play / Stop and the solo mask, and a new reverb [`Convolver`] when the decay changes.
//! Every continuous change glides through a [`Smooth`], with the same time constants as the browser, so
//! nothing clicks. Processing never allocates, locks or blocks.

use crate::dsp::biquad::{Biquad, Coefs, Kind};
use crate::dsp::compressor::Compressor;
use crate::dsp::convolver::Convolver;
use crate::dsp::delay::DelayLine;
use crate::dsp::ladder::{self, Ladder};
use crate::dsp::lfo::Lfo;
use crate::dsp::noise::Noise;
use crate::dsp::osc::Osc;
use crate::dsp::rng::Rng;
use crate::dsp::smooth::Smooth;
use crate::dsp::wavetable::Wavetables;
use crate::dsp::{cents, pan_gains};
use crate::expr::{self, ExprVals};
use crate::fx::{FxBank, FxParams};
use crate::keys::{Keys, KeysParams, MAX_VOICES};
use crate::looper::{self, LoopBuf, Looper, LooperParams};
use crate::patch::{
    index_of, parse_ratio, Patch, FILTER_TYPES, LFO_DIVS, LFO_DIV_BEATS, LFO_DIV_DEFAULT_INDEX, LFO_SHAPES,
    LFO_TARGETS, NOISE_COLOURS, NUM_KEYS, NUM_OSC, WAVES,
};
use crate::seq::{self, SeqData, Sequencer};
use crate::transport::Transport;
use std::sync::Arc;

pub const LFO_OFF: u8 = 0;
pub const LFO_FILTER: u8 = 1;
pub const LFO_PITCH: u8 = 2;
pub const LFO_VOLUME: u8 = 3;
pub const LFO_PAN: u8 = 4;
pub const FILTER_LADDER: u8 = 4;

/// How often the drift random walk moves, in seconds (the browser's timer).
const DRIFT_PERIOD: f64 = 0.15;
/// Filter coefficients are recalculated every this many samples.
const COEF_EVERY: u32 = 16;
/// Web Audio (in Chromium) delays a feedback loop by one render quantum, so the browser's echoes come
/// this many samples later each time round. Kept, so the echoes fall in the same places.
const LOOP_QUANTUM: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct OscParams {
    pub on: bool,
    pub wave: u8,
    /// Root × interval × octave, in Hz (`Params::refresh_pitch` keeps it in step with the three).
    pub hz: f64,
    /// The interval as a ratio, and the octave.
    pub ratio: f64,
    pub oct: f64,
    pub detune: f64,
    pub level: f64,
    pub pan: f64,
    pub drift: f64,
    pub fold: f64,
    pub fm: f64,
}

/// How long a synced LFO takes to round off a jump (the time constant, in seconds).
pub const SYNC_DECLICK: f64 = 0.0015;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct LfoParams {
    pub target: u8,
    pub shape: u8,
    pub rate: f64,
    pub depth: f64,
    /// Tempo-synced: one cycle every `LFO_DIV_BEATS[div]` beats, locked to the Transport while it plays.
    pub sync: bool,
    pub div: u8,
}

/// Everything the engine needs from a patch, as plain numbers (no strings), so it can be copied to the
/// audio thread without allocating.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Params {
    /// The root: note (0–11 above C), octave and the A4 reference.
    pub root_note: f64,
    pub root_octave: f64,
    pub a4: f64,
    pub oscs: [OscParams; NUM_OSC],
    pub glide: f64,
    pub noise_color: u8,
    pub noise_level: f64,
    pub noise_pan: f64,
    pub filter: u8,
    pub cutoff: f64,
    pub q: f64,
    pub drive: f64,
    pub lfos: [LfoParams; 2],
    pub attack: f64,
    pub release: f64,
    pub delay_time: f64,
    pub feedback: f64,
    pub tone: f64,
    pub delay_mix: f64,
    pub reverb_mix: f64,
    pub volume: f64,
    pub keys: KeysParams,
    /// The effects bank.
    pub fx: FxParams,
    /// The Keys' octave and each interval's tuning in cents, for notes the engine plays itself (the
    /// sequencer's).
    pub keys_octave: f64,
    pub keys_tune: [f64; NUM_KEYS],
    /// The plates' settings, and where the sequencer holds them (the panel's own hands on the plates
    /// arrive as offsets instead, `Engine::set_expr`).
    pub expr: expr::ExprCfg,
    pub plates: [expr::PlatePos; expr::PLATES],
}

/// The Keys' intervals as ratios: the twelve, then the octave.
pub const KEY_RATIOS: [f64; NUM_KEYS] = [
    1.0,
    16.0 / 15.0,
    9.0 / 8.0,
    6.0 / 5.0,
    5.0 / 4.0,
    4.0 / 3.0,
    7.0 / 5.0,
    3.0 / 2.0,
    8.0 / 5.0,
    5.0 / 3.0,
    7.0 / 4.0,
    15.0 / 8.0,
    2.0,
];

impl Params {
    /// The root note's frequency (as `Patch::root_hz`).
    pub fn root_hz(&self) -> f64 {
        let midi = 12.0 * (self.root_octave + 1.0) + self.root_note;
        self.a4 * 2f64.powf((midi - 69.0) / 12.0)
    }

    /// Work out every oscillator's frequency again after the root, an interval or an octave changed.
    pub fn refresh_pitch(&mut self) {
        let root = self.root_hz();
        for o in self.oscs.iter_mut() {
            o.hz = root * o.ratio * 2f64.powf(o.oct);
        }
    }

    /// A Keys position's pitch (0–24: the 13 intervals, then the 12 above), plus `oct` octaves, as the
    /// panel works it out (`perf::pos_hz`).
    pub fn key_hz(&self, pos: usize, oct: f64) -> f64 {
        let (deg, up) = if pos <= 12 { (pos, 0.0) } else { (pos.min(24) - 12, 1.0) };
        self.root_hz()
            * KEY_RATIOS[deg]
            * 2f64.powf(self.keys_octave + up + oct)
            * 2f64.powf(self.keys_tune[deg] / 1200.0)
    }

    pub fn from_patch(p: &Patch) -> Params {
        let pick = |list: &[(&str, &str)], id: &str, or: usize| index_of(list, id).unwrap_or(or) as u8;
        let mut oscs = [OscParams::default(); NUM_OSC];
        for (i, o) in oscs.iter_mut().enumerate() {
            let s = &p.oscs[i];
            *o = OscParams {
                on: s.on,
                wave: pick(&WAVES, &s.wave, 0),
                hz: p.osc_hz(i),
                ratio: parse_ratio(&s.ratio),
                oct: s.oct,
                detune: s.detune,
                level: s.level,
                pan: s.pan,
                drift: s.drift,
                fold: s.fold,
                fm: s.fm,
            };
        }
        let lfo = |i: usize| LfoParams {
            target: pick(&LFO_TARGETS, &p.lfos[i].target, 0),
            shape: pick(&LFO_SHAPES, &p.lfos[i].shape, 0),
            rate: p.lfos[i].rate,
            depth: p.lfos[i].depth,
            sync: p.lfos[i].sync,
            div: pick(&LFO_DIVS, &p.lfos[i].div, LFO_DIV_DEFAULT_INDEX),
        };
        let mut keys_tune = [0.0; NUM_KEYS];
        if let Some(t) = p.keys["tune"].as_array() {
            for (k, v) in keys_tune.iter_mut().zip(t) {
                *k = v.as_f64().unwrap_or(0.0);
            }
        }
        Params {
            root_note: p.root.note,
            root_octave: p.root.octave,
            a4: p.root.a4,
            keys_octave: p.keys["octave"].as_f64().unwrap_or(2.0),
            keys_tune,
            oscs,
            glide: p.root.glide,
            noise_color: pick(&NOISE_COLOURS, &p.noise.color, 1),
            noise_level: p.noise.level,
            noise_pan: p.noise.pan,
            filter: pick(&FILTER_TYPES, &p.filter.kind, 0),
            cutoff: p.filter.cutoff,
            q: p.filter.q,
            drive: p.filter.drive,
            lfos: [lfo(0), lfo(1)],
            attack: p.env.attack,
            release: p.env.release,
            delay_time: p.delay.time,
            feedback: p.delay.feedback,
            tone: p.delay.tone,
            delay_mix: p.delay.mix,
            reverb_mix: p.reverb.mix,
            volume: p.master.volume,
            keys: KeysParams::from_value(&p.keys),
            fx: FxParams::from_value(&p.fx),
            expr: expr::ExprCfg::from_patch(p),
            plates: Default::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    osc: Osc,
    raw: f64,
    drift: f64,
    freq: SmoothSlot,
    det: SmoothSlot,
    lvl: SmoothSlot,
    pan: SmoothSlot,
    fold: SmoothSlot,
    fm: SmoothSlot,
}

/// A Smooth with a Default (Web Audio's default value is set in `Engine::new`).
#[derive(Clone, Copy)]
struct SmoothSlot(Smooth);
impl Default for SmoothSlot {
    fn default() -> Self {
        SmoothSlot(Smooth::new(0.0))
    }
}

pub struct Engine {
    rate: f64,
    inv_rate: f64,
    tables: Wavetables,
    p: Params,
    running: bool,
    now: u64,
    drone_end: u64,
    solo: u8,
    voices: [Voice; NUM_OSC],
    rng: Rng,
    drift_count: u64,
    noise: Noise,
    noise_lvl: Smooth,
    noise_pan: Smooth,
    bq: [Biquad; 2],
    bq_coefs: Coefs,
    bq_freq: Smooth,
    bq_q: Smooth,
    ladder: [Ladder; 2],
    ld_g: f64,
    ld_res: Smooth,
    ld_drive: Smooth,
    bq_out: Smooth,
    ld_out: Smooth,
    coef_count: u32,
    lfo: [Lfo; 2],
    lfo_rate: [Smooth; 2],
    /// Each LFO's last value, before its depth (-1..1).
    lfo_out: [f64; 2],
    /// A synced LFO's value after its de-click (`SYNC_DECLICK`), and that one-pole's coefficient.
    lfo_soft: [f64; 2],
    declick: f64,
    lfo_amt: [Smooth; 2],
    amp: Smooth,
    env: Smooth,
    delay: [DelayLine; 2],
    delay_time: Smooth,
    fb: Smooth,
    tone_freq: Smooth,
    tone: [Biquad; 2],
    tone_coefs: Coefs,
    delay_send: Smooth,
    /// The feedback loop's extra render quantum.
    fb_ring: [[f32; LOOP_QUANTUM]; 2],
    fb_pos: usize,
    rev_send: Smooth,
    conv: Option<Box<Convolver>>,
    master: Smooth,
    comp: Compressor,
    peak: f32,
    keys: Keys,
    /// The plates' offsets (drift ones aren't glided: drift is a random walk).
    expr: [Smooth; expr::N],
    expr_drift: [f64; NUM_OSC],
    /// The panel's plate offsets, and the sequencer's plates (worked out here) on top of them.
    expr_live: ExprVals,
    expr_seq: ExprVals,
    seq_plates: expr::PlateMixer,
    /// Sequenced plates are playing, or their offsets are still returning.
    seq_plates_on: bool,
    fx: FxBank,
    /// The clock the sequencer and looper keep time by.
    pub transport: Transport,
    seq: Sequencer,
    looper: Looper,
    /// The settings the panel sent, and what the sequencer's lanes hold over them (NaN: no lane), by
    /// parameter index. `p` is the two together.
    base: Params,
    auto: Box<[f64]>,
    /// The audio input, this sample.
    input: [f64; 2],
}

impl Engine {
    /// A new engine for `rate` Hz. `seed` seeds the noise, the drift and the oscillators' start phases.
    /// Allocates (wavetables, delay lines): build it off the audio thread.
    pub fn new(rate: f64, seed: u64) -> Self {
        // Build the parameter registry here, off the audio thread, before anything looks it up there.
        let _ = crate::params::all();
        let mut rng = Rng::new(seed);
        let mut voices = [Voice::default(); NUM_OSC];
        for v in voices.iter_mut() {
            v.osc.phase = rng.unit();
            v.freq = SmoothSlot(Smooth::new(110.0)); // Web Audio's defaults, which the first change glides from
        }
        Engine {
            rate,
            inv_rate: 1.0 / rate,
            tables: Wavetables::new(rate),
            p: Params::default(),
            running: false,
            now: 0,
            drone_end: 0,
            solo: 0,
            expr_live: ExprVals::default(),
            expr_seq: ExprVals::default(),
            seq_plates: expr::PlateMixer::default(),
            seq_plates_on: false,
            voices,
            rng,
            drift_count: 0,
            noise: Noise::new(seed ^ 0x5eed),
            noise_lvl: Smooth::new(0.0),
            noise_pan: Smooth::new(0.0),
            bq: [Biquad::default(); 2],
            bq_coefs: Coefs::new(Kind::Lowpass, 350.0, 1.0, rate),
            bq_freq: Smooth::new(350.0),
            bq_q: Smooth::new(1.0),
            ladder: [Ladder::default(); 2],
            ld_g: ladder::coef(1000.0, rate),
            ld_res: Smooth::new(0.0),
            ld_drive: Smooth::new(0.0),
            bq_out: Smooth::new(1.0),
            ld_out: Smooth::new(0.0),
            coef_count: 0,
            lfo: [Lfo::default(); 2],
            lfo_rate: [Smooth::new(440.0); 2],
            lfo_out: [0.0; 2],
            lfo_soft: [0.0; 2],
            declick: 1.0 - (-1.0 / (SYNC_DECLICK * rate)).exp(),
            lfo_amt: [Smooth::new(0.0); 2],
            amp: Smooth::new(1.0),
            env: Smooth::new(0.0),
            delay: [
                DelayLine::new((5.0 * rate) as usize),
                DelayLine::new((5.0 * rate) as usize),
            ],
            delay_time: Smooth::new(0.0),
            fb: Smooth::new(0.0),
            tone_freq: Smooth::new(350.0),
            tone: [Biquad::default(); 2],
            tone_coefs: Coefs::new(Kind::Lowpass, 350.0, 1.0, rate),
            delay_send: Smooth::new(0.0),
            fb_ring: [[0.0; LOOP_QUANTUM]; 2],
            fb_pos: 0,
            rev_send: Smooth::new(0.0),
            conv: None,
            master: Smooth::new(0.7),
            comp: Compressor::new(rate),
            peak: 0.0,
            keys: {
                let mut k = Keys::new(rate);
                k.set_phases(|| rng.unit());
                k
            },
            expr: [Smooth::new(0.0); expr::N],
            expr_drift: [0.0; NUM_OSC],
            fx: FxBank::new(rate),
            transport: Transport::new(rate),
            seq: Sequencer::new(),
            looper: Looper::new(rate),
            base: Params::default(),
            auto: vec![f64::NAN; crate::params::count()].into_boxed_slice(),
            input: [0.0; 2],
        }
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Start every oscillator at phase 0 (for repeatable test renders).
    pub fn zero_phases(&mut self) {
        for v in self.voices.iter_mut() {
            v.osc.phase = 0.0;
        }
        self.keys.set_phases(|| 0.0);
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// True while the drone plays or is still fading out.
    pub fn sounding(&self) -> bool {
        self.running || self.now < self.drone_end
    }

    /// Any solo wins (and overrides mute); with no solos, mute decides.
    fn audible(&self, i: usize) -> bool {
        if self.solo != 0 {
            self.solo & (1 << i) != 0
        } else {
            self.p.oscs[i].on
        }
    }

    /// Apply new settings. `instant`: a patch was just loaded; with the drone stopped, pitches jump
    /// rather than glide (as in the browser).
    /// New settings from the panel. While the sequencer plays, its lanes keep hold of their controls.
    pub fn set_params(&mut self, p: &Params, instant: bool) {
        self.base = *p;
        let mut eff = *p;
        if self.seq.playing {
            let all = crate::params::all();
            for (i, v) in self.auto.iter().enumerate() {
                if !v.is_nan() {
                    all[i].apply(&mut eff, *v);
                }
            }
        }
        self.apply_params(&eff, instant);
    }

    fn apply_params(&mut self, p: &Params, instant: bool) {
        self.p = *p;
        let r = self.rate;
        let glide = if instant && !self.running {
            0.001
        } else {
            (p.glide / 3.0).max(0.005)
        };
        for i in 0..NUM_OSC {
            let o = p.oscs[i];
            let audible = self.audible(i);
            let v = &mut self.voices[i];
            v.freq.0.set(o.hz, glide, r);
            v.det.0.set(o.detune + v.drift, 0.05, r);
            v.lvl.0.set(if audible { o.level } else { 0.0 }, 0.06, r);
            v.pan.0.set(o.pan, 0.06, r);
            v.fold.0.set(o.fold, 0.05, r);
            v.fm.0.set(o.fm * o.fm * 4.0, 0.05, r); // squared so the low end of the knob is gentle
        }
        self.noise_lvl
            .set(if self.solo != 0 { 0.0 } else { p.noise_level }, 0.06, r);
        self.noise_pan.set(p.noise_pan, 0.06, r);
        let ladder = p.filter == FILTER_LADDER;
        self.bq_freq.set(p.cutoff, 0.04, r);
        self.bq_q.set(p.q, 0.04, r);
        self.ld_res.set(ladder::q_to_res(p.q), 0.04, r);
        self.ld_drive.set(p.drive, 0.04, r);
        self.bq_out.set(if ladder { 0.0 } else { 1.0 }, 0.03, r);
        self.ld_out.set(if ladder { 1.0 } else { 0.0 }, 0.03, r);
        let mut vol = 0.0;
        for i in 0..2 {
            let l = p.lfos[i];
            self.lfo_rate[i].set(l.rate, 0.1, r);
            let amount = match l.target {
                LFO_FILTER => l.depth * 4800.0, // cents: up to ±4 octaves
                LFO_PITCH => l.depth * 30.0,    // cents
                LFO_VOLUME => l.depth * 0.5,
                LFO_PAN => l.depth,
                _ => 0.0,
            };
            if l.target == LFO_VOLUME {
                vol += l.depth * 0.5;
            }
            self.lfo_amt[i].set(amount, 0.05, r);
        }
        // Keep tremolo from ever pushing the gain above unity.
        self.amp.set((1.0 - vol).max(0.0), 0.05, r);
        self.delay_time.set(p.delay_time, 0.15, r);
        self.fb.set(p.feedback, 0.05, r);
        self.tone_freq.set(p.tone, 0.05, r);
        self.delay_send.set(p.delay_mix, 0.05, r);
        self.rev_send.set(p.reverb_mix, 0.05, r);
        self.master.set(p.volume, 0.03, r);
        self.keys.set_params(&p.keys, self.now);
        self.fx.set(&p.fx);
        self.seq_plates_changed();
    }

    /// The plates' offsets (from the panel's hands; the sequencer's are added here).
    pub fn set_expr(&mut self, e: &ExprVals) {
        self.expr_live = *e;
        self.push_expr();
    }

    /// Work out the sequenced plates' offsets again (they moved, the settings did, or an attack ended).
    fn seq_plates_changed(&mut self) {
        let any = self.p.plates.iter().any(|p| p.on);
        if !any && !self.seq_plates_on {
            return;
        }
        let solo = self.solo;
        let oscs = self.p.oscs;
        let audible = move |i: usize| if solo != 0 { solo & (1 << i) != 0 } else { oscs[i].on };
        let now = self.now as f64 / self.rate;
        let (vals, _) = self.seq_plates.mix(&self.p, audible, &self.p.plates, now);
        self.expr_seq = vals;
        self.seq_plates_on = any;
        self.push_expr();
        if !any {
            // Let go: the offsets are on their way back; after this there's nothing to add.
            self.seq_plates.used = [false; expr::N];
            self.expr_seq = ExprVals::default();
        }
    }

    /// The panel's offsets and the sequencer's together, to glide to.
    fn push_expr(&mut self) {
        let mut e = self.expr_live;
        for k in 0..expr::N {
            let s = self.expr_seq.v[k];
            let stc = self.expr_seq.tc[k];
            if s != 0.0 || stc != ExprVals::default().tc[k] {
                e.tc[k] = if e.v[k] == 0.0 { stc } else { e.tc[k].min(stc) };
                e.v[k] += s;
            }
        }
        for k in 0..expr::N {
            if k < expr::F_CUT && k % 6 == expr::DRIFT {
                self.expr_drift[k / 6] = e.v[k] as f64;
            } else {
                self.expr[k].set(e.v[k] as f64, e.tc[k].max(0.001) as f64, self.rate);
            }
        }
    }

    /// Start (or re-press) a Keys note.
    pub fn key_on(&mut self, id: u32, hz: f64, p: f64) {
        self.keys.on(id, hz, p, self.now);
    }

    /// Slide a held Keys note (`hz`: a new pitch, if it moved).
    pub fn key_move(&mut self, id: u32, hz: Option<f64>, p: f64) {
        self.keys.moved(id, hz, p);
    }

    pub fn key_off(&mut self, id: u32) {
        self.keys.off(id, self.now);
    }

    pub fn keys_all_off(&mut self) {
        self.keys.all_off(self.now);
    }

    /// The ids of the Keys notes that have a voice.
    pub fn key_voices(&self) -> [Option<u32>; MAX_VOICES] {
        self.keys.voice_ids()
    }

    // ------------------------------------------------------------ sequencer

    /// New patterns (and tempo). Returns the old ones, to be freed off the audio thread.
    pub fn seq_set(&mut self, d: Box<SeqData>) -> Option<Box<SeqData>> {
        self.transport.bpm = d.bpm;
        self.transport.free = d.free;
        self.seq.set_data(d)
    }

    /// Start the sequencer (and the Transport) from the top of the chosen pattern.
    pub fn seq_play(&mut self) {
        self.transport.start();
        self.seq.play();
        self.auto.fill(f64::NAN);
    }

    /// Stop it: its notes end, and the controls stay where its lanes left them.
    pub fn seq_stop(&mut self) {
        self.seq.stop();
        self.seq_events();
        self.transport.stop();
        self.auto.fill(f64::NAN);
        // The sequencer's plates let go (its other controls stay where it left them).
        if self.p.plates.iter().any(|p| p.on) {
            let mut eff = self.p;
            eff.plates = Default::default();
            self.apply_params(&eff, false);
        }
    }

    pub fn seq_queue(&mut self, pattern: usize) {
        self.seq.queue(pattern);
    }

    /// A hand is on this control (a parameter index): its lane stands back for a moment.
    pub fn seq_hold(&mut self, param: usize) {
        self.seq.hold(param, (0.4 * self.rate) as u64);
        if let Some(a) = self.auto.get_mut(param) {
            *a = f64::NAN;
        }
        // A hand on a plate takes it from the sequencer straight away.
        use crate::params::Target::{PlateOn, PlateX, PlateY};
        if let Some(d) = crate::params::all().get(param) {
            if let PlateOn(i) | PlateY(i) | PlateX(i) = d.target {
                if self.p.plates[i] != self.base.plates[i] {
                    let mut eff = self.p;
                    eff.plates[i] = self.base.plates[i];
                    self.apply_params(&eff, false);
                }
            }
        }
    }

    /// Playing, the pattern, the position in it (beats) and the pattern queued next.
    pub fn seq_state(&self) -> (bool, usize, f64, Option<usize>) {
        (self.seq.playing, self.seq.pattern, self.seq.pos, self.seq.queued)
    }

    /// What the lanes hold, by parameter index (NaN: nothing), for the panel to show.
    pub fn lane_values(&self) -> &[f64] {
        &self.auto
    }

    /// Act on what the sequencer did this sample.
    fn seq_events(&mut self) {
        let n = self.seq.n_events;
        if n == 0 {
            return;
        }
        let mut eff = self.p;
        let mut moved = false;
        for k in 0..n {
            match self.seq.events[k] {
                seq::Event::NoteOn { id, pos, oct, v } => {
                    let hz = self.p.key_hz(pos as usize, oct);
                    self.key_on(id, hz, v);
                }
                seq::Event::NoteOff(id) => self.key_off(id),
                seq::Event::NoteMove { id, pos, oct, cents, v } => {
                    let hz = self.p.key_hz(pos as usize, oct) * 2f64.powf(cents / 1200.0);
                    self.key_move(id, Some(hz), v);
                }
                seq::Event::Param(i, v) => {
                    let d = &crate::params::all()[i];
                    if d.target == crate::params::Target::DronePlay {
                        if v >= 0.5 {
                            self.play();
                        } else {
                            self.stop();
                        }
                    }
                    d.apply(&mut eff, v);
                    self.auto[i] = v;
                    moved = true;
                }
            }
        }
        self.seq.n_events = 0;
        if moved {
            self.apply_params(&eff, false);
        }
    }

    // ------------------------------------------------------------ looper

    /// The audio input's next sample (call before `tick`).
    pub fn set_input(&mut self, l: f64, r: f64) {
        self.input = [l, r];
    }

    pub fn loop_params(&mut self, p: &LooperParams) {
        self.looper.set_params(p);
    }

    /// Give a track its buffer; returns one to free off the audio thread.
    pub fn loop_buffer(&mut self, track: usize, buf: Arc<LoopBuf>) -> Option<Arc<LoopBuf>> {
        self.looper.set_buffer(track, buf)
    }

    /// Press a track's key; returns a buffer to free off the audio thread (when a track is cleared).
    pub fn loop_action(&mut self, track: usize, a: looper::Action) -> Option<Arc<LoopBuf>> {
        self.looper.action(track, a, &self.transport)
    }

    /// A cleared track's buffer, once it has faded out: free it off the audio thread.
    pub fn loop_take_freed(&mut self) -> Option<Arc<LoopBuf>> {
        self.looper.take_freed()
    }

    pub fn loop_status(&self, track: usize) -> looper::Status {
        self.looper.status(track)
    }

    /// True while the drone or the Keys are sounding (or fading), the sequencer plays or a loop runs.
    pub fn busy(&self) -> bool {
        self.sounding() || self.keys.busy(self.now) || self.seq.playing || self.looper.busy()
    }

    /// Oscillator solos, one bit each (0: none).
    pub fn set_solo(&mut self, mask: u8) {
        self.solo = mask;
        let p = self.p;
        self.set_params(&p, false);
    }

    /// Swap in a new reverb, returning the old one so it can be dropped off the audio thread.
    pub fn set_reverb(&mut self, conv: Box<Convolver>) -> Option<Box<Convolver>> {
        self.conv.replace(conv)
    }

    /// Start the drone: the swell fades it in.
    pub fn play(&mut self) {
        self.running = true;
        self.env.set(1.0, (self.p.attack / 4.0).max(0.01), self.rate);
    }

    /// Stop: the swell fades it out, and the oscillators switch off once it has.
    pub fn stop(&mut self) {
        if !self.running {
            return;
        }
        self.running = false;
        let rel = self.p.release;
        self.env.set(0.0, (rel / 4.0).max(0.01), self.rate);
        self.drone_end = self.now + ((rel * 2.5 + 0.1) * self.rate) as u64;
    }

    /// The highest output peak since the last call.
    pub fn take_peak(&mut self) -> f32 {
        std::mem::take(&mut self.peak)
    }

    fn drift_tick(&mut self) {
        for i in 0..NUM_OSC {
            let o = self.p.oscs[i];
            let amt = o.drift + self.expr_drift[i];
            let v = &mut self.voices[i];
            v.drift += (self.rng.unit() - 0.5) * amt * 0.15;
            v.drift *= 0.985;
            v.drift = v.drift.clamp(-amt.abs(), amt.abs());
            v.det.0.set(o.detune + v.drift, 0.4, self.rate);
        }
    }

    fn update_coefs(&mut self, filter_cents: f64) {
        let kind = match self.p.filter {
            1 => Kind::Bandpass,
            2 => Kind::Highpass,
            3 => Kind::Notch,
            _ => Kind::Lowpass, // the ladder's biquad twin stays a low-pass
        };
        let hz = self.bq_freq.v * cents(filter_cents);
        self.bq_coefs = Coefs::new(kind, hz, self.bq_q.v + self.expr[expr::F_RES].v, self.rate);
        self.ld_g = ladder::coef(hz, self.rate);
        self.tone_coefs = Coefs::new(Kind::Lowpass, self.tone_freq.v, 1.0, self.rate);
    }

    /// One stereo sample.
    #[inline]
    pub fn tick(&mut self) -> (f64, f64) {
        // The Transport and the sequencer first, so a note lands on its own sample.
        self.transport.tick();
        self.seq.tick(self.transport.step());
        self.seq_events();
        self.now += 1;
        if self.now & 63 == 0
            && self.seq_plates_on
            && self.seq_plates.rising(self.p.expr.attack, self.now as f64 / self.rate)
        {
            self.seq_plates_changed();
        }
        if self.now >= self.drift_count {
            self.drift_count = self.now + (DRIFT_PERIOD * self.rate) as u64;
            if self.sounding() {
                self.drift_tick();
            }
        }

        // The plates' offsets glide on every sample, as the browser's ConstantSource nodes do.
        let mut e = [0.0f64; expr::N];
        for (o, s) in e.iter_mut().zip(self.expr.iter_mut()) {
            *o = s.step();
        }

        // LFOs
        let (mut f_cents, mut p_cents, mut vol, mut pan) = (0.0, 0.0, 0.0, 0.0);
        for i in 0..2 {
            let l = self.p.lfos[i];
            let rate = self.lfo_rate[i].step();
            let raw = if l.sync {
                let beats = LFO_DIV_BEATS[(l.div as usize).min(LFO_DIV_BEATS.len() - 1)];
                if self.transport.playing {
                    // Locked to the beat. The saw is offset half a cycle so its drop lands on the beat.
                    let off = if l.shape == 3 { 0.5 } else { 0.0 };
                    self.lfo[i].at(l.shape, self.transport.beat / beats + off)
                } else {
                    self.lfo[i].tick(l.shape, self.transport.bps() / beats, self.inv_rate)
                }
            } else {
                self.lfo[i].tick(l.shape, rate, self.inv_rate)
            };
            self.lfo_out[i] = raw;
            // A synced saw or square jumps on the beat; round the jump off so the pump and the gate
            // don't click. (Free LFOs run as in the browser, untouched.)
            let raw = if l.sync {
                self.lfo_soft[i] += (raw - self.lfo_soft[i]) * self.declick;
                self.lfo_soft[i]
            } else {
                self.lfo_soft[i] = raw;
                raw
            };
            let y = raw * self.lfo_amt[i].step();
            match l.target {
                LFO_FILTER => f_cents += y,
                LFO_PITCH => p_cents += y,
                LFO_VOLUME => vol += y,
                LFO_PAN => pan += y,
                _ => {}
            }
        }

        // Oscillators and noise into the bus
        let (mut bl, mut br) = (0.0, 0.0);
        if self.sounding() {
            let tables = &self.tables;
            for i in 0..NUM_OSC {
                let fm_in = if i == 0 {
                    self.voices[NUM_OSC - 1].raw
                } else {
                    self.voices[i - 1].raw
                };
                let wave = self.p.oscs[i].wave as usize;
                let v = &mut self.voices[i];
                let eo = |f: usize| e[expr::osc(i, f)];
                let hz = v.freq.0.step() * cents(v.det.0.step() + p_cents + eo(expr::DET));
                // Web Audio clamps a parameter to its range after adding its inputs.
                let fm = (v.fm.0.step() + eo(expr::FM)).clamp(0.0, 8.0);
                let fold = (v.fold.0.step() + eo(expr::FOLD)).clamp(0.0, 1.0);
                let x = v.osc.tick(tables, wave, hz, fm, fm_in, fold, self.inv_rate);
                v.raw = x;
                let g = v.lvl.0.step() + eo(expr::LEVEL);
                let pn = v.pan.0.step() + eo(expr::PAN) + if i % 2 == 1 { -pan } else { pan }; // odd and even move opposite ways
                if g != 0.0 {
                    let (gl, gr) = pan_gains(pn);
                    bl += x * g * gl;
                    br += x * g * gr;
                }
            }
            let nl = self.noise_lvl.step();
            let np = self.noise_pan.step();
            if nl > 1e-7 {
                let n = self.noise.tick(self.p.noise_color) * nl;
                let (gl, gr) = pan_gains(np);
                bl += n * gl;
                br += n * gr;
            }
        }
        bl *= 0.22; // headroom for six oscillators
        br *= 0.22;

        // Filter: biquad and ladder in parallel, crossfaded to the selected one
        self.bq_freq.step();
        self.bq_q.step();
        self.tone_freq.step();
        if self.coef_count == 0 {
            self.update_coefs(f_cents + e[expr::F_CUT]);
        }
        self.coef_count = (self.coef_count + 1) % COEF_EVERY;
        let bo = self.bq_out.step();
        let lo = self.ld_out.step();
        let res = (self.ld_res.step() + e[expr::F_LRES]).clamp(0.0, 1.1);
        let drive = self.ld_drive.step();
        let mut y = [0.0f64; 2];
        for (c, x) in [bl, br].into_iter().enumerate() {
            let mut out = 0.0;
            if bo > 1e-6 {
                out += self.bq[c].tick(&self.bq_coefs, x) * bo;
            }
            if lo > 1e-6 && self.sounding() {
                out += self.ladder[c].tick(x, self.ld_g, res, drive) * lo;
            }
            y[c] = out;
        }

        // Tremolo, then the swell
        let g = (self.amp.step() + vol) * self.env.step();
        let (el, er) = (y[0] * g, y[1] * g);

        // The Keys
        let (kl, kr) = self.keys.tick(&self.tables, self.now);

        // The effects on the drone and the Keys, before the Delay and Reverb. An empty bank isn't in the
        // path, so nothing changes.
        let (el, er, kl, kr) = if self.fx.active_lanes() {
            let ([a, b], [c, d]) = self.fx.tick_lanes([el, er], [kl, kr]);
            (a, b, c, d)
        } else {
            (el, er, kl, kr)
        };

        // Delay with a darkening feedback loop: the drone and the Keys feed it
        let d_samples = self.delay_time.step() * self.rate;
        let fb = self.fb.step() + e[expr::SP_FB];
        let send = self.delay_send.step() + e[expr::SP_DLY];
        let mut dl = [0.0f64; 2];
        for (c, x) in [el + kl, er + kr].into_iter().enumerate() {
            let d = self.delay[c].read(d_samples);
            let t = self.tone[c].tick(&self.tone_coefs, d);
            let looped = std::mem::replace(&mut self.fb_ring[c][self.fb_pos], t as f32) as f64;
            self.delay[c].write(x * send + looped * fb);
            dl[c] = t;
        }
        self.fb_pos = (self.fb_pos + 1) % LOOP_QUANTUM;

        // Reverb: the drone, the Keys and the delay's echoes all feed it
        let rs = self.rev_send.step() + e[expr::SP_REV];
        let (rl, rr) = match self.conv.as_mut() {
            Some(c) => c.tick((el + kl + dl[0]) * rs, (er + kr + dl[1]) * rs),
            None => (0.0, 0.0),
        };

        let dry = 1.0 + e[expr::SP_DRY];
        let m = self.master.step();
        let (mut l, mut r) = (el * dry + kl + dl[0] + rl, er * dry + kr + dl[1] + rr);
        // The effects on the whole mix, after them.
        if self.fx.active_mix() {
            (l, r) = self.fx.tick_mix(l, r);
        }
        // The looper records the synth as it is here (without the loops) or the input, and adds its loops
        // and the monitored input.
        let lp = self.looper.tick([l, r], self.input, &self.transport);
        l += lp[0];
        r += lp[1];
        l *= m;
        r *= m;
        self.comp.tick(&mut l, &mut r);
        let pk = l.abs().max(r.abs()) as f32;
        if pk > self.peak {
            self.peak = pk;
        }
        (l, r)
    }

    /// Fill two channel buffers.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (a, b) = self.tick();
            *l = a as f32;
            *r = b as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::convolver::{impulse_seeded, Convolver};
    use crate::looper::{self, LoopBuf};
    use crate::patch::{factory, random};

    fn engine(p: &Patch) -> Engine {
        let mut e = Engine::new(48000.0, 3);
        e.set_reverb(Box::new(Convolver::new(
            &impulse_seeded(p.reverb.decay, 48000.0, 1),
            48000.0,
        )));
        e.set_params(&Params::from_patch(p), true);
        e
    }

    fn peak(e: &mut Engine, seconds: f64) -> f64 {
        (0..(seconds * 48000.0) as usize)
            .map(|_| {
                let (l, r) = e.tick();
                assert!(l.is_finite() && r.is_finite());
                l.abs().max(r.abs())
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn silent_until_play_then_fades_out_after_stop() {
        let mut p = factory().remove(0);
        p.env = crate::patch::Env {
            attack: 0.2,
            release: 0.2,
        };
        p.delay.mix = 0.0;
        p.reverb.mix = 0.0;
        let mut e = engine(&p);
        assert_eq!(peak(&mut e, 0.5), 0.0);
        e.play();
        assert!(peak(&mut e, 2.0) > 0.05);
        e.stop();
        assert!(e.sounding());
        peak(&mut e, 1.0);
        assert!(!e.sounding());
        assert!(peak(&mut e, 0.5) < 1e-4);
    }

    #[test]
    fn mute_and_solo() {
        let mut p = factory().pop().unwrap(); // Init: only OSC 1 on
        p.delay.mix = 0.0;
        p.reverb.mix = 0.0;
        p.env.attack = 0.05;
        let mut e = engine(&p);
        e.play();
        let on = peak(&mut e, 1.0);
        e.set_solo(0b10); // solo OSC 2, which is muted: solo wins
        peak(&mut e, 0.5);
        let solo2 = peak(&mut e, 0.5);
        p.oscs[0].on = false;
        e.set_solo(0);
        e.set_params(&Params::from_patch(&p), false);
        peak(&mut e, 0.5);
        let none = peak(&mut e, 0.5);
        assert!(on > 0.05 && solo2 > 0.05, "{on} {solo2}");
        assert!(none < 1e-3, "{none}");
    }

    #[test]
    fn extreme_and_random_settings_stay_finite_and_bounded() {
        let mut s = 11u64;
        let mut rnd = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64
        };
        let base = factory().remove(0);
        for k in 0..6 {
            let mut p = random(&base, &mut rnd);
            if k % 2 == 0 {
                p.delay = crate::patch::Delay {
                    time: 0.02,
                    feedback: 0.92,
                    tone: 12000.0,
                    mix: 1.0,
                };
                p.filter = crate::patch::Filter {
                    kind: "ladder".into(),
                    cutoff: 18000.0,
                    q: 20.0,
                    drive: 1.0,
                };
                for o in p.oscs.iter_mut() {
                    o.fm = 1.0;
                    o.fold = 1.0;
                    o.level = 1.0;
                    o.on = true;
                }
                p.master.volume = 1.0;
                p.env.attack = 0.05;
            }
            p.oscs[0].wave = "no such wave".into();
            p.lfos[0].target = "nowhere".into();
            let mut e = engine(&p);
            e.play();
            let pk = peak(&mut e, 1.5);
            assert!(pk < 4.0, "patch {k}: peak {pk}");
        }
    }

    #[test]
    fn a_full_effects_bank_before_or_after_stays_bounded() {
        for place in ["pre", "post"] {
            let mut p = factory().remove(0);
            p.env.attack = 0.05;
            let slots: Vec<_> = ["chorus", "flanger", "phaser", "tape", "drive", "tremolo"]
                .iter()
                .map(|t| {
                    let mut s = crate::fx::default_slot(crate::fx::kind_index(t).unwrap());
                    s["mix"] = serde_json::json!(1.0);
                    s["feedback"] = serde_json::json!(0.95);
                    s
                })
                .collect();
            let input = if place == "pre" { "both" } else { "mix" };
            let slots: Vec<_> = slots
                .into_iter()
                .map(|mut s| {
                    s["in"] = serde_json::json!(input);
                    s
                })
                .collect();
            p.fx = crate::fx::normalize(&serde_json::json!({"slots": slots}));
            let mut e = engine(&p);
            e.play();
            let pk = peak(&mut e, 2.0);
            assert!(pk > 0.05 && pk < 4.0, "{place}: peak {pk}");
        }
    }

    #[test]
    fn the_sequencer_plays_notes_and_moves_controls() {
        let mut p = factory().pop().unwrap(); // Init
        p.delay.mix = 0.0;
        p.reverb.mix = 0.0;
        p.keys["release"] = serde_json::json!(0.05);
        let mut e = engine(&p);
        let sq = crate::seq::normalize(&serde_json::json!({"bpm": 120, "patterns": [{"len": 4,
            "notes": [{"t": 0, "d": 1, "pos": 7}],
            "lanes": {"master.volume": [[0, 0.2], [4, 0.9]]}}]}));
        e.seq_set(Box::new(crate::seq::SeqData::from_value(&sq)));
        e.seq_play();
        assert!(peak(&mut e, 0.4) > 0.02, "the note sounds without the drone");
        let vol = crate::params::by_id("master.volume").unwrap();
        let v1 = e.lane_values()[vol];
        peak(&mut e, 0.6);
        let v2 = e.lane_values()[vol];
        assert!(v1 > 0.2 && v2 > v1 && (e.p.volume - v2).abs() < 1e-9, "{v1} {v2}");
        // The panel's settings arrive; the lane keeps hold of Volume while it plays.
        let mut base = Params::from_patch(&p);
        base.volume = 0.05;
        e.set_params(&base, false);
        assert!((e.p.volume - v2).abs() < 1e-9);
        // Stopped: the note is let go, and the next settings from the panel are what count.
        e.seq_stop();
        peak(&mut e, 0.5);
        assert!(peak(&mut e, 0.2) < 1e-3);
        e.set_params(&base, false);
        assert_eq!(e.p.volume, 0.05);
    }

    /// A synced Pump ducks on each beat (its bottom a moment after it) and is most of the way back by the
    /// half beat, without a jump anywhere.
    #[test]
    fn a_synced_pump_ducks_on_the_beat() {
        let mut p = factory().pop().unwrap();
        p.lfos[0].sync = true;
        p.lfos[0].div = "1/4".into();
        p.lfos[0].shape = "pump".into();
        p.lfos[0].target = "volume".into();
        p.lfos[0].depth = 0.8;
        let mut e = engine(&p);
        let sq = crate::seq::normalize(&serde_json::json!({"bpm": 120, "patterns": [{"len": 4}]}));
        e.seq_set(Box::new(crate::seq::SeqData::from_value(&sq)));
        e.seq_play();
        // A beat at 120 is 24000 samples: the bottom comes 2% in, and by the half beat it's well up.
        let mut ys = vec![];
        for _ in 0..24000 {
            e.tick();
            ys.push(e.lfo_out[0]);
        }
        let (lo, at) = ys
            .iter()
            .enumerate()
            .fold((2.0, 0), |m, (i, &y)| if y < m.0 { (y, i) } else { m });
        assert!(lo < -0.99 && (400..600).contains(&at), "{lo} at {at}");
        assert!(ys[12000] > 0.6, "{}", ys[12000]);
        assert!(ys.windows(2).all(|w| (w[1] - w[0]).abs() < 0.01));
    }

    /// A synced LFO keeps time with the Transport: on the beat while it plays (the saw's drop and the
    /// square's opening land on it), and at the tempo's rate while it's stopped.
    #[test]
    fn a_synced_lfo_keeps_time_with_the_transport() {
        let mut p = factory().pop().unwrap();
        p.lfos[0].sync = true;
        p.lfos[0].div = "1/8".into();
        p.lfos[0].shape = "sawtooth".into();
        p.lfos[1].sync = true;
        p.lfos[1].div = "1bar".into();
        p.lfos[1].shape = "square".into();
        let mut e = engine(&p);
        let sq = crate::seq::normalize(&serde_json::json!({"bpm": 120, "patterns": [{"len": 4}]}));
        e.seq_set(Box::new(crate::seq::SeqData::from_value(&sq)));
        // Stopped, it runs free at the tempo: a 1/8 at 120 is 4 Hz, 12000 samples a cycle.
        let mut last = 0.0;
        let mut drops = vec![];
        for n in 0..48000 {
            e.tick();
            if e.lfo_out[0] < last - 1.0 {
                drops.push(n);
            }
            last = e.lfo_out[0];
        }
        assert_eq!(drops.len(), 4, "{drops:?}");
        assert!(drops.windows(2).all(|w| w[1] - w[0] == 12000), "{drops:?}");
        // Playing, the phase comes from the beat, whatever it was before.
        e.seq_play();
        e.tick();
        assert!(e.lfo_out[0] < -0.99, "the saw drops on the beat: {}", e.lfo_out[0]);
        assert_eq!(e.lfo_out[1], 1.0, "the square opens on the bar");
        for _ in 0..6000 {
            e.tick(); // a quarter of a beat on: halfway through the 1/8
        }
        assert!(e.lfo_out[0].abs() < 1e-3, "{}", e.lfo_out[0]);
        for _ in 0..42000 {
            e.tick(); // beat 2.25: the second half of the bar
        }
        assert_eq!(e.lfo_out[1], -1.0);
        // What reaches the sound has no jumps: the saw's drop is rounded off over a few milliseconds.
        let mut last = e.lfo_soft[0];
        for _ in 0..48000 {
            e.tick();
            assert!((e.lfo_soft[0] - last).abs() < 0.03, "{last} {}", e.lfo_soft[0]);
            last = e.lfo_soft[0];
        }
        // A faster tempo, a faster LFO.
        let sq = crate::seq::normalize(&serde_json::json!({"bpm": 240, "patterns": [{"len": 4}]}));
        e.seq_set(Box::new(crate::seq::SeqData::from_value(&sq)));
        e.seq_stop();
        let (mut drops, mut last) = (vec![], e.lfo_out[0]);
        for n in 0..48000 {
            e.tick();
            if e.lfo_out[0] < last - 1.0 {
                drops.push(n);
            }
            last = e.lfo_out[0];
        }
        assert!(
            drops.len() >= 7 && drops.windows(2).all(|w| w[1] - w[0] == 6000),
            "{drops:?}"
        );
    }

    #[test]
    fn the_sequencer_starts_and_stops_the_drone() {
        let p = factory().pop().unwrap();
        let mut e = engine(&p);
        let sq = crate::seq::normalize(&serde_json::json!({"bpm": 120, "patterns": [{"len": 4,
            "lanes": {"drone.play": [[0, 0], [1, 1], [3, 0]]}}]}));
        e.seq_set(Box::new(crate::seq::SeqData::from_value(&sq)));
        e.seq_play();
        peak(&mut e, 0.4); // beat 0.8
        assert!(!e.running());
        peak(&mut e, 0.2); // beat 1.2
        assert!(e.running());
        peak(&mut e, 1.0); // beat 3.2
        assert!(!e.running());
    }

    #[test]
    fn the_sequencer_plays_the_plates() {
        let p = factory().pop().unwrap(); // Init
        let mut e = engine(&p);
        let sq = crate::seq::normalize(&serde_json::json!({"bpm": 120, "patterns": [{"len": 4,
            "lanes": {"plate.filter.on": [[0, 1], [4, 1]], "plate.filter.y": [[0, 0.5], [4, 0.5]]}}]}));
        e.seq_set(Box::new(crate::seq::SeqData::from_value(&sq)));
        e.play();
        e.seq_play();
        peak(&mut e, 0.5);
        // Half way up the Filter plate opens the cutoff half way to the top, in cents.
        let want = 0.5 * 1200.0 * (18000.0 / p.filter.cutoff).log2();
        let cut = e.expr[expr::F_CUT].v;
        assert!((cut - want).abs() < want * 0.05, "{cut} vs {want}");
        // The panel's own plates add to it.
        let mut live = ExprVals::default();
        live.v[expr::F_CUT] = 100.0;
        e.set_expr(&live);
        peak(&mut e, 0.3);
        assert!((e.expr[expr::F_CUT].v - want - 100.0).abs() < want * 0.05);
        // A hand on the plate takes it over at once.
        e.seq_hold(crate::params::plate_params(expr::FILTER_PLATE)[0]);
        e.set_expr(&ExprVals::default());
        peak(&mut e, 0.2);
        assert!(!e.p.plates[expr::FILTER_PLATE].on);
        // Stopped: the plate lets go and its offset returns.
        e.seq_play();
        peak(&mut e, 0.5);
        assert!(e.p.plates[expr::FILTER_PLATE].on);
        e.seq_stop();
        peak(&mut e, 3.0);
        assert!(e.expr[expr::F_CUT].v.abs() < 1.0, "{}", e.expr[expr::F_CUT].v);
    }

    #[test]
    fn the_looper_records_the_synth_and_plays_it_back() {
        let mut p = factory().pop().unwrap();
        p.delay.mix = 0.0;
        p.reverb.mix = 0.0;
        p.keys["release"] = serde_json::json!(0.02);
        let mut e = engine(&p);
        e.loop_buffer(0, LoopBuf::new(48000 * 4));
        e.key_on(1, 220.0, 0.9);
        e.loop_action(0, looper::Action::Record);
        let heard = peak(&mut e, 0.5);
        e.loop_action(0, looper::Action::Record);
        e.key_off(1);
        peak(&mut e, 0.3);
        assert_eq!(e.loop_status(0).state, looper::State::Playing);
        assert_eq!(e.loop_status(0).len, 24000);
        // The Keys have stopped; the loop plays them back.
        let back = peak(&mut e, 0.5);
        assert!(back > heard * 0.5, "{back} vs {heard}");
        e.loop_action(0, looper::Action::PlayStop);
        peak(&mut e, 0.1);
        assert!(peak(&mut e, 0.2) < 1e-4, "stopped");
        assert!(
            e.loop_action(0, looper::Action::Clear).is_some(),
            "the buffer comes back to be freed"
        );
    }

    #[test]
    fn keys_voices_steal_and_release() {
        let mut p = factory().pop().unwrap();
        p.keys["voices"] = serde_json::json!(2);
        p.keys["release"] = serde_json::json!(0.1);
        p.delay.mix = 0.0;
        p.reverb.mix = 0.0;
        let mut e = engine(&p);
        assert!(!e.busy());
        e.key_on(1, 220.0, 0.8);
        e.key_on(2, 330.0, 0.8);
        assert!(peak(&mut e, 0.3) > 0.02, "the Keys sound without the drone");
        e.key_on(3, 440.0, 0.8); // only two voices: the oldest (1) is stolen
        let v = e.key_voices();
        assert!(
            v.contains(&Some(2)) && v.contains(&Some(3)) && !v.contains(&Some(1)),
            "{v:?}"
        );
        e.key_off(2);
        e.key_off(3);
        assert!(e.busy());
        peak(&mut e, 0.5);
        assert!(!e.busy());
        assert!(peak(&mut e, 0.2) < 1e-4);
    }

    #[test]
    fn mono_glides_from_the_last_note() {
        let mut p = factory().pop().unwrap();
        p.keys["voices"] = serde_json::json!(1);
        let mut e = engine(&p);
        e.key_on(1, 220.0, 0.8);
        peak(&mut e, 0.1);
        e.key_on(2, 330.0, 0.8);
        assert_eq!(e.key_voices()[0], Some(2));
        assert_eq!(e.key_voices()[1], None);
    }

    #[test]
    fn a_swell_plate_brings_a_muted_oscillator_in() {
        let mut p = factory().pop().unwrap(); // Init: OSC 1 on, the rest muted
        p.oscs[0].on = false;
        p.delay.mix = 0.0;
        p.reverb.mix = 0.0;
        p.env.attack = 0.05;
        let mut e = engine(&p);
        e.play();
        assert!(peak(&mut e, 0.5) < 1e-3);
        let mut x = ExprVals::default();
        x.v[expr::osc(2, expr::LEVEL)] = 0.8;
        x.tc[expr::osc(2, expr::LEVEL)] = 0.05;
        e.set_expr(&x);
        assert!(peak(&mut e, 0.5) > 0.05);
        e.set_expr(&ExprVals::default()); // let go: back to the panel's settings
        peak(&mut e, 2.0);
        assert!(peak(&mut e, 0.3) < 1e-3);
    }
}
