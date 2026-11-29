//! Sound out through cpal: WASAPI (and ASIO, in builds with the `asio` feature) on Windows, ALSA (and
//! PipeWire or JACK through it) on Linux.
//!
//! The engine lives inside the output callback. The panel talks to it only through lock-free queues:
//! commands in ([`Cmd`]), and out come old reverbs to drop (so the audio thread never frees memory),
//! the output for the Monitor, and peak levels for the meters.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, FromSample, HostId, SampleFormat, SizedSample, StreamConfig};
use drone_core::dsp::convolver::Convolver;
use drone_core::expr::ExprVals;
use drone_core::keys::MAX_VOICES;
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
}

/// State the audio thread shares with the panel.
#[derive(Default)]
pub struct Shared {
    /// The drone plays or is fading out.
    pub sounding: AtomicBool,
    /// The drone or the Keys are sounding.
    pub busy: AtomicBool,
    /// The Keys notes that have a voice (0: none).
    key_voices: [AtomicU32; MAX_VOICES],
    peak: [AtomicU32; 2],
    pub callbacks: AtomicU64,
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
    let Ok(host) = host(backend) else { return Vec::new() };
    let Ok(all) = host.devices() else { return Vec::new() };
    all.filter(|d| d.supports_output())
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
    pub garbage: rtrb::Consumer<Box<Convolver>>,
    pub scope: rtrb::Consumer<f32>,
    pub shared: Arc<Shared>,
    pub rate: f64,
    pub desc: String,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Running {
    pub fn send(&mut self, c: Cmd) {
        let _ = self.cmds.push(c);
    }

    /// Drop the reverbs the audio thread has finished with.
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
    let (garbage_tx, garbage_rx) = rtrb::RingBuffer::<Box<Convolver>>::new(16);
    let (scope_tx, scope_rx) = rtrb::RingBuffer::<f32>::new(1 << 16);
    let shared = Arc::new(Shared::default());
    let sh = shared.clone();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(f64, String), String>>();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("drone-box-audio".into())
        .spawn(
            move || match open(&req, params, reverb_decay, cmd_rx, garbage_tx, scope_tx, sh) {
                Ok((stream, rate, desc)) => {
                    let _ = ready_tx.send(Ok((rate, desc)));
                    let _ = stop_rx.recv();
                    drop(stream);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            },
        )
        .map_err(|e| e.to_string())?;
    let (rate, desc) = ready_rx
        .recv()
        .map_err(|_| "The audio thread stopped unexpectedly".to_string())??;
    Ok(Running {
        cmds: cmd_tx,
        garbage: garbage_rx,
        scope: scope_rx,
        shared,
        rate,
        desc,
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

#[allow(clippy::too_many_arguments)]
fn open(
    req: &Request,
    params: Params,
    reverb_decay: f64,
    cmds: rtrb::Consumer<Cmd>,
    garbage: rtrb::Producer<Box<Convolver>>,
    scope: rtrb::Producer<f32>,
    shared: Arc<Shared>,
) -> Result<(cpal::Stream, f64, String), String> {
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
    let on_error = |e: cpal::Error| eprintln!("audio stream error: {e}");
    let stream = with_sample_type!(supported.sample_format(), T => {
        build::<T>(&dev, &cfg, channels, engine, cmds, garbage, scope, shared.clone(), on_error)
    })?;
    stream.play().map_err(|e| e.to_string())?;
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
    Ok((stream, rate, desc))
}

#[allow(clippy::too_many_arguments)]
fn build<T>(
    dev: &cpal::Device,
    cfg: &StreamConfig,
    channels: usize,
    mut engine: Engine,
    mut cmds: rtrb::Consumer<Cmd>,
    mut garbage: rtrb::Producer<Box<Convolver>>,
    mut scope: rtrb::Producer<f32>,
    shared: Arc<Shared>,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    dev.build_output_stream(
        *cfg,
        move |data: &mut [T], _| {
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
                            // Hand it back to be freed off this thread. (The queue has room: the panel
                            // empties it every frame and sends a reverb at most every 200 ms.)
                            if let Err(rtrb::PushError::Full(old)) = garbage.push(old) {
                                std::mem::forget(old);
                            }
                        }
                    }
                }
            }
            let (mut pl, mut pr) = (0.0f32, 0.0f32);
            for frame in data.chunks_mut(channels.max(1)) {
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
            shared.raise_peak(0, pl);
            shared.raise_peak(1, pr);
            shared.sounding.store(engine.sounding(), Relaxed);
            shared.busy.store(engine.busy(), Relaxed);
            for (slot, id) in shared.key_voices.iter().zip(engine.key_voices()) {
                slot.store(id.unwrap_or(0), Relaxed);
            }
            shared.callbacks.fetch_add(1, Relaxed);
        },
        on_error,
        None,
    )
    .map_err(|e| format!("Couldn't open the output: {e}"))
}
