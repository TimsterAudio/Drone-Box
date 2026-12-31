//! Sound out (and in) through cpal: WASAPI (and ASIO, in builds with the `asio` feature) on Windows,
//! CoreAudio on macOS, ALSA (and PipeWire or JACK through it) on Linux.
//!
//! The engine lives inside the output callback. The panel talks to it only through lock-free queues:
//! commands in ([`Cmd`]), and out come things to drop ([`Garbage`]: old reverbs, patterns and loop
//! buffers, so the audio thread never frees memory), the output for the Monitor, and shared state
//! ([`Shared`]: levels, what the sequencer and the loops are doing).
//!
//! An audio input, when one is chosen, runs its own stream; its callback pushes frames into a ring that
//! the output callback reads one frame per frame, for the looper.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, FromSample, HostId, SampleFormat, SizedSample, StreamConfig};
use drone_core::dsp::convolver::Convolver;
use drone_core::expr::ExprVals;
use drone_core::keys::MAX_VOICES;
use drone_core::looper::{self, LoopBuf, LooperParams, TRACKS};
use drone_core::seq::SeqData;
use drone_core::{Engine, Params};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{mpsc, Arc};

/// What the panel can tell the engine. `Params` is large, but boxing it would mean freeing memory on the
/// audio thread; the queue's 256 slots of it cost about 140 KB.
#[allow(clippy::large_enum_variant)]
pub enum Cmd {
    /// New settings; `true` when a patch was just loaded.
    Params(Params, bool),
    Play,
    Stop,
    Solo(u8),
    Reverb(Box<Convolver>),
    /// Keys: start (or re-press) a note.
    KeyOn {
        id: u32,
        hz: f64,
        p: f64,
    },
    /// Keys: slide a held note (a new pitch, if it moved) and change its pressure.
    KeyMove {
        id: u32,
        hz: Option<f64>,
        p: f64,
    },
    KeyOff(u32),
    KeysAllOff,
    /// The expression plates' offsets.
    Expr(ExprVals),
    /// The sequencer's patterns and tempo (as compiled from the patch).
    Seq(Box<SeqData>),
    SeqPlay,
    SeqStop,
    SeqQueue(usize),
    /// A hand is on this control (a parameter index): its lane stands back.
    SeqHold(usize),
    LoopBuffer(usize, Arc<LoopBuf>),
    LoopAction(usize, looper::Action),
    LoopParams(LooperParams),
}

/// What the audio thread hands back to be freed.
pub enum Garbage {
    Reverb(#[allow(dead_code)] Box<Convolver>),
    Seq(#[allow(dead_code)] Box<SeqData>),
    Loop(#[allow(dead_code)] Arc<LoopBuf>),
}

/// A looper track, as the panel sees it.
#[derive(Default)]
pub struct TrackShared {
    pub state: AtomicU32,
    pub len: AtomicU64,
    pub pos: AtomicU64,
    pub layer: AtomicU32,
    pub recorded: AtomicU64,
    pub can_undo: AtomicBool,
}

impl TrackShared {
    pub fn get(&self) -> looper::Status {
        looper::Status {
            state: looper::State::from_code(self.state.load(Relaxed) as u8),
            len: self.len.load(Relaxed) as usize,
            pos: self.pos.load(Relaxed) as usize,
            layer: self.layer.load(Relaxed) as usize,
            recorded: self.recorded.load(Relaxed) as usize,
            can_undo: self.can_undo.load(Relaxed),
        }
    }
}

/// State the audio thread shares with the panel.
pub struct Shared {
    /// The drone plays or is fading out.
    pub sounding: AtomicBool,
    /// The drone or the Keys are sounding.
    pub busy: AtomicBool,
    /// The Keys notes that have a voice (0: none).
    key_voices: [AtomicU32; MAX_VOICES],
    peak: [AtomicU32; 2],
    pub callbacks: AtomicU64,
    /// The sequencer: playing, the pattern, the position in it (beats, as f64 bits), the pattern queued
    /// next (or none: u32::MAX).
    pub seq_playing: AtomicBool,
    pub seq_pattern: AtomicU32,
    pub seq_pos: AtomicU64,
    pub seq_queued: AtomicU32,
    /// What the lanes hold, by parameter index (f64 bits; NaN: nothing).
    pub lanes: Box<[AtomicU64]>,
    pub tracks: [TrackShared; TRACKS],
    /// The audio input's peak since the panel last looked, and its delay and the output's (from the
    /// streams' timestamps, in microseconds).
    in_peak: AtomicU32,
    pub in_delay_us: AtomicU64,
    pub out_delay_us: AtomicU64,
    /// Frames waiting in the input ring.
    pub in_fill: AtomicU32,
}

impl Shared {
    fn new() -> Shared {
        Shared {
            sounding: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            key_voices: Default::default(),
            peak: Default::default(),
            callbacks: AtomicU64::new(0),
            seq_playing: AtomicBool::new(false),
            seq_pattern: AtomicU32::new(0),
            seq_pos: AtomicU64::new(0),
            seq_queued: AtomicU32::new(u32::MAX),
            lanes: (0..drone_core::params::count())
                .map(|_| AtomicU64::new(f64::NAN.to_bits()))
                .collect(),
            tracks: Default::default(),
            in_peak: AtomicU32::new(0),
            in_delay_us: AtomicU64::new(0),
            out_delay_us: AtomicU64::new(0),
            in_fill: AtomicU32::new(0),
        }
    }

    /// The sequencer's state: playing, pattern, position (beats), queued pattern.
    pub fn seq(&self) -> (bool, usize, f64, Option<usize>) {
        let q = self.seq_queued.load(Relaxed);
        (
            self.seq_playing.load(Relaxed),
            self.seq_pattern.load(Relaxed) as usize,
            f64::from_bits(self.seq_pos.load(Relaxed)),
            (q != u32::MAX).then_some(q as usize),
        )
    }

    /// The input's highest peak since the last call.
    pub fn take_in_peak(&self) -> f32 {
        f32::from_bits(self.in_peak.swap(0, Relaxed))
    }
}

impl Shared {
    /// The highest peak per channel since the last call.
    pub fn take_peaks(&self) -> [f32; 2] {
        [0, 1].map(|c| f32::from_bits(self.peak[c].swap(0, Relaxed)))
    }

    /// The ids of the Keys notes that have a voice.
    pub fn key_voices(&self) -> [u32; MAX_VOICES] {
        [0, 1, 2, 3].map(|i| self.key_voices[i].load(Relaxed))
    }

    fn raise_peak(&self, c: usize, v: f32) {
        let cur = f32::from_bits(self.peak[c].load(Relaxed));
        if v > cur {
            self.peak[c].store(v.to_bits(), Relaxed);
        }
    }
}

/// What to open. `None` means the system default.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Request {
    pub backend: Option<String>,
    pub device: Option<String>,
    pub sample_rate: Option<u32>,
    pub buffer: Option<u32>,
    /// The audio input for the looper (a device id), or none.
    pub input: Option<String>,
}

pub struct DeviceInfo {
    pub id: String,
    pub label: String,
}

pub fn backends() -> Vec<String> {
    cpal::available_hosts()
        .into_iter()
        .map(|h| h.name().to_string())
        .collect()
}

fn host(name: Option<&str>) -> Result<cpal::Host, String> {
    match name {
        Some(n) => {
            let id = HostId::from_str(n).map_err(|_| format!("Unknown audio system \"{n}\""))?;
            cpal::host_from_id(id).map_err(|e| format!("{n} isn't available: {e}"))
        }
        None => Ok(cpal::default_host()),
    }
}

fn device_name(d: &cpal::Device) -> String {
    d.description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "Unnamed device".into())
}

pub fn outputs(backend: Option<&str>) -> Vec<DeviceInfo> {
    devices(backend, true)
}

pub fn inputs(backend: Option<&str>) -> Vec<DeviceInfo> {
    devices(backend, false)
}

fn devices(backend: Option<&str>, output: bool) -> Vec<DeviceInfo> {
    let Ok(host) = host(backend) else { return Vec::new() };
    let Ok(all) = host.devices() else { return Vec::new() };
    all.filter(|d| {
        if output {
            d.supports_output()
        } else {
            d.supports_input()
        }
    })
    .filter_map(|d| {
        let id = d.id().ok()?;
        Some(DeviceInfo {
            id: id.to_string(),
            label: device_name(&d),
        })
    })
    .collect()
}

/// An open output. Dropping it closes the device.
pub struct Running {
    pub cmds: rtrb::Producer<Cmd>,
    pub garbage: rtrb::Consumer<Garbage>,
    pub scope: rtrb::Consumer<f32>,
    pub shared: Arc<Shared>,
    pub rate: f64,
    pub desc: String,
    /// The input, if one is open (or why it isn't).
    pub input: Result<Option<String>, String>,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Running {
    pub fn send(&mut self, c: Cmd) {
        let _ = self.cmds.push(c);
    }

    /// Drop what the audio thread has finished with.
    pub fn collect_garbage(&mut self) {
        while self.garbage.pop().is_ok() {}
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Open the output and start the engine (silent until Play), with these settings and reverb.
pub fn start(req: &Request, params: Params, reverb_decay: f64) -> Result<Running, String> {
    // Some hosts' streams can't move between threads, so a dedicated thread owns the stream until the
    // returned handle is dropped.
    let req = req.clone();
    let (cmd_tx, cmd_rx) = rtrb::RingBuffer::<Cmd>::new(256);
    let (garbage_tx, garbage_rx) = rtrb::RingBuffer::<Garbage>::new(64);
    let (scope_tx, scope_rx) = rtrb::RingBuffer::<f32>::new(1 << 16);
    let shared = Arc::new(Shared::new());
    let sh = shared.clone();
    type Ready = Result<(f64, String, Result<Option<String>, String>), String>;
    let (ready_tx, ready_rx) = mpsc::channel::<Ready>();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("drone-box-audio".into())
        .spawn(
            move || match open(&req, params, reverb_decay, cmd_rx, garbage_tx, scope_tx, sh) {
                Ok((streams, rate, desc, input)) => {
                    let _ = ready_tx.send(Ok((rate, desc, input)));
                    let _ = stop_rx.recv();
                    drop(streams);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            },
        )
        .map_err(|e| e.to_string())?;
    let (rate, desc, input) = ready_rx
        .recv()
        .map_err(|_| "The audio thread stopped unexpectedly".to_string())??;
    Ok(Running {
        cmds: cmd_tx,
        garbage: garbage_rx,
        scope: scope_rx,
        shared,
        rate,
        desc,
        input,
        stop: Some(stop_tx),
        thread: Some(thread),
    })
}

macro_rules! with_sample_type {
    ($fmt:expr, $T:ident => $body:expr) => {
        match $fmt {
            SampleFormat::F32 => {
                type $T = f32;
                $body
            }
            SampleFormat::F64 => {
                type $T = f64;
                $body
            }
            SampleFormat::I16 => {
                type $T = i16;
                $body
            }
            SampleFormat::I32 => {
                type $T = i32;
                $body
            }
            SampleFormat::U16 => {
                type $T = u16;
                $body
            }
            SampleFormat::U8 => {
                type $T = u8;
                $body
            }
            other => Err(format!("Sample format {other} isn't supported")),
        }
    };
}

/// A reverb for a decay, built off the audio thread.
pub fn build_reverb(decay: f64, rate: f64, seed: u64) -> Box<Convolver> {
    let mut rng = drone_core::dsp::rng::Rng::new(seed);
    let ir = drone_core::dsp::convolver::impulse(decay, rate, move || rng.unit());
    Box::new(Convolver::new(&ir, rate))
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

/// The open streams, the rate, a description of the output, and the input's name (or why it's not open).
type Opened = (Vec<cpal::Stream>, f64, String, Result<Option<String>, String>);

#[allow(clippy::too_many_arguments)]
fn open(
    req: &Request,
    params: Params,
    reverb_decay: f64,
    cmds: rtrb::Consumer<Cmd>,
    garbage: rtrb::Producer<Garbage>,
    scope: rtrb::Producer<f32>,
    shared: Arc<Shared>,
) -> Result<Opened, String> {
    let host = host(req.backend.as_deref())?;
    let dev = match req.device.as_deref() {
        Some(id) => {
            let parsed = cpal::DeviceId::from_str(id).map_err(|e| e.to_string())?;
            host.device_by_id(&parsed)
                .ok_or_else(|| "The chosen output isn't connected any more".to_string())?
        }
        None => host
            .default_output_device()
            .ok_or_else(|| "No default output device".to_string())?,
    };
    let default = dev.default_output_config().map_err(|e| e.to_string())?;
    let supported = match req.sample_rate {
        Some(rate) if rate != default.sample_rate() => dev
            .supported_output_configs()
            .map_err(|e| e.to_string())?
            .filter(|r| r.channels() == default.channels() && r.sample_format() == default.sample_format())
            .find_map(|r| r.try_with_sample_rate(rate))
            .ok_or_else(|| format!("{} can't run at {rate} Hz", device_name(&dev)))?,
        _ => default,
    };
    let mut cfg: StreamConfig = supported.config();
    if let Some(n) = req.buffer {
        cfg.buffer_size = BufferSize::Fixed(n);
    }
    let rate = cfg.sample_rate as f64;
    let mut engine = Engine::new(rate, seed());
    engine.set_reverb(build_reverb(reverb_decay, rate, seed()));
    engine.set_params(&params, true);
    let channels = cfg.channels as usize;

    // The input first, so the output callback has its ring.
    let (in_tx, in_rx) = rtrb::RingBuffer::<[f32; 2]>::new((rate as usize).max(4096));
    let mut streams = Vec::new();
    let input = match req.input.as_deref() {
        None => Ok(None),
        Some(id) => match open_input(&host, id, cfg.sample_rate, req.buffer, in_tx, shared.clone()) {
            Ok((stream, name)) => {
                streams.push(stream);
                Ok(Some(name))
            }
            Err(e) => Err(e),
        },
    };

    let on_error = |e: cpal::Error| eprintln!("audio stream error: {e}");
    let stream = with_sample_type!(supported.sample_format(), T => {
        build::<T>(&dev, &cfg, channels, engine, cmds, garbage, scope, in_rx, shared.clone(), on_error)
    })?;
    stream.play().map_err(|e| e.to_string())?;
    for s in &streams {
        let _ = s.play();
    }
    streams.push(stream);
    let buffer = match cfg.buffer_size {
        BufferSize::Fixed(n) => format!(" · {n} samples"),
        _ => String::new(),
    };
    let desc = format!(
        "{} · {} · {} Hz{buffer}",
        host.id().name(),
        device_name(&dev),
        cfg.sample_rate
    );
    Ok((streams, rate, desc, input))
}

/// Open the input `id` at the output's sample rate, pushing stereo frames into `ring`.
fn open_input(
    host: &cpal::Host,
    id: &str,
    rate: u32,
    buffer: Option<u32>,
    ring: rtrb::Producer<[f32; 2]>,
    shared: Arc<Shared>,
) -> Result<(cpal::Stream, String), String> {
    let parsed = cpal::DeviceId::from_str(id).map_err(|e| e.to_string())?;
    let dev = host
        .device_by_id(&parsed)
        .ok_or_else(|| "The chosen input isn't connected any more".to_string())?;
    let name = device_name(&dev);
    let default = dev.default_input_config().map_err(|e| e.to_string())?;
    let supported = if default.sample_rate() == rate {
        default
    } else {
        dev.supported_input_configs()
            .map_err(|e| e.to_string())?
            .filter(|r| r.sample_format() == default.sample_format())
            .find_map(|r| r.try_with_sample_rate(rate))
            .ok_or_else(|| format!("{name} can't record at {rate} Hz, the output's rate"))?
    };
    let mut cfg: StreamConfig = supported.config();
    if let Some(n) = buffer {
        cfg.buffer_size = BufferSize::Fixed(n);
    }
    let channels = cfg.channels as usize;
    let stream = with_sample_type!(supported.sample_format(), T => {
        build_input::<T>(&dev, &cfg, channels, ring, shared)
    })?;
    Ok((stream, name))
}

fn build_input<T>(
    dev: &cpal::Device,
    cfg: &StreamConfig,
    channels: usize,
    mut ring: rtrb::Producer<[f32; 2]>,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    dev.build_input_stream(
        *cfg,
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let ts = info.timestamp();
            let delay = ts.callback.duration_since(ts.capture);
            shared.in_delay_us.store(delay.as_micros() as u64, Relaxed);
            let mut pk = 0.0f32;
            for frame in data.chunks(channels.max(1)) {
                let l = f32::from_sample_(frame[0]);
                let r = frame.get(1).map_or(l, |s| f32::from_sample_(*s));
                pk = pk.max(l.abs()).max(r.abs());
                // A full ring means the output has stopped reading: drop the frame.
                let _ = ring.push([l, r]);
            }
            let cur = f32::from_bits(shared.in_peak.load(Relaxed));
            if pk > cur {
                shared.in_peak.store(pk.to_bits(), Relaxed);
            }
        },
        |e| eprintln!("audio input error: {e}"),
        None,
    )
    .map_err(|e| format!("Couldn't open the input: {e}"))
}

/// Hand something back to be freed off the audio thread. (The queue has room: the panel empties it
/// every frame. If it ever were full, leaking is better than freeing here.)
fn give_back(garbage: &mut rtrb::Producer<Garbage>, g: Garbage) {
    if let Err(rtrb::PushError::Full(g)) = garbage.push(g) {
        std::mem::forget(g);
    }
}

#[allow(clippy::too_many_arguments)]
fn build<T>(
    dev: &cpal::Device,
    cfg: &StreamConfig,
    channels: usize,
    mut engine: Engine,
    mut cmds: rtrb::Consumer<Cmd>,
    mut garbage: rtrb::Producer<Garbage>,
    mut scope: rtrb::Producer<f32>,
    mut input: rtrb::Consumer<[f32; 2]>,
    shared: Arc<Shared>,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    dev.build_output_stream(
        *cfg,
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
            let ts = info.timestamp();
            shared
                .out_delay_us
                .store(ts.playback.duration_since(ts.callback).as_micros() as u64, Relaxed);
            while let Ok(cmd) = cmds.pop() {
                match cmd {
                    Cmd::Params(p, instant) => engine.set_params(&p, instant),
                    Cmd::Play => engine.play(),
                    Cmd::Stop => engine.stop(),
                    Cmd::Solo(m) => engine.set_solo(m),
                    Cmd::KeyOn { id, hz, p } => engine.key_on(id, hz, p),
                    Cmd::KeyMove { id, hz, p } => engine.key_move(id, hz, p),
                    Cmd::KeyOff(id) => engine.key_off(id),
                    Cmd::KeysAllOff => engine.keys_all_off(),
                    Cmd::Expr(e) => engine.set_expr(&e),
                    Cmd::Reverb(r) => {
                        if let Some(old) = engine.set_reverb(r) {
                            give_back(&mut garbage, Garbage::Reverb(old));
                        }
                    }
                    Cmd::Seq(d) => {
                        if let Some(old) = engine.seq_set(d) {
                            give_back(&mut garbage, Garbage::Seq(old));
                        }
                    }
                    Cmd::SeqPlay => engine.seq_play(),
                    Cmd::SeqStop => engine.seq_stop(),
                    Cmd::SeqQueue(p) => engine.seq_queue(p),
                    Cmd::SeqHold(i) => engine.seq_hold(i),
                    Cmd::LoopBuffer(t, b) => {
                        if let Some(old) = engine.loop_buffer(t, b) {
                            give_back(&mut garbage, Garbage::Loop(old));
                        }
                    }
                    Cmd::LoopAction(t, a) => {
                        if let Some(old) = engine.loop_action(t, a) {
                            give_back(&mut garbage, Garbage::Loop(old));
                        }
                    }
                    Cmd::LoopParams(p) => engine.loop_params(&p),
                }
            }
            // Keep the input ring short: if it has run ahead (a clock drifting between two devices),
            // skip to near its end.
            let frames = data.len() / channels.max(1);
            let waiting = input.slots();
            if waiting > frames * 3 + 2048 {
                for _ in 0..waiting - frames - 1024 {
                    let _ = input.pop();
                }
            }
            shared.in_fill.store(input.slots() as u32, Relaxed);
            let (mut pl, mut pr) = (0.0f32, 0.0f32);
            for frame in data.chunks_mut(channels.max(1)) {
                let [il, ir] = input.pop().unwrap_or([0.0, 0.0]);
                engine.set_input(il as f64, ir as f64);
                let (l, r) = engine.tick();
                let (l, r) = (l as f32, r as f32);
                pl = pl.max(l.abs());
                pr = pr.max(r.abs());
                match frame.len() {
                    1 => frame[0] = T::from_sample_((l + r) * 0.5),
                    _ => {
                        frame[0] = T::from_sample_(l);
                        frame[1] = T::from_sample_(r);
                        for s in frame[2..].iter_mut() {
                            *s = T::from_sample_(0.0);
                        }
                    }
                }
                if scope.slots() >= 2 {
                    let _ = scope.push(l);
                    let _ = scope.push(r);
                }
            }
            while let Some(b) = engine.loop_take_freed() {
                give_back(&mut garbage, Garbage::Loop(b));
            }
            shared.raise_peak(0, pl);
            shared.raise_peak(1, pr);
            shared.sounding.store(engine.sounding(), Relaxed);
            shared.busy.store(engine.busy(), Relaxed);
            for (slot, id) in shared.key_voices.iter().zip(engine.key_voices()) {
                slot.store(id.unwrap_or(0), Relaxed);
            }
            let (playing, pattern, pos, queued) = engine.seq_state();
            shared.seq_playing.store(playing, Relaxed);
            shared.seq_pattern.store(pattern as u32, Relaxed);
            shared.seq_pos.store(pos.to_bits(), Relaxed);
            shared.seq_queued.store(queued.map_or(u32::MAX, |q| q as u32), Relaxed);
            for (slot, v) in shared.lanes.iter().zip(engine.lane_values()) {
                slot.store(v.to_bits(), Relaxed);
            }
            for (k, t) in shared.tracks.iter().enumerate() {
                let st = engine.loop_status(k);
                t.state.store(st.state.code() as u32, Relaxed);
                t.len.store(st.len as u64, Relaxed);
                t.pos.store(st.pos as u64, Relaxed);
                t.layer.store(st.layer as u32, Relaxed);
                t.recorded.store(st.recorded as u64, Relaxed);
                t.can_undo.store(st.can_undo, Relaxed);
            }
            shared.callbacks.fetch_add(1, Relaxed);
        },
        on_error,
        None,
    )
    .map_err(|e| format!("Couldn't open the output: {e}"))
}
