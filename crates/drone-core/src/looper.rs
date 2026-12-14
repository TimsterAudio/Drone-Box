//! The looper: tracks that record the synth or an audio input, play it back in a loop, overdub (with
//! decay, so old layers fade), undo and redo, and play at half speed or reversed. Loops keep time with
//! each other (the first loop sets a master length) or with the Transport's bars, or run free.
//!
//! Each track's audio lives in a [`LoopBuf`]: two layers of stereo samples, stored as atomics so the
//! panel can read them (to draw the waveform, to export a WAV) while the audio thread plays. The panel
//! allocates a buffer and hands it over; the engine never allocates or frees one (a cleared track's
//! buffer goes back through the garbage queue).
//!
//! **Overdub and undo without copying.** A track plays its current layer. An overdub writes the mix of
//! the old sound (times the decay) and the new one into the *other* layer, as the loop plays; until the
//! whole loop has been written once, the part not yet reached is still read from the current layer.
//! When the overdub ends early, the rest is copied across a little every sample. Then the layers swap:
//! the old one is kept, so undo (and redo) is swapping back.

use crate::dsp::smooth::Smooth;
use crate::transport::Transport;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

/// The most tracks; the panel shows `TRACKS`.
pub const MAX_TRACKS: usize = 8;
pub const TRACKS: usize = 4;
/// Frames copied each sample when an overdub that ended early is filled in.
const COPY_PER_SAMPLE: usize = 16;
/// The crossfade at a loop's seam, and the ramp in and out of an overdub, in seconds.
const XFADE: f64 = 0.01;

/// A track's audio: two layers of interleaved stereo frames.
pub struct LoopBuf {
    frames: usize,
    layers: [Box<[AtomicU32]>; 2],
}

impl LoopBuf {
    /// Room for `frames` stereo frames, silent. Allocates: off the audio thread.
    pub fn new(frames: usize) -> Arc<LoopBuf> {
        let layer = || (0..frames.max(1) * 2).map(|_| AtomicU32::new(0)).collect();
        Arc::new(LoopBuf {
            frames: frames.max(1),
            layers: [layer(), layer()],
        })
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    #[inline]
    pub fn get(&self, layer: usize, i: usize) -> [f32; 2] {
        let l = &self.layers[layer & 1];
        [
            f32::from_bits(l[2 * i].load(Relaxed)),
            f32::from_bits(l[2 * i + 1].load(Relaxed)),
        ]
    }

    #[inline]
    fn set(&self, layer: usize, i: usize, v: [f32; 2]) {
        let l = &self.layers[layer & 1];
        l[2 * i].store(v[0].to_bits(), Relaxed);
        l[2 * i + 1].store(v[1].to_bits(), Relaxed);
    }

    /// The loudest sample in frames `from..to` of a layer, for drawing.
    pub fn peak(&self, layer: usize, from: usize, to: usize) -> f32 {
        (from..to.min(self.frames))
            .map(|i| {
                let [a, b] = self.get(layer, i);
                a.abs().max(b.abs())
            })
            .fold(0.0, f32::max)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    /// Nothing recorded.
    #[default]
    Empty,
    /// Waiting for the next bar to start recording.
    Armed,
    Recording,
    /// Recording on until the loop's length (a bar line, a multiple of the master length, or the input
    /// latency) is reached.
    Closing,
    Playing,
    Overdub,
    /// Silent; the loop keeps its place, so it comes back in time.
    Stopped,
}

impl State {
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(c: u8) -> State {
        use State::*;
        [Empty, Armed, Recording, Closing, Playing, Overdub, Stopped]
            .get(c as usize)
            .copied()
            .unwrap_or(Empty)
    }
}

/// How loop lengths are kept together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sync {
    /// Each loop is as long as you recorded it.
    Free,
    /// The first loop sets the length; later ones round to a multiple (or a half or quarter) of it.
    #[default]
    Master,
    /// Recording starts and ends on the Transport's bar lines (while it plays; otherwise as Master).
    Bars,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackParams {
    pub level: f64,
    pub pan: f64,
    pub half: bool,
    pub reverse: bool,
    /// How much of the old sound each overdub pass keeps (1 keeps it all).
    pub decay: f64,
    /// Record the audio input rather than the synth.
    pub input: bool,
}

impl Default for TrackParams {
    fn default() -> Self {
        TrackParams {
            level: 0.8,
            pan: 0.0,
            half: false,
            reverse: false,
            decay: 1.0,
            input: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LooperParams {
    pub tracks: [TrackParams; MAX_TRACKS],
    pub sync: Sync,
    /// How much of the audio input to hear directly.
    pub monitor: f64,
    /// Frames between a sound leaving the output and coming back in at the input: recordings from the
    /// input are moved earlier by this much, so they line up with what you heard.
    pub latency: usize,
}

impl Default for LooperParams {
    fn default() -> Self {
        LooperParams {
            tracks: [TrackParams::default(); MAX_TRACKS],
            sync: Sync::Master,
            monitor: 0.0,
            latency: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// The loop key: record a first take, close it, overdub, end the overdub.
    Record,
    /// Play or stop.
    PlayStop,
    /// Undo or redo the last overdub.
    Undo,
    Clear,
}

/// What the panel sees of a track.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    pub state: State,
    pub len: usize,
    pub pos: usize,
    pub layer: usize,
    /// Frames recorded so far in a first take.
    pub recorded: usize,
    /// There's an overdub to undo, or an undo to redo.
    pub can_undo: bool,
}

#[derive(Default)]
struct Track {
    buf: Option<Arc<LoopBuf>>,
    state: State,
    len: usize,
    pos: f64,
    cur: usize,
    /// The overdub's span in the other layer: from `od_start`, `od_count` frames written (or copied).
    od_start: usize,
    od_count: usize,
    /// The direction the overdub went (backwards when reversed).
    od_back: bool,
    copying: bool,
    /// The other layer holds the state before the last overdub (or after an undo).
    alt: bool,
    rec_n: usize,
    /// The length a closing first take will have.
    target: usize,
    /// Fades the track in and out (play, stop), so nothing clicks.
    gain: Smooth,
    /// Ramps an overdub in and out (punch in and out without a click).
    od_g: Smooth,
    /// An overdub that has been ended but is still ramping out.
    od_ending: bool,
    /// Cleared while it played: it fades out, then empties.
    clearing: bool,
    level: Smooth,
    pan: Smooth,
}

impl Track {
    /// The `k`th frame of the overdub's span.
    fn span_at(&self, k: usize) -> usize {
        let len = self.len.max(1);
        if self.od_back {
            (self.od_start + len - k % len) % len
        } else {
            (self.od_start + k) % len
        }
    }

    fn in_span(&self, i: usize) -> bool {
        let len = self.len.max(1);
        let d = if self.od_back {
            (self.od_start + len - i) % len
        } else {
            (i + len - self.od_start) % len
        };
        d < self.od_count
    }

    /// Writing an overdub (or ramping one out).
    fn overdubbing(&self) -> bool {
        self.state == State::Overdub || self.od_ending
    }

    #[inline]
    fn read(&self, buf: &LoopBuf, i: usize) -> [f32; 2] {
        if (self.overdubbing() || self.copying) && self.in_span(i) {
            buf.get(1 - self.cur, i)
        } else {
            buf.get(self.cur, i)
        }
    }

    /// The overdub is complete (or filled in): the other layer becomes the current one.
    fn swap_in(&mut self) {
        self.cur = 1 - self.cur;
        self.copying = false;
        self.od_count = 0;
        self.alt = true;
    }
}

pub struct Looper {
    rate: f64,
    /// The seam crossfade and overdub ramp, in frames.
    xf: usize,
    tracks: Vec<Track>,
    pub params: LooperParams,
    /// The length every loop is measured against (Master sync), once there is one.
    master: Option<usize>,
    /// Buffers of tracks that finished clearing, waiting to go back to be freed (room for every
    /// track, made up front, so pushing never allocates).
    freed: Vec<Arc<LoopBuf>>,
}

impl Looper {
    /// Allocates the tracks (not their audio): off the audio thread.
    pub fn new(rate: f64) -> Looper {
        Looper {
            rate,
            xf: (XFADE * rate) as usize,
            tracks: (0..MAX_TRACKS)
                .map(|_| Track {
                    gain: Smooth::new(0.0),
                    level: Smooth::new(0.8),
                    pan: Smooth::new(0.0),
                    ..Default::default()
                })
                .collect(),
            params: LooperParams::default(),
            master: None,
            freed: Vec::with_capacity(MAX_TRACKS),
        }
    }

    pub fn set_params(&mut self, p: &LooperParams) {
        self.params = *p;
        for (t, tp) in self.tracks.iter_mut().zip(p.tracks.iter()) {
            t.level.set(tp.level, 0.03, self.rate);
            t.pan.set(tp.pan, 0.03, self.rate);
        }
    }

    /// Give a track its buffer. Returns the one it had, to be freed off the audio thread.
    pub fn set_buffer(&mut self, track: usize, buf: Arc<LoopBuf>) -> Option<Arc<LoopBuf>> {
        let t = self.tracks.get_mut(track)?;
        if !matches!(t.state, State::Empty) {
            // A track that holds a loop keeps its buffer: hand the new one straight back.
            return Some(buf);
        }
        t.buf.replace(buf)
    }

    pub fn status(&self, track: usize) -> Status {
        let t = &self.tracks[track];
        Status {
            state: t.state,
            len: t.len,
            pos: t.pos as usize,
            layer: t.cur,
            recorded: t.rec_n,
            can_undo: t.alt && !t.copying && !t.overdubbing(),
        }
    }

    pub fn master_len(&self) -> Option<usize> {
        self.master
    }

    /// Whether any track is recording, playing or overdubbing (so the engine keeps running).
    pub fn busy(&self) -> bool {
        self.tracks
            .iter()
            .any(|t| !matches!(t.state, State::Empty | State::Stopped) || t.gain.v > 1e-4)
    }

    /// Press a key. Returns a buffer to free when a track is cleared.
    pub fn action(&mut self, track: usize, a: Action, transport: &Transport) -> Option<Arc<LoopBuf>> {
        let sync = self.params.sync;
        let bars = sync == Sync::Bars && transport.playing;
        let latency = if self.params.tracks[track].input {
            self.params.latency
        } else {
            0
        };
        let master = self.master;
        let t = self.tracks.get_mut(track)?;
        if t.clearing {
            return None; // it empties in a moment; nothing else to do with it
        }
        match (a, t.state) {
            (Action::Record, State::Empty) if t.buf.is_some() => {
                t.rec_n = 0;
                t.cur = 0;
                t.alt = false;
                t.len = 0;
                t.state = if bars { State::Armed } else { State::Recording };
            }
            (Action::Record, State::Armed) => t.state = State::Empty,
            (Action::Record, State::Recording) => {
                // The length: to a bar line, to the master's measure, or as recorded.
                let n = t.rec_n.max(1);
                t.target = if bars {
                    let bar = transport.bar_samples().max(1.0);
                    ((n as f64 / bar).ceil().max(1.0) * bar) as usize
                } else {
                    match (sync, master) {
                        (Sync::Master | Sync::Bars, Some(m)) => fit_to(n, m),
                        _ => n,
                    }
                };
                let cap = t.buf.as_ref().map_or(0, |b| b.frames());
                t.target = t.target.min(cap.saturating_sub(latency)).max(1);
                t.state = State::Closing;
            }
            (Action::Record, State::Playing | State::Stopped) if !t.copying && !t.od_ending => {
                t.state = State::Overdub;
                t.od_g.jump(0.0);
                t.od_g.set(1.0, XFADE / 4.0, self.rate);
                t.gain.set(1.0, 0.005, self.rate);
                let len = t.len.max(1);
                t.od_start = (t.pos as usize % len + len - latency % len) % len;
                t.od_count = 0;
                t.od_back = self.params.tracks[track].reverse;
                t.alt = false;
            }
            (Action::Record, State::Overdub) => {
                // Ramp out; the overdub ends (and the layers swap) once it's silent.
                t.state = State::Playing;
                t.od_ending = true;
                t.od_g.set(0.0, XFADE / 4.0, self.rate);
            }
            (Action::PlayStop, State::Playing) => {
                t.state = State::Stopped;
                t.gain.set(0.0, 0.005, self.rate);
            }
            (Action::PlayStop, State::Stopped) => {
                t.state = State::Playing;
                if sync == Sync::Free {
                    t.pos = if self.params.tracks[track].reverse {
                        (t.len - 1) as f64
                    } else {
                        0.0
                    };
                }
                t.gain.set(1.0, 0.005, self.rate);
            }
            (Action::PlayStop, State::Overdub) => {
                // End the overdub (ramping out) and stop.
                t.state = State::Stopped;
                t.od_ending = true;
                t.od_g.set(0.0, XFADE / 4.0, self.rate);
                t.gain.set(0.0, 0.005, self.rate);
            }
            (Action::Undo, State::Playing | State::Stopped) if t.alt && !t.copying && !t.od_ending => {
                t.cur = 1 - t.cur;
            }
            (Action::Clear, State::Playing | State::Overdub) if t.gain.v > 1e-4 => {
                // Fade out first; it empties once it's silent (in `tick`).
                t.state = State::Stopped;
                t.od_ending = false;
                t.clearing = true;
                t.gain.set(0.0, 0.005, self.rate);
            }
            (Action::Clear, _) => {
                let buf = t.buf.take();
                *t = Track {
                    gain: Smooth::new(0.0),
                    level: t.level,
                    pan: t.pan,
                    ..Default::default()
                };
                if self.tracks.iter().all(|t| t.len == 0) {
                    self.master = None;
                }
                return buf;
            }
            _ => {}
        }
        None
    }

    /// One sample: record from `synth` (the synth's mix, without the loops) or `input`, and return the
    /// loops' sound plus the monitored input.
    #[inline]
    pub fn tick(&mut self, synth: [f64; 2], input: [f64; 2], transport: &Transport) -> [f64; 2] {
        let mut out = [input[0] * self.params.monitor, input[1] * self.params.monitor];
        let on_bar = transport.on_bar();
        let latency = self.params.latency;
        let xf = self.xf;
        for (k, t) in self.tracks.iter_mut().enumerate() {
            let tp = self.params.tracks[k];
            let src = if tp.input { input } else { synth };
            let src = [src[0] as f32, src[1] as f32];
            let lat = if tp.input { latency } else { 0 };
            if t.clearing && t.gain.v < 1e-5 {
                if let Some(b) = t.buf.take() {
                    self.freed.push(b);
                }
                *t = Track {
                    gain: Smooth::new(0.0),
                    level: t.level,
                    pan: t.pan,
                    ..Default::default()
                };
                continue;
            }
            let Some(buf) = t.buf.clone() else { continue };
            match t.state {
                State::Empty => continue,
                State::Armed if on_bar => t.state = State::Recording,
                State::Armed => continue,
                _ => {}
            }
            if matches!(t.state, State::Recording | State::Closing) {
                // A first take: write, moved earlier by the input's latency.
                if t.rec_n >= lat && t.rec_n - lat < buf.frames() {
                    buf.set(t.cur, t.rec_n - lat, src);
                }
                t.rec_n += 1;
                let full = t.rec_n >= buf.frames();
                // Record on past the end for the seam's crossfade.
                let done = t.state == State::Closing && t.rec_n >= t.target + lat + xf;
                if t.state == State::Recording && full {
                    t.target = buf.frames().saturating_sub(lat).max(1);
                    t.state = State::Closing;
                }
                if done || (t.state == State::Closing && full) {
                    t.len = t.target.max(1);
                    let past = (t.rec_n - lat.min(t.rec_n)).saturating_sub(t.len);
                    seam(&buf, t.cur, t.len, past, xf);
                    // Carry on from now: the loop's start was when recording began.
                    t.pos = (t.rec_n % t.len) as f64;
                    t.state = State::Playing;
                    t.gain.jump(1.0);
                    if self.master.is_none() {
                        self.master = Some(t.len);
                    }
                }
                continue;
            }
            if t.len == 0 {
                continue;
            }
            // Fill in the rest of an overdub that ended early.
            if t.copying {
                for _ in 0..COPY_PER_SAMPLE {
                    if t.od_count >= t.len {
                        break;
                    }
                    let i = t.span_at(t.od_count);
                    buf.set(1 - t.cur, i, buf.get(t.cur, i));
                    t.od_count += 1;
                }
                if t.od_count >= t.len {
                    t.swap_in();
                }
            }
            let i = (t.pos as usize).min(t.len - 1);
            // Overdub: the old sound, faded by the decay, plus the new, into the other layer.
            if t.overdubbing() {
                let w = (i + t.len - lat % t.len) % t.len;
                let old = t.read(&buf, w);
                let d = tp.decay.clamp(0.0, 1.0) as f32;
                // The new sound and the fade of the old ramp in and out together.
                let g = t.od_g.step() as f32;
                let keep = 1.0 - g * (1.0 - d);
                buf.set(1 - t.cur, w, [old[0] * keep + src[0] * g, old[1] * keep + src[1] * g]);
                // The span grows as the overdub reaches new frames (at half speed, every other sample).
                if t.od_count < t.len && w == t.span_at(t.od_count) {
                    t.od_count += 1;
                }
                if t.od_ending && t.od_g.v < 1e-4 {
                    t.od_ending = false;
                    if t.od_count >= t.len {
                        t.swap_in();
                    } else {
                        t.copying = true;
                    }
                }
            }
            // Play, gliding between frames at half speed.
            let g = t.gain.step();
            let (lvl, pan) = (t.level.step(), t.pan.step());
            if g > 1e-6 {
                let j = (i + 1) % t.len;
                let f = (t.pos - t.pos.floor()) as f32;
                let (a, b) = (t.read(&buf, i), t.read(&buf, j));
                let s = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
                let (gl, gr) = crate::dsp::pan_gains(pan);
                // Unity at the centre.
                let k = g * lvl * std::f64::consts::SQRT_2;
                out[0] += s[0] as f64 * k * gl;
                out[1] += s[1] as f64 * k * gr;
            }
            // Move on (the loop keeps its place while stopped, so it comes back in time).
            let step = if tp.half { 0.5 } else { 1.0 };
            let len = t.len as f64;
            t.pos += if tp.reverse { -step } else { step };
            if t.pos >= len {
                t.pos -= len;
            } else if t.pos < 0.0 {
                t.pos += len;
            }
        }
        out
    }

    /// A buffer from a track that has finished clearing, to be freed off the audio thread.
    pub fn take_freed(&mut self) -> Option<Arc<LoopBuf>> {
        if self.tracks.iter().all(|t| t.len == 0 && t.buf.is_none()) {
            self.master = None;
        }
        self.freed.pop()
    }

    /// Hand back every buffer (the engine is being dropped or reset): none is freed on the audio thread.
    pub fn take_buffers(&mut self) -> impl Iterator<Item = Arc<LoopBuf>> + '_ {
        self.tracks.iter_mut().filter_map(|t| t.buf.take())
    }
}

/// Join a first take's end to its start: crossfade the sound recorded just past the end (`past`
/// frames of it) into the loop's first frames, so the end runs on into the start. Without enough
/// sound past the end (the buffer filled), fade both ends in and out instead.
fn seam(buf: &LoopBuf, layer: usize, len: usize, past: usize, xf: usize) {
    let n = xf.min(len / 4);
    if n == 0 {
        return;
    }
    if past >= n && len + n <= buf.frames() {
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let (a, b) = (buf.get(layer, i), buf.get(layer, len + i));
            buf.set(layer, i, [a[0] * t + b[0] * (1.0 - t), a[1] * t + b[1] * (1.0 - t)]);
        }
    } else {
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let a = buf.get(layer, i);
            buf.set(layer, i, [a[0] * t, a[1] * t]);
            let j = len - 1 - i;
            let b = buf.get(layer, j);
            buf.set(layer, j, [b[0] * t, b[1] * t]);
        }
    }
}

/// `n` frames rounded to the nearest multiple of `m` (or, if shorter, the nearest of a half or a quarter
/// of it).
fn fit_to(n: usize, m: usize) -> usize {
    if n * 3 < m {
        (m / 4).max(1)
    } else if n * 4 < m * 3 {
        (m / 2).max(1)
    } else {
        (((n as f64) / m as f64).round().max(1.0) as usize) * m
    }
}

/// A 32-bit float stereo WAV file of `frames`.
pub fn wav(frames: impl ExactSizeIterator<Item = [f32; 2]>, rate: u32) -> Vec<u8> {
    let n = frames.len();
    let data = (n * 8) as u32;
    let mut out = Vec::with_capacity(44 + n * 8);
    let mut put = |b: &[u8]| out.extend_from_slice(b);
    put(b"RIFF");
    put(&(36 + data).to_le_bytes());
    put(b"WAVEfmt ");
    put(&16u32.to_le_bytes());
    put(&3u16.to_le_bytes()); // IEEE float
    put(&2u16.to_le_bytes());
    put(&rate.to_le_bytes());
    put(&(rate * 8).to_le_bytes());
    put(&8u16.to_le_bytes());
    put(&32u16.to_le_bytes());
    put(b"data");
    put(&data.to_le_bytes());
    for [l, r] in frames {
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&r.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 1000.0;

    fn looper(sync: Sync) -> Looper {
        let mut l = Looper::new(RATE);
        let mut p = LooperParams {
            sync,
            ..Default::default()
        };
        for t in p.tracks.iter_mut() {
            t.level = 1.0;
        }
        l.set_params(&p);
        for t in l.tracks.iter_mut() {
            t.level.jump(1.0);
        }
        l
    }

    fn run(l: &mut Looper, tr: &mut Transport, n: usize, src: impl Fn(usize) -> f64) -> Vec<f64> {
        (0..n)
            .map(|k| {
                tr.tick();
                let s = src(k);
                l.tick([s, s], [0.0, 0.0], tr)[0]
            })
            .collect()
    }

    /// Close a first take: press, and run on through the seam's crossfade tail.
    fn close(l: &mut Looper, tr: &mut Transport, k: usize, v: f64) {
        l.action(k, Action::Record, tr);
        let n = l.xf + 1;
        run(l, tr, n, |_| v);
    }

    #[test]
    fn records_and_plays_a_loop() {
        let mut l = looper(Sync::Free);
        let mut tr = Transport::new(RATE);
        l.set_buffer(0, LoopBuf::new(5000));
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 100, |k| k as f64 / 100.0);
        l.action(0, Action::Record, &tr);
        let n = l.xf + 1;
        run(&mut l, &mut tr, n, |k| (100 + k) as f64 / 100.0);
        assert_eq!(l.status(0).state, State::Playing);
        assert_eq!(l.status(0).len, 100);
        // It plays back what it recorded (past the seam's crossfade), and records nothing more.
        let p0 = l.status(0).pos;
        let out = run(&mut l, &mut tr, 200, |_| 9.0);
        for (k, o) in out.iter().enumerate() {
            let idx = (p0 + k) % 100;
            if idx >= l.xf {
                assert!((o - idx as f64 / 100.0).abs() < 1e-3, "frame {k}: {o} vs {idx}");
            }
        }
    }

    #[test]
    fn the_seam_runs_on_without_a_jump() {
        let mut l = looper(Sync::Free);
        let mut tr = Transport::new(RATE);
        l.set_buffer(0, LoopBuf::new(5000));
        // A sine whose period doesn't fit the loop: cut plainly, the seam would jump.
        let sine = |k: usize| (k as f64 * 0.11).sin() * 0.5;
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 300, sine);
        l.action(0, Action::Record, &tr);
        let n = l.xf + 1;
        run(&mut l, &mut tr, n, |k| sine(300 + k));
        let buf = l.tracks[0].buf.clone().unwrap();
        let len = l.status(0).len;
        let step = |i: usize| (buf.get(0, (i + 1) % len)[0] - buf.get(0, i)[0]).abs();
        let biggest = (0..len - 1).map(step).fold(0.0f32, f32::max);
        assert!(step(len - 1) <= biggest * 1.2, "seam {} vs {}", step(len - 1), biggest);
    }

    #[test]
    fn later_loops_fit_the_master_length() {
        assert_eq!(fit_to(1900, 1000), 2000);
        assert_eq!(fit_to(1100, 1000), 1000);
        assert_eq!(fit_to(480, 1000), 500);
        assert_eq!(fit_to(200, 1000), 250);
        let mut l = looper(Sync::Master);
        let mut tr = Transport::new(RATE);
        for k in 0..2 {
            l.set_buffer(k, LoopBuf::new(10000));
        }
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 1000, |_| 0.1);
        close(&mut l, &mut tr, 0, 0.1);
        l.action(1, Action::Record, &tr);
        run(&mut l, &mut tr, 1800, |_| 0.2);
        l.action(1, Action::Record, &tr);
        run(&mut l, &mut tr, 300, |_| 0.2);
        assert_eq!(
            l.status(1).len,
            2000,
            "rounded up to two master lengths, recording on to get there"
        );
    }

    #[test]
    fn bars_sync_waits_for_the_bar() {
        let mut l = looper(Sync::Bars);
        let mut tr = Transport::new(RATE);
        tr.bpm = 240.0; // a bar is 1000 samples
        tr.start();
        l.set_buffer(0, LoopBuf::new(10000));
        run(&mut l, &mut tr, 300, |_| 0.0);
        l.action(0, Action::Record, &tr);
        assert_eq!(l.status(0).state, State::Armed);
        run(&mut l, &mut tr, 710, |_| 0.5);
        assert_eq!(l.status(0).state, State::Recording, "started on the bar");
        run(&mut l, &mut tr, 1200, |_| 0.5);
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 900, |_| 0.5);
        assert_eq!(l.status(0).state, State::Playing);
        assert_eq!(l.status(0).len, 2000, "two whole bars");
    }

    #[test]
    fn overdub_layers_decay_and_undo() {
        let mut l = looper(Sync::Free);
        let mut tr = Transport::new(RATE);
        l.set_buffer(0, LoopBuf::new(5000));
        let mut p = l.params;
        p.tracks[0].decay = 0.5;
        l.set_params(&p);
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 100, |_| 0.4);
        close(&mut l, &mut tr, 0, 0.4);
        // Overdub one whole pass of 0.2 over 0.4 at decay 0.5: 0.4 · 0.5 + 0.2 = 0.4.
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 100, |_| 0.2);
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 40, |_| 0.2);
        let before_undo = l.status(0);
        assert!(before_undo.can_undo);
        let buf = l.tracks[0].buf.clone().unwrap();
        let cur = l.status(0).layer;
        assert!((buf.get(cur, 50)[0] - 0.4).abs() < 1e-6);
        // Half an overdub of 0.3, then stop: the rest is filled in from the old layer.
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 50, |_| 0.3);
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 60, |_| 0.3);
        assert!(!l.tracks[0].copying, "filled in within 60 samples");
        let cur2 = l.status(0).layer;
        let changed = (0..100).filter(|&i| (buf.get(cur2, i)[0] - 0.5).abs() < 1e-3).count();
        let kept = (0..100).filter(|&i| (buf.get(cur2, i)[0] - 0.4).abs() < 1e-3).count();
        // Half overdubbed (0.4 · 0.5 + 0.3), half kept, with the ramps in and out between.
        assert!(changed >= 35 && kept >= 35 && changed + kept >= 75, "{changed} {kept}");
        // Undo brings back the loop before that overdub, and redo the overdub again.
        l.action(0, Action::Undo, &tr);
        assert_eq!(l.status(0).layer, cur);
        l.action(0, Action::Undo, &tr);
        assert_eq!(l.status(0).layer, cur2);
    }

    #[test]
    fn clearing_hands_the_buffer_back() {
        let mut l = looper(Sync::Master);
        let tr = Transport::new(RATE);
        l.set_buffer(0, LoopBuf::new(10));
        assert!(l.action(0, Action::Clear, &tr).is_some());
        assert_eq!(l.status(0).state, State::Empty);
    }

    #[test]
    fn clearing_while_playing_fades_out_first() {
        let mut l = looper(Sync::Free);
        let mut tr = Transport::new(RATE);
        l.set_buffer(0, LoopBuf::new(5000));
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 100, |_| 0.5);
        close(&mut l, &mut tr, 0, 0.5);
        assert!(l.action(0, Action::Clear, &tr).is_none(), "not at once");
        let out = run(&mut l, &mut tr, 60, |_| 0.0);
        assert!(
            out[0] > 0.3 && out.windows(2).all(|w| w[1] <= w[0] + 1e-9),
            "a fade, not a cut"
        );
        assert_eq!(l.status(0).state, State::Empty);
        assert!(l.take_freed().is_some());
        assert_eq!(l.master_len(), None);
    }

    #[test]
    fn half_speed_and_reverse() {
        let mut l = looper(Sync::Free);
        let mut tr = Transport::new(RATE);
        l.set_buffer(0, LoopBuf::new(5000));
        l.action(0, Action::Record, &tr);
        run(&mut l, &mut tr, 100, |k| k as f64);
        close(&mut l, &mut tr, 0, 0.0);
        let mut p = l.params;
        p.tracks[0].half = true;
        l.set_params(&p);
        let a = l.status(0).pos;
        run(&mut l, &mut tr, 20, |_| 0.0);
        assert_eq!(l.status(0).pos, a + 10, "half speed: half the frames");
        p.tracks[0].reverse = true;
        p.tracks[0].half = false;
        l.set_params(&p);
        let a = l.status(0).pos;
        run(&mut l, &mut tr, 5, |_| 0.0);
        assert_eq!(l.status(0).pos, a - 5);
    }

    #[test]
    fn writes_a_wav() {
        let w = wav([[0.5f32, -0.5], [0.0, 1.0]].into_iter(), 48000);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(w.len(), 44 + 16);
        assert_eq!(f32::from_le_bytes(w[44..48].try_into().unwrap()), 0.5);
    }
}
