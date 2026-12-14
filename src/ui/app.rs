//! The Drone Box panel: the browser version's Panel view, control for control, at its 1920 × 900
//! design size, scaled as a whole to fit the window.
//!
//! The panel owns the patch. Each frame it draws the controls (which change the patch), then sends the
//! engine whatever changed. It never touches the engine's insides (see `audio`).

use super::controls::*;
use super::monitor::Monitor;
use super::perf::{contacts, tab, Contact, Perf, Sink, Space};
use super::seqloop::{LoopSettings, NoteLog, SeqLoop};
use super::seqview::SeqView;
use super::theme::*;
use super::widgets::{self, lcd, lcd_combo, meter, stripe, text};
use super::{loopview, seqview};
use crate::audio::{self, Cmd, Running};
use drone_core::dsp::convolver::Convolver;
use drone_core::dsp::rng::Rng;
use drone_core::patch::{
    self, index_of, Patch, FILTER_TYPES, LFO_DIVS, LFO_DIV_DEFAULT_INDEX, LFO_SHAPES, LFO_TARGETS, NOISE_COLOURS,
    NOTE_NAMES, NUM_OSC, RATIOS, WAVES,
};
use drone_core::Params;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, CornerRadius, Key, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::mpsc;

pub const DESIGN: Vec2 = Vec2::new(1920.0, 900.0);
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const STORAGE_KEY: &str = "drone-box";

/// Panel shows the instrument; Play adds the Performance block (plates and Keys) under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum View {
    #[default]
    Panel,
    Play,
}

/// How the panel meets the window: fill its width and scroll up and down, or shrink to show it whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Fit {
    #[default]
    Width,
    Whole,
}

/// What's remembered between runs.
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The colour theme, unless `own_colours`.
    pub panel: PanelKind,
    /// The look (the shapes of the hardware), and whether it's in its own colours.
    pub look: Look,
    pub own_colours: bool,
    pub knobs: KnobStyle,
    pub audio: audio::Request,
    /// The patch on the panel, as patch JSON.
    pub current: Option<String>,
    /// Your saved patches: name → patch JSON.
    pub patches: BTreeMap<String, String>,
    /// The preset menu's selection: "f:Name" (factory), "u:Name" (yours) or "".
    pub selected: String,
    pub view: View,
    /// Added in 0.8.1: Fill width (scrolling) unless set to Whole.
    pub fit: Fit,
    /// The Play view's tabs: the controls row (LFOs to Reverb), the plates and the Keys.
    pub show_ctrl: bool,
    pub show_expr: bool,
    pub show_keys: bool,
    /// The plates and the Keys in their own windows, and whether those stay on top of other windows.
    pub pop_expr: bool,
    pub pop_keys: bool,
    pub pin_expr: bool,
    pub pin_keys: bool,
    /// Where the plates' and the Keys' own windows were last, and their size (in points).
    pub win_expr: Option<WinRect>,
    pub win_keys: Option<WinRect>,
    /// The Keys: two octaves rather than one, and a piano keyboard rather than strips.
    pub keys_two: bool,
    pub keys_piano: bool,
    /// The Play view's Sequencer and Looper sections.
    pub show_seq: bool,
    pub show_loop: bool,
    /// The looper's settings (loops themselves aren't saved: export them).
    pub looper: LoopSettings,
    /// The Effects window: open, and where it was last.
    pub show_fx: bool,
    pub win_fx: Option<WinRect>,
    /// The Sequencer and the Looper in their own windows: popped out, on top, and where they were last.
    pub pop_seq: bool,
    pub pop_loop: bool,
    pub pin_seq: bool,
    pub pin_loop: bool,
    pub win_seq: Option<WinRect>,
    pub win_loop: Option<WinRect>,
}

/// A window's place and size, remembered between runs. `x` and `y` are missing where the system
/// doesn't tell windows where they are (Wayland).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WinRect {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub w: f32,
    pub h: f32,
}

impl WinRect {
    /// A new window's builder, at the remembered place and size (or `size` for the first time). egui
    /// scales a builder's size and place by the panel's `zoom`, so they're divided by it here.
    pub fn apply(r: Option<WinRect>, b: egui::ViewportBuilder, size: Vec2, zoom: f32) -> egui::ViewportBuilder {
        let z = zoom.max(0.1);
        match r {
            Some(r) => {
                let b = b.with_inner_size(Vec2::new(r.w, r.h) / z);
                match (r.x, r.y) {
                    (Some(x), Some(y)) => b.with_position(Pos2::new(x, y) / z),
                    _ => b,
                }
            }
            None => b.with_inner_size(size),
        }
    }

    /// The window this viewport is in now, if it's showing normally (not minimized or full screen), in
    /// the window system's units, as a builder takes them. egui's points here are scaled by this
    /// window's own pixels-per-point (which includes the panel's zoom), so they're converted back with
    /// the scale this very input was measured in.
    pub fn current(ctx: &egui::Context) -> Option<WinRect> {
        ctx.input(|i| {
            let v = i.viewport();
            if v.minimized == Some(true) || v.fullscreen == Some(true) {
                return None;
            }
            let native = v.native_pixels_per_point.unwrap_or(1.0).max(0.1);
            let k = i.pixels_per_point / native;
            let inner = v.inner_rect?;
            let outer = v.outer_rect;
            // Whole units, so tiny rounding differences don't count as a move.
            Some(WinRect {
                x: outer.map(|o| (o.min.x * k).round()),
                y: outer.map(|o| (o.min.y * k).round()),
                w: (inner.width() * k).round(),
                h: (inner.height() * k).round(),
            })
        })
    }

    /// The place a window opens at, and the panel's zoom then: the remembered place, taken once when
    /// it opens. Both stay fixed while it's open, because egui moves a window whenever its builder
    /// changes: a builder that followed the zoom would put the window back where it opened each time the
    /// panel re-zoomed (another section popping out, the main window resizing).
    pub fn opening(snap: &mut Opening, saved: Option<WinRect>, zoom: f32) -> (Option<WinRect>, f32) {
        *snap.get_or_insert((saved, zoom))
    }
}

/// A window's opening place and the zoom then (see `WinRect::opening`); None while it's closed.
type Opening = Option<(Option<WinRect>, f32)>;

impl Default for Saved {
    fn default() -> Self {
        Saved {
            panel: PanelKind::default(),
            look: Look::default(),
            own_colours: false,
            knobs: KnobStyle::default(),
            audio: audio::Request::default(),
            current: None,
            patches: BTreeMap::new(),
            selected: String::new(),
            view: View::Panel,
            fit: Fit::Width,
            show_ctrl: true,
            show_expr: true,
            show_keys: true,
            pop_expr: false,
            pop_keys: false,
            pin_expr: true,
            pin_keys: true,
            win_expr: None,
            win_keys: None,
            keys_two: false,
            keys_piano: false,
            show_seq: false,
            show_loop: false,
            looper: LoopSettings::default(),
            show_fx: false,
            win_fx: None,
            pop_seq: false,
            pop_loop: false,
            pin_seq: false,
            pin_loop: false,
            win_seq: None,
            win_loop: None,
        }
    }
}

impl Saved {
    /// The panel's look in its colours.
    pub fn theme(&self) -> Theme {
        let colours = if self.own_colours { None } else { Some(self.panel) };
        Theme::look(self.look, colours, self.knobs)
    }
}

/// The sections that can have their own window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pop {
    Expr,
    Keys,
    Seq,
    Loop,
}

impl Pop {
    const ALL: [Pop; 4] = [Pop::Expr, Pop::Keys, Pop::Seq, Pop::Loop];
    fn title(self) -> &'static str {
        match self {
            Pop::Expr => "Expression",
            Pop::Keys => "Keys",
            Pop::Seq => "Sequencer",
            Pop::Loop => "Looper",
        }
    }
    /// The window's design size: the section with a margin.
    fn design(self) -> Vec2 {
        match self {
            Pop::Expr => Vec2::new(1852.0, 258.0),
            Pop::Keys => Vec2::new(1852.0, 310.0),
            Pop::Seq => Vec2::new(1852.0, seqview::HEIGHT + 40.0),
            Pop::Loop => Vec2::new(1852.0, loopview::HEIGHT + 40.0),
        }
    }
    /// Its place in `open_at` (2 is the Effects window).
    fn slot(self) -> usize {
        match self {
            Pop::Expr => 0,
            Pop::Keys => 1,
            Pop::Seq => 3,
            Pop::Loop => 4,
        }
    }
}

impl Saved {
    fn shown(&self, p: Pop) -> bool {
        match p {
            Pop::Expr => self.show_expr,
            Pop::Keys => self.show_keys,
            Pop::Seq => self.show_seq,
            Pop::Loop => self.show_loop,
        }
    }
    fn popped(&mut self, p: Pop) -> &mut bool {
        match p {
            Pop::Expr => &mut self.pop_expr,
            Pop::Keys => &mut self.pop_keys,
            Pop::Seq => &mut self.pop_seq,
            Pop::Loop => &mut self.pop_loop,
        }
    }
    fn pinned(&mut self, p: Pop) -> &mut bool {
        match p {
            Pop::Expr => &mut self.pin_expr,
            Pop::Keys => &mut self.pin_keys,
            Pop::Seq => &mut self.pin_seq,
            Pop::Loop => &mut self.pin_loop,
        }
    }
    fn win(&mut self, p: Pop) -> &mut Option<WinRect> {
        match p {
            Pop::Expr => &mut self.win_expr,
            Pop::Keys => &mut self.win_keys,
            Pop::Seq => &mut self.win_seq,
            Pop::Loop => &mut self.win_loop,
        }
    }
    /// Shown, in its own window. The Sequencer is only ever a window.
    fn out(&mut self, p: Pop) -> bool {
        self.shown(p) && (p == Pop::Seq || *self.popped(p))
    }
}

fn tab_width(cx: &Cx, label: &str) -> f32 {
    let (shown, f) = if cx.th.look.hifi() {
        (label.to_string(), font(F_HANKEN_SEMI, 11.5))
    } else {
        (label.to_uppercase(), font(F_LEGEND_BOLD, 10.5))
    };
    cx.ui.painter().layout_no_wrap(shown, f, Color32::WHITE).size().x + 20.0
}

/// Where the Play view's parts sit, in design coordinates.
struct Layout {
    /// The controls row (LFOs to Reverb) is shown.
    ctrl: bool,
    seq: Option<f32>,
    looper: Option<f32>,
    expr: Option<f32>,
    keys: Option<f32>,
    /// The bottom of the panel.
    height: f32,
    /// The Performance block's top edge (its tabs sit on it).
    perf: f32,
}

enum Modal {
    SaveAs(String),
    Delete(String),
}

pub struct DroneApp {
    s: Saved,
    patch: Patch,
    /// The patch as last loaded: double-click resets a control to its value here.
    loaded: Patch,
    factory: Vec<Patch>,
    solo: u8,
    playing: bool,
    audio: Option<Running>,
    audio_error: Option<String>,
    sent: Option<Params>,
    reverb_built: f64,
    reverb_due: Option<f64>,
    reverb_rx: mpsc::Receiver<Box<Convolver>>,
    reverb_tx: mpsc::Sender<Box<Convolver>>,
    touched: Option<(String, String, f64)>,
    notice: Option<(String, f64)>,
    monitor: Monitor,
    modal: Option<Modal>,
    show_audio: bool,
    /// How far the panel is scrolled down, in design units (while it's taller than the window).
    scroll: f32,
    backends: Vec<String>,
    devices: Vec<audio::DeviceInfo>,
    rng: Rng,
    perf: Perf,
    /// The sequencer's recording and the looper's buffers (the panel's side).
    sl: SeqLoop,
    seqv: SeqView,
    /// Audio inputs, for the Audio window.
    inputs: Vec<audio::DeviceInfo>,
    /// Keys notes played this frame, for recording.
    note_log: Vec<NoteLog>,
    /// Where each window opened this time (see `WinRect::opening`); None while it's closed.
    open_at: [Opening; 5],
    design: Vec2,
}

pub(crate) fn now() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

impl DroneApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        let s: Saved = cc
            .storage
            .and_then(|st| eframe::get_value(st, STORAGE_KEY))
            .unwrap_or_default();
        let factory = patch::factory();
        let patch = s
            .current
            .as_deref()
            .and_then(|j| Patch::from_json(j).ok())
            .unwrap_or_else(|| factory[0].clone());
        let (reverb_tx, reverb_rx) = mpsc::channel();
        let mut app = DroneApp {
            loaded: patch.clone(),
            patch,
            factory,
            solo: 0,
            playing: false,
            audio: None,
            audio_error: None,
            sent: None,
            reverb_built: 0.0,
            reverb_due: None,
            reverb_rx,
            reverb_tx,
            touched: None,
            notice: None,
            monitor: Monitor::default(),
            modal: None,
            show_audio: false,
            scroll: 0.0,
            backends: audio::backends(),
            devices: Vec::new(),
            rng: Rng::new(now().to_bits()),
            perf: Perf::default(),
            sl: SeqLoop::default(),
            seqv: SeqView::default(),
            inputs: Vec::new(),
            note_log: Vec::new(),
            open_at: [None; 5],
            design: DESIGN,
            s,
        };
        let root = format!(
            "Root {}{}",
            NOTE_NAMES[app.patch.root.note as usize % 12],
            app.patch.root.octave
        );
        app.touch(&root, &fmt_hz(app.patch.root_hz()));
        if let Some(path) = std::env::args_os().nth(1) {
            app.import_file(std::path::Path::new(&path));
        }
        app.start_audio();
        app
    }

    fn touch(&mut self, name: &str, value: &str) {
        self.touched = Some((name.to_string(), value.to_string(), now()));
        // While the sequencer plays, a control in your hand holds its lane (and records, with Rec on).
        if let Some(a) = self.audio.as_mut() {
            self.sl.touched(name, &mut self.patch, a, now());
        }
    }

    fn notify(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), now()));
    }

    // ------------------------------------------------------------ audio

    fn start_audio(&mut self) {
        self.audio = None;
        let params = Params::from_patch(&self.patch);
        match audio::start(&self.s.audio, params, self.patch.reverb.decay) {
            Ok(mut r) => {
                r.send(Cmd::Solo(self.solo));
                if self.playing {
                    r.send(Cmd::Play);
                }
                self.sent = Some(params);
                self.reverb_built = self.patch.reverb.decay;
                // A new engine: it needs the sequencer and the looper settings again (and its loops
                // are gone).
                self.sl.sync(&self.patch, &self.s.looper, &mut r, true);
                self.audio = Some(r);
                self.audio_error = None;
            }
            Err(e) => self.audio_error = Some(e),
        }
    }

    fn send(&mut self, c: Cmd) {
        if let Some(a) = self.audio.as_mut() {
            a.send(c);
        }
    }

    fn toggle_play(&mut self) {
        self.playing = !self.playing;
        let c = if self.playing { Cmd::Play } else { Cmd::Stop };
        self.send(c);
        // The sequencer records it too (and stands its own Play / Stop lane back).
        if let (Some(a), Some(i)) = (self.audio.as_mut(), drone_core::params::by_id("drone.play")) {
            let v = if self.playing { 1.0 } else { 0.0 };
            self.sl.touch_param(i, v, &mut self.patch, a, now());
        }
        if self.audio.is_none() && self.playing {
            self.notify("No audio output: open Audio > Setup to choose one.");
        }
    }

    /// Send the engine what changed, and rebuild the reverb when its decay has settled.
    fn sync_engine(&mut self) {
        let p = Params::from_patch(&self.patch);
        if self.sent != Some(p) {
            self.sent = Some(p);
            self.send(Cmd::Params(p, false));
        }
        let decay = self.patch.reverb.decay;
        let t = now();
        if decay != self.reverb_built {
            match self.reverb_due {
                Some(due) if t >= due => {
                    self.reverb_due = None;
                    self.reverb_built = decay;
                    if let Some(a) = &self.audio {
                        let (rate, tx, seed) = (a.rate, self.reverb_tx.clone(), (self.rng.unit() * 1e15) as u64);
                        std::thread::spawn(move || {
                            let _ = tx.send(audio::build_reverb(decay, rate, seed));
                        });
                    }
                }
                None => self.reverb_due = Some(t + 0.2),
                _ => {}
            }
        }
        while let Ok(r) = self.reverb_rx.try_recv() {
            self.send(Cmd::Reverb(r));
        }
        if let Some(a) = self.audio.as_mut() {
            self.sl.sync(&self.patch, &self.s.looper, a, false);
        }
        if let Some(a) = self.audio.as_mut() {
            a.collect_garbage();
        }
    }

    // ------------------------------------------------------------ patches

    fn load_patch(&mut self, p: Patch, selected: String) {
        self.patch = p.clone();
        self.loaded = p;
        self.s.selected = selected;
        self.solo = 0; // Solo isn't saved, and clears when a patch loads
                       // Let go of every note and plate: they belong to the old patch.
        self.perf.keys.reset();
        self.perf.expr.reset();
        self.send(Cmd::KeysAllOff);
        let params = Params::from_patch(&self.patch);
        self.sent = Some(params);
        self.send(Cmd::Solo(0));
        self.send(Cmd::Params(params, true));
        let name = self.patch.name.clone();
        self.touch("Patch", &name);
    }

    fn preset_items(&self) -> (Vec<String>, Vec<String>) {
        let mut ids = Vec::new();
        let mut items = Vec::new();
        for p in &self.factory {
            ids.push(format!("f:{}", p.name));
            items.push(p.name.clone());
        }
        for name in self.s.patches.keys() {
            ids.push(format!("u:{name}"));
            items.push(format!("★ {name}"));
        }
        (items, ids)
    }

    fn pick_preset(&mut self, id: &str) {
        if let Some(name) = id.strip_prefix("f:") {
            if let Some(p) = self.factory.iter().find(|p| p.name == name).cloned() {
                self.load_patch(p, id.to_string());
            }
        } else if let Some(name) = id.strip_prefix("u:") {
            if let Some(p) = self.s.patches.get(name).and_then(|j| Patch::from_json(j).ok()) {
                self.load_patch(p, id.to_string());
            }
        }
    }

    fn export(&mut self) {
        let file = self
            .patch
            .name
            .chars()
            .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
            .collect::<String>();
        let file = file.split_whitespace().collect::<Vec<_>>().join("-");
        let file = if file.is_empty() { "patch".to_string() } else { file };
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{file}.dronebox.json"))
            .add_filter("Drone Box patch", &["json"])
            .save_file()
        {
            match std::fs::write(&path, self.patch.to_json()) {
                Ok(()) => self.notify(format!("Exported {}", path.display())),
                Err(e) => self.notify(format!("Couldn't export: {e}")),
            }
        }
    }

    /// Write every loop to a WAV file (32-bit float, at the output's rate) in a folder you choose.
    fn export_loops(&mut self) {
        let Some(a) = self.audio.as_ref() else { return };
        let rate = a.rate as u32;
        let loops: Vec<(
            usize,
            std::sync::Arc<drone_core::looper::LoopBuf>,
            drone_core::looper::Status,
        )> = (0..drone_core::looper::TRACKS)
            .filter_map(|k| {
                let st = a.shared.tracks[k].get();
                let buf = self.sl.bufs[k].clone()?;
                (st.len > 0).then_some((k, buf, st))
            })
            .collect();
        if loops.is_empty() {
            self.notify("No loops to export yet.");
            return;
        }
        let Some(dir) = rfd::FileDialog::new()
            .set_title("Export loops to a folder")
            .pick_folder()
        else {
            return;
        };
        let mut written = 0;
        for (k, buf, st) in loops {
            let bytes = drone_core::looper::wav((0..st.len).map(|i| buf.get(st.layer, i)), rate);
            let path = dir.join(format!("Drone Box loop {}.wav", k + 1));
            match std::fs::write(&path, bytes) {
                Ok(()) => written += 1,
                Err(e) => {
                    self.notify(format!("Couldn't write {}: {e}", path.display()));
                    return;
                }
            }
        }
        self.notify(format!(
            "Exported {written} loop{} to {}",
            if written == 1 { "" } else { "s" },
            dir.display()
        ));
    }

    fn import(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Drone Box patch", &["json"])
            .pick_file()
        {
            self.import_file(&path);
        }
    }

    fn import_file(&mut self, path: &std::path::Path) {
        match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| Patch::from_json(&t))
        {
            Ok(p) => self.load_patch(p, String::new()),
            Err(e) => self.notify(e),
        }
    }

    fn random(&mut self) {
        let mut rng = self.rng;
        let p = patch::random(&self.patch, || rng.unit());
        self.rng = rng;
        self.load_patch(p, String::new());
    }

    // ------------------------------------------------------------ frame

    /// The wheel (over the panel, not over a window or menu on top of it), Page Up / Page Down,
    /// Home and End scroll the panel when it's taller than the window.
    fn scroll_input(&mut self, ui: &Ui, screen: Rect, over: f32) {
        if over <= 0.0 {
            self.scroll = 0.0;
            return;
        }
        let ctx = ui.ctx();
        let over_panel = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| ctx.layer_id_at(p) == Some(ui.layer_id()));
        let mut d = 0.0;
        if over_panel {
            d -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        if self.modal.is_none() && !ctx.egui_wants_keyboard_input() {
            let page = screen.height() * 0.85;
            ui.input(|i| {
                if i.key_pressed(Key::PageDown) {
                    d += page;
                }
                if i.key_pressed(Key::PageUp) {
                    d -= page;
                }
                if i.key_pressed(Key::Home) {
                    d = -f32::INFINITY;
                }
                if i.key_pressed(Key::End) {
                    d = f32::INFINITY;
                }
            });
        }
        let to = (self.scroll + d).clamp(0.0, over);
        if to != self.scroll {
            self.scroll = to;
            ctx.request_repaint();
        }
    }

    /// A thin scrollbar down the window's right edge, in the panel's margin: drag the thumb, or click
    /// the track to jump there.
    fn scrollbar(&mut self, ui: &Ui, screen: Rect, over: f32, th: &Theme) {
        let track = Rect::from_min_max(
            Pos2::new(screen.max.x - 12.0, screen.min.y + 4.0),
            Pos2::new(screen.max.x - 4.0, screen.max.y - 4.0),
        );
        let frac = screen.height() / (screen.height() + over);
        let h = (track.height() * frac).max(30.0);
        let room = track.height() - h;
        let resp = ui.interact(track, egui::Id::new("panel-scroll"), egui::Sense::click_and_drag());
        if resp.dragged() {
            self.scroll = (self.scroll + resp.drag_delta().y * over / room.max(1.0)).clamp(0.0, over);
        } else if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                self.scroll = (((p.y - track.min.y - h / 2.0) / room.max(1.0)) * over).clamp(0.0, over);
            }
        }
        let top = track.min.y + room * (self.scroll / over);
        let thumb = Rect::from_min_size(Pos2::new(track.min.x, top), Vec2::new(track.width(), h));
        let p = ui.painter();
        p.rect_filled(track, CornerRadius::same(4), th.legend.gamma_multiply(0.18));
        let a = if resp.hovered() || resp.dragged() { 0.95 } else { 0.7 };
        p.rect_filled(thumb, CornerRadius::same(4), th.legend.gamma_multiply(a));
    }

    fn fit_to_window(&self, ui: &Ui) {
        // Lay out at the design size and scale the whole panel to fit.
        let ctx = ui.ctx();
        let zoom = ctx.zoom_factor();
        let screen = ctx.content_rect().size() * zoom;
        let across = screen.x / self.design.x;
        let want = match self.s.fit {
            Fit::Width => across,
            Fit::Whole => across.min(screen.y / self.design.y),
        }
        .clamp(0.3, 4.0);
        if (want - zoom).abs() > 0.002 {
            ctx.set_zoom_factor(want);
            ctx.request_repaint();
        }
    }
}

impl eframe::App for DroneApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.fit_to_window(ui);
        if let Some(a) = self.audio.as_ref() {
            self.sl.mirror(&mut self.patch, a, now());
            // The sequencer's Play / Stop lane starts and stops the drone: follow it.
            if let Some(v) = self.sl.lane_play(a) {
                self.playing = v;
            }
        }
        self.perf.keys.two = self.s.keys_two;
        self.perf.keys.piano = self.s.keys_piano;
        let th = self.s.theme();
        set_visuals(ui.ctx(), &th);
        let dt = ui.input(|i| i.stable_dt).min(0.1);

        if let Some(a) = self.audio.as_mut() {
            self.monitor.feed(&mut a.scope);
            let peaks = a.shared.take_peaks();
            self.monitor.meters(peaks, dt);
        } else {
            self.monitor.meters([0.0; 2], dt);
        }
        self.monitor.analyse();
        // Animate the Monitor while there's sound; otherwise redraw only now and then (and on input).
        let sounding = self.playing
            || self
                .audio
                .as_ref()
                .is_some_and(|a| a.shared.busy.load(std::sync::atomic::Ordering::Relaxed));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(if sounding { 16 } else { 250 }));

        // Space plays and stops (except while typing a name).
        if self.modal.is_none() && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Space)) {
            self.toggle_play();
        }
        let dropped = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.import_file(&path);
        }

        let screen = ui.max_rect();
        ui.painter().rect_filled(screen, 0, th.page);
        let lay = self.layout();
        self.design = Vec2::new(DESIGN.x, lay.height);
        // Taller than the window (Fill width, or a very small window): scroll up and down.
        let over = (self.design.y - screen.height()).max(0.0);
        self.scroll_input(ui, screen, over);
        let mut origin = (screen.center() - self.design / 2.0).max(screen.min);
        if over > 0.0 {
            origin.y = screen.min.y - self.scroll;
        }
        let o = origin.to_vec2();
        draw_panel_bg(ui.painter(), Rect::from_min_size(origin, self.design), &th);
        let contacts = contacts(ui, Space::plain(o), &mut self.perf.mouse_held);

        let mut touch = None;
        {
            let mut cx = Cx {
                ui,
                th,
                o,
                touch: &mut touch,
            };
            self.header(&mut cx);
            stripe(
                cx.ui.painter(),
                Rect::from_min_size(cx.at(33.0, 147.0), Vec2::new(1854.0, 6.0)),
                &th,
            );
            self.oscillators(&mut cx);
            self.monitor_section(&mut cx);
            self.root_section(&mut cx);
            self.noise_section(&mut cx);
            if lay.ctrl {
                self.lfo_section(&mut cx, 0, 55.0);
                self.lfo_section(&mut cx, 1, 420.0);
                self.filter_section(&mut cx);
                self.swell_section(&mut cx);
                self.delay_section(&mut cx);
                self.reverb_section(&mut cx);
            }
            if self.s.view == View::Play {
                self.performance(&mut cx, &lay, &contacts);
            }
            self.footer(&mut cx, lay.height - 20.0);
        }
        if let Some(t) = touch {
            self.touch(&t.name, &t.value);
        }
        if over > 0.0 {
            self.scrollbar(ui, screen, over, &th);
        }
        // The sections in their own windows (in either view).
        let mut keyboard = self.keyboard(ui);
        for p in Pop::ALL {
            if self.s.out(p) {
                keyboard |= self.popout(ui.ctx(), p, &th);
            }
        }
        if !keyboard {
            // No window has the keyboard: let go of held computer keys.
            self.with_sink(|perf, patch, sink| perf.keys.release_keyboard(patch, sink));
        }
        if self.s.show_fx {
            self.fx_window(ui.ctx(), &th);
        }
        // A closed window opens at its remembered place next time.
        let open = [
            self.s.out(Pop::Expr),
            self.s.out(Pop::Keys),
            self.s.show_fx,
            self.s.out(Pop::Seq),
            self.s.out(Pop::Loop),
        ];
        for (at, open) in self.open_at.iter_mut().zip(open) {
            if !open {
                *at = None;
            }
        }
        (self.s.keys_two, self.s.keys_piano) = (self.perf.keys.two, self.perf.keys.piano);
        // Keys notes played while the sequencer records go into its pattern.
        let log = std::mem::take(&mut self.note_log);
        if let Some(a) = self.audio.as_ref() {
            self.sl.notes(&log, &mut self.patch, a, now());
        }
        // The plates, likewise (and a plate in your hand takes over from its lanes).
        if let Some(a) = self.audio.as_mut() {
            let at = self.perf.expr.positions();
            self.perf.expr.seq = super::seqloop::lane_plates(a);
            self.sl.plates(&at, &mut self.patch, a, now());
        }
        self.windows(ui.ctx());
        self.sync_engine();
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.s.current = Some(self.patch.to_json());
        eframe::set_value(storage, STORAGE_KEY, &self.s);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.s.theme().page.to_normalized_gamma_f32()
    }
}

pub(crate) fn set_visuals(ctx: &egui::Context, th: &Theme) {
    let mut v = egui::Visuals::dark();
    v.window_fill = Color32::from_rgb(0x1f, 0x1f, 0x1f);
    v.panel_fill = th.panel;
    v.extreme_bg_color = LCD_BG;
    v.selection.bg_fill = LCD_DIM;
    v.selection.stroke = Stroke::new(1.0, LCD_INK);
    v.override_text_color = Some(Color32::from_rgb(0xec, 0xe8, 0xdd));
    v.window_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xec, 0xe8, 0xdd, 60));
    v.widgets.hovered.weak_bg_fill = LCD_DIM;
    if ctx.global_style().visuals != v {
        ctx.set_visuals(v);
    }
}

pub(crate) fn draw_panel_bg(p: &egui::Painter, rect: Rect, th: &Theme) {
    taw_panel::frame::draw_panel_bg(p, rect, th);
}

/// The LFO wave keys' icons.
fn wave_icon(p: &egui::Painter, c: Pos2, shape: usize, col: Color32) {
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
    p.add(egui::Shape::line(pts, Stroke::new(1.5, col)));
}

impl DroneApp {
    fn header(&mut self, cx: &mut Cx) {
        let th = cx.th;
        // Maker badge, logo and model line
        {
            let p = cx.ui.painter();
            let hifi = th.look.hifi();
            let mut job = LayoutJob::default();
            job.append(
                "Timster's Audio Works · ",
                0.0,
                TextFormat {
                    font_id: font(F_MAKER, 13.0),
                    color: th.legend_dim,
                    ..Default::default()
                },
            );
            job.append(
                "Drone Box",
                0.0,
                TextFormat {
                    font_id: font(F_MAKER_BOLD, 13.0),
                    color: th.legend,
                    ..Default::default()
                },
            );
            let g = p.layout_job(job);
            let r = Rect::from_min_size(cx.at(55.0, 40.0), g.size() + Vec2::new(22.0, 10.0));
            if hifi {
                p.rect_filled(r, CornerRadius::same(6), th.raised);
                p.rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, th.line), StrokeKind::Inside);
            } else {
                p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, th.frame), StrokeKind::Inside);
            }
            p.galley(r.min + Vec2::new(11.0, 5.0), g, th.legend);
        }
        match th.style.logo {
            LogoShape::Model => {
                let r = widgets::logo(cx.ui, cx.at(57.0, 74.0), "DB-6", 26.0, &th);
                text(
                    cx.ui.painter(),
                    Pos2::new(r.right() + 12.0, r.bottom() - 5.0),
                    Align2::LEFT_BOTTOM,
                    "DIGITAL DRONE SYNTHESIZER",
                    font(F_HANKEN_SEMI, 11.0),
                    th.legend_dim,
                    2.0,
                );
            }
            _ => {
                widgets::logo(cx.ui, cx.at(57.0, 74.0), "Drone Box", 26.0, &th);
            }
        }
        let model = format!("DB-6 · Six oscillator drone synthesizer · v{VERSION}");
        if th.style.upper {
            text(
                cx.ui.painter(),
                cx.at(56.0, 107.0),
                Align2::LEFT_TOP,
                &model.to_uppercase(),
                font(F_LEGEND, 10.0),
                th.legend_dim,
                2.4,
            );
        } else {
            text(
                cx.ui.painter(),
                cx.at(56.0, 107.0),
                Align2::LEFT_TOP,
                &model,
                font(F_HANKEN, 11.0),
                th.legend_dim,
                0.3,
            );
        }
        if th.style.jacks {
            // The Patchbay look's patch bay, with a cable across.
            widgets::jacks(
                cx.ui.painter(),
                Rect::from_min_size(cx.at(352.0, 50.0), Vec2::new(116.0, 28.0)),
                4,
                &th,
            );
        }

        // LED display: patch and play state; the last control touched
        let state = if self.playing {
            "PLAY"
        } else if self
            .audio
            .as_ref()
            .is_some_and(|a| a.shared.sounding.load(std::sync::atomic::Ordering::Relaxed))
        {
            "FADING"
        } else {
            "STOP"
        };
        let line2 = match &self.touched {
            Some((n, v, _)) => (n.clone(), v.clone()),
            None => (String::new(), String::new()),
        };
        lcd(
            cx.ui.painter(),
            Rect::from_min_size(cx.at(489.0, 53.0), Vec2::new(300.0, 54.0)),
            &[(self.patch.name.clone(), state.into()), line2],
            &th,
        );

        // Patches
        let (items, ids) = self.preset_items();
        let sel = ids.iter().position(|i| *i == self.s.selected).unwrap_or(usize::MAX);
        let mut shown = items.clone();
        let sel_idx = if sel == usize::MAX {
            shown.push(self.patch.name.clone());
            shown.len() - 1
        } else {
            sel
        };
        if let Some(i) = lcd_combo(
            cx.ui,
            Rect::from_min_size(cx.at(809.0, 41.0), Vec2::new(306.0, 30.0)),
            "presets",
            &shown,
            sel_idx,
            &th,
        ) {
            if let Some(id) = ids.get(i).cloned() {
                self.pick_preset(&id);
            }
        }
        let keys = [
            (833.0, "Save", cx.th.keys.cream),
            (896.0, "Delete", cx.th.keys.grey),
            (959.0, "Random", cx.th.keys.yellow),
            (1022.0, "Export", cx.th.keys.cream),
            (1085.0, "Import", cx.th.keys.cream),
        ];
        for (x, label, colour) in keys {
            if cx.key(x, 94.0, 52.0, colour, None, label, label) {
                match label {
                    "Save" => self.modal = Some(Modal::SaveAs(self.patch.name.clone())),
                    "Delete" => match self.s.selected.strip_prefix("u:") {
                        Some(n) => self.modal = Some(Modal::Delete(n.to_string())),
                        None => self.notify("Only your own saved patches can be deleted."),
                    },
                    "Random" => self.random(),
                    "Export" => self.export(),
                    _ => self.import(),
                }
            }
        }

        // Output meter and volume
        meter(
            cx.ui.painter(),
            Rect::from_min_size(cx.at(1130.0, 52.0), Vec2::new(203.0, 36.0)),
            self.monitor.peaks_db,
            &th,
        );
        cx.legend(1231.0, 98.0, "Output L / R");
        let v = self.loaded.master.volume;
        cx.knob(
            1389.0,
            62.0,
            LG,
            "Volume",
            "Volume",
            &mut self.patch.master.volume,
            lin(0.0, 1.0, v, 0.0),
            None,
            &fmt_pct,
        );

        // Look and colours, Knobs, View, Audio
        // The look and its colours: display menus, since there are more of them than keys would fit.
        cx.group_label(1486.0, 36.0, "Look · Colours");
        let names: Vec<String> = Look::ALL.iter().map(|k| k.name().to_string()).collect();
        let cur = Look::ALL.iter().position(|k| *k == self.s.look).unwrap_or(0);
        let rect = Rect::from_min_size(cx.at(1434.0, 52.0), Vec2::new(104.0, 22.0));
        if let Some(i) = lcd_combo(cx.ui, rect, "look", &names, cur, &th) {
            // A new look comes in its own colours; a colour theme can go on it afterwards.
            self.s.look = Look::ALL[i];
            self.s.own_colours = true;
            self.touch(&format!("Look {}", self.s.look.name()), self.s.look.blurb());
        }
        let mut names = vec!["Look's own".to_string()];
        names.extend(PanelKind::ALL.iter().map(|k| k.name().to_string()));
        let cur = if self.s.own_colours {
            0
        } else {
            1 + PanelKind::ALL.iter().position(|k| *k == self.s.panel).unwrap_or(0)
        };
        let rect = Rect::from_min_size(cx.at(1434.0, 80.0), Vec2::new(104.0, 22.0));
        if let Some(i) = lcd_combo(cx.ui, rect, "panel-theme", &names, cur, &th) {
            if i == 0 {
                self.s.own_colours = true;
                self.touch("Colours", "Look's own");
            } else {
                self.s.own_colours = false;
                self.s.panel = PanelKind::ALL[i - 1];
                self.touch(&format!("Colours {}", self.s.panel.name()), self.s.panel.blurb());
            }
        }
        cx.group_label(1580.0, 47.0, "Knobs");
        if cx.key(
            1557.0,
            88.0,
            36.0,
            cx.th.keys.grey,
            Some(self.s.knobs == KnobStyle::Colour),
            "Colour",
            "colour",
        ) {
            self.s.knobs = KnobStyle::Colour;
        }
        if cx.key(
            1603.0,
            88.0,
            36.0,
            cx.th.keys.grey,
            Some(self.s.knobs == KnobStyle::Pointer),
            "Pointer",
            "pointer",
        ) {
            self.s.knobs = KnobStyle::Pointer;
        }
        cx.group_label(1676.0, 47.0, "View");
        for (x, v, label) in [(1656.0, View::Panel, "Panel"), (1697.0, View::Play, "Play")] {
            if cx.key(x, 88.0, 36.0, cx.th.keys.grey, Some(self.s.view == v), label, label) && self.s.view != v {
                self.s.view = v;
                self.touch("View", label);
            }
        }
        cx.group_label(1752.0, 47.0, "Audio · FX");
        if cx.key(
            1774.0,
            88.0,
            28.0,
            cx.th.keys.grey,
            Some(self.s.show_fx),
            "FX",
            "fx-window",
        ) {
            self.s.show_fx = !self.s.show_fx;
            self.touch("Effects", if self.s.show_fx { "Window open" } else { "Window closed" });
        }
        if cx.key(
            1736.0,
            88.0,
            36.0,
            cx.th.keys.grey,
            Some(self.show_audio),
            "Setup",
            "audio-setup",
        ) {
            self.show_audio = !self.show_audio;
            if self.show_audio {
                self.devices = audio::outputs(self.s.audio.backend.as_deref());
                self.inputs = audio::inputs(self.s.audio.backend.as_deref());
            }
        }

        // Play / Stop: a key, or a switch in the hi-fi looks.
        let rect = Rect::from_min_size(cx.at(1796.0, 63.0), Vec2::new(68.0, 29.0));
        let resp = if th.look.hifi() {
            widgets::switch(cx.ui, rect, egui::Id::new("play"), self.playing, &th)
        } else {
            widgets::key(
                cx.ui,
                rect,
                egui::Id::new("play"),
                cx.th.keys.red,
                Some(self.playing),
                "",
                &th,
            )
        };
        cx.legend(1830.0, 98.0, "Play / Stop");
        if resp.clicked() {
            self.toggle_play();
        }
    }

    fn oscillators(&mut self, cx: &mut Cx) {
        cx.section(55.0, 176.0, 1179.0, 460.0, "Oscillators");
        let pitch = Some(cx.th.fam_pitch);
        let tone = Some(cx.th.fam_tone);
        for i in 0..NUM_OSC {
            let x0 = 99.0 + i as f32 * 181.8; // the strip's left edge
            if i > 0 {
                let x = x0;
                cx.ui
                    .painter()
                    .line_segment([cx.at(x, 200.0), cx.at(x, 620.0)], Stroke::new(1.0, cx.th.frame));
            }
            let audible = if self.solo != 0 {
                self.solo & (1 << i) != 0
            } else {
                self.patch.oscs[i].on
            };
            let title = if audible { cx.th.legend } else { cx.th.legend_dim };
            let (name, face, spacing) = if cx.th.look.hifi() {
                (format!("Osc {}", i + 1), font(F_HANKEN_BOLD, 18.0), 0.0)
            } else {
                (format!("OSC {}", i + 1), font(F_LOGO, 16.0), 1.0)
            };
            text(
                cx.ui.painter(),
                cx.at(x0 + 8.0, 220.0),
                Align2::LEFT_CENTER,
                &name,
                face,
                title,
                spacing,
            );
            let n = i + 1;
            if cx.key(
                x0 + 120.0,
                218.0,
                30.0,
                cx.th.keys.orange,
                Some(!self.patch.oscs[i].on),
                "Mute",
                &format!("mute{i}"),
            ) {
                self.patch.oscs[i].on = !self.patch.oscs[i].on;
                let on = self.patch.oscs[i].on;
                self.touch(&format!("Osc {n} mute"), if on { "OFF" } else { "ON" });
            }
            if cx.key(
                x0 + 158.0,
                218.0,
                30.0,
                cx.th.keys.yellow,
                Some(self.solo & (1 << i) != 0),
                "Solo",
                &format!("solo{i}"),
            ) {
                self.solo ^= 1 << i;
                let on = self.solo & (1 << i) != 0;
                self.send(Cmd::Solo(self.solo));
                self.touch(&format!("Osc {n} solo"), if on { "ON" } else { "OFF" });
            }
            let (kx1, kx2) = (x0 + 32.0, x0 + 95.0);
            let d = self.loaded.oscs[i].clone();
            let o = &mut self.patch.oscs[i];
            let nm = |s: &str| format!("Osc {n} {s}");

            let mut w = index_of(&WAVES, &o.wave).unwrap_or(0);
            let dw = index_of(&WAVES, &d.wave).unwrap_or(0);
            if cx.knob_steps(
                kx1,
                272.0,
                SM,
                &nm("wave"),
                "Wave",
                &mut w,
                WAVES.len(),
                dw,
                tone,
                &|k| WAVES[k].1.into(),
                &|k| WAVES[k].1.into(),
            ) {
                o.wave = WAVES[w].0.into();
            }
            let mut oct = ((o.oct.round() as i32).clamp(-2, 3) + 2) as usize;
            let doct = ((d.oct.round() as i32).clamp(-2, 3) + 2) as usize;
            if cx.knob_steps(
                kx2,
                272.0,
                SM,
                &nm("octave"),
                "Octave",
                &mut oct,
                6,
                doct,
                pitch,
                &|k| fmt_oct(k as i32 - 2),
                &|k| fmt_oct(k as i32 - 2),
            ) {
                o.oct = oct as f64 - 2.0;
            }
            let mut r = index_of(&RATIOS, &o.ratio).unwrap_or(0);
            let dr = index_of(&RATIOS, &d.ratio).unwrap_or(0);
            if cx.knob_steps(
                kx1,
                361.0,
                SM,
                &nm("interval"),
                "Interval",
                &mut r,
                RATIOS.len(),
                dr,
                pitch,
                &|k| RATIOS[k].1.replace(" · ", " "),
                &|k| RATIOS[k].0.into(),
            ) {
                o.ratio = RATIOS[r].0.into();
            }
            cx.knob(
                kx2,
                361.0,
                SM,
                &nm("detune"),
                "Detune",
                &mut o.detune,
                lin(-25.0, 25.0, d.detune, 0.1),
                pitch,
                &fmt_cents,
            );
            cx.knob(
                kx1,
                449.0,
                SM,
                &nm("pan"),
                "Pan",
                &mut o.pan,
                lin(-1.0, 1.0, d.pan, 0.0),
                None,
                &fmt_pan,
            );
            cx.knob(
                kx2,
                449.0,
                SM,
                &nm("drift"),
                "Drift",
                &mut o.drift,
                lin(0.0, 20.0, d.drift, 0.1),
                pitch,
                &|v| format!("{v:.1}¢"),
            );
            cx.knob(
                kx1,
                537.0,
                SM,
                &nm("fold"),
                "Fold",
                &mut o.fold,
                lin(0.0, 1.0, d.fold, 0.0),
                tone,
                &fmt_pct,
            );
            let fm_name = format!("Osc {n} FM from {}", (i + NUM_OSC - 1) % NUM_OSC + 1);
            cx.knob(
                kx2,
                537.0,
                SM,
                &fm_name,
                "FM",
                &mut o.fm,
                lin(0.0, 1.0, d.fm, 0.0),
                tone,
                &fmt_pct,
            );
            cx.fader(
                x0 + 154.0,
                262.0,
                505.0,
                &nm("level"),
                "Level",
                &mut o.level,
                lin(0.0, 1.0, d.level, 0.0),
                None,
                &fmt_pct,
            );
            let hz = self.patch.osc_hz(i);
            cx.readout(x0 + 90.0, 603.0, &fmt_hz(hz), 80.0);
        }
    }

    fn monitor_section(&mut self, cx: &mut Cx) {
        cx.section(1244.0, 176.0, 622.0, 234.0, "Monitor");
        cx.group_label(1270.0, 197.0, "Scope");
        cx.group_label(1586.0, 197.0, "Spectrum");
        let p = cx.ui.painter();
        self.monitor.draw_scope(
            p,
            Rect::from_min_max(cx.at(1252.0, 213.0), cx.at(1550.0, 398.0)),
            &cx.th,
        );
        let rate = self.audio.as_ref().map_or(48000.0, |a| a.rate);
        self.monitor.draw_spectrum(
            p,
            Rect::from_min_max(cx.at(1557.0, 213.0), cx.at(1856.0, 398.0)),
            rate,
            &cx.th,
        );
    }

    fn root_section(&mut self, cx: &mut Cx) {
        cx.section(1244.0, 434.0, 322.0, 200.0, "Root");
        let d = self.loaded.root.clone();
        let r = &mut self.patch.root;
        let pitch = Some(cx.th.fam_pitch);
        let mut note = (r.note.round() as usize).min(11);
        if cx.knob_steps(
            1293.0,
            484.0,
            MD,
            "Root note",
            "Note",
            &mut note,
            12,
            d.note as usize % 12,
            pitch,
            &|k| NOTE_NAMES[k].into(),
            &|k| NOTE_NAMES[k].into(),
        ) {
            r.note = note as f64;
        }
        let mut oct = (r.octave.round().clamp(0.0, 4.0)) as usize;
        if cx.knob_steps(
            1365.0,
            484.0,
            MD,
            "Root octave",
            "Octave",
            &mut oct,
            5,
            d.octave as usize,
            pitch,
            &|k| k.to_string(),
            &|k| k.to_string(),
        ) {
            r.octave = oct as f64;
        }
        cx.knob(
            1439.0,
            484.0,
            MD,
            "A4 reference",
            "A4 Tune",
            &mut r.a4,
            lin(400.0, 480.0, d.a4, 0.1),
            pitch,
            &|v| format!("{v:.1} Hz"),
        );
        cx.knob(
            1512.0,
            484.0,
            MD,
            "Glide",
            "Glide",
            &mut r.glide,
            log(0.01, 10.0, d.glide),
            pitch,
            &fmt_sec,
        );
        let hz = self.patch.root_hz();
        cx.readout(1439.0, 571.0, &fmt_hz(hz), 70.0);
        cx.legend(1439.0, 594.0, "Root Hz");
    }

    fn noise_section(&mut self, cx: &mut Cx) {
        cx.section(1582.0, 434.0, 284.0, 200.0, "Noise");
        let d = self.loaded.noise.clone();
        let n = &mut self.patch.noise;
        cx.group_label(1650.0, 455.0, "Colour");
        let mut c = index_of(&NOISE_COLOURS, &n.color).unwrap_or(1);
        let labels: Vec<&str> = NOISE_COLOURS.iter().map(|c| c.1).collect();
        if cx.radio(
            &[1613.0, 1649.0, 1687.0],
            496.0,
            30.0,
            cx.th.keys.cream,
            "Noise colour",
            &labels,
            &mut c,
        ) {
            n.color = NOISE_COLOURS[c].0.into();
        }
        cx.fader(
            1743.0,
            470.0,
            572.0,
            "Noise level",
            "Level",
            &mut n.level,
            lin(0.0, 1.0, d.level, 0.0),
            None,
            &fmt_pct,
        );
        cx.knob(
            1811.0,
            484.0,
            MD,
            "Noise pan",
            "Pan",
            &mut n.pan,
            lin(-1.0, 1.0, d.pan, 0.0),
            None,
            &fmt_pan,
        );
    }

    fn lfo_section(&mut self, cx: &mut Cx, i: usize, x: f32) {
        cx.section(x, 657.0, 354.0, 202.0, &format!("LFO {}", i + 1));
        let d = self.loaded.lfos[i].clone();
        let l = &mut self.patch.lfos[i];
        let nm = |s: &str| format!("LFO {} {s}", i + 1);
        cx.group_label(x + 106.0, 679.0, "Destination");
        let xs: Vec<f32> = [31.0, 67.0, 104.0, 144.0, 182.0].iter().map(|v| x + v).collect();
        let mut t = index_of(&LFO_TARGETS, &l.target).unwrap_or(0);
        let labels: Vec<&str> = LFO_TARGETS.iter().map(|t| t.1).collect();
        if cx.radio(&xs, 719.0, 30.0, cx.th.keys.yellow, &nm("dest"), &labels, &mut t) {
            l.target = LFO_TARGETS[t].0.into();
        }
        cx.group_label(x + 85.0, 758.0, "Wave");
        let xs: Vec<f32> = [31.0, 67.0, 104.0, 140.0].iter().map(|v| x + v).collect();
        let mut s = index_of(&LFO_SHAPES, &l.shape).unwrap_or(0);
        for (k, &kx) in xs.iter().enumerate() {
            if cx.key(
                kx,
                799.0,
                30.0,
                cx.th.keys.cream,
                Some(k == s),
                "",
                &format!("lfo{i}wave{k}"),
            ) && k != s
            {
                s = k;
                l.shape = LFO_SHAPES[k].0.into();
                cx.touch_lcd(&nm("wave"), LFO_SHAPES[k].1);
            }
            wave_icon(cx.ui.painter(), cx.at(kx, 819.0), k, cx.th.legend);
        }
        // Sync: keep time with the tempo; the Rate fader then picks a note length instead.
        if cx.key(
            x + 197.0,
            799.0,
            30.0,
            cx.th.keys.yellow,
            Some(l.sync),
            "Sync",
            &format!("lfo{i}sync"),
        ) {
            l.sync = !l.sync;
            cx.touch_lcd(&nm("sync"), if l.sync { "ON" } else { "OFF" });
        }
        if l.sync {
            let mut div = index_of(&LFO_DIVS, &l.div).unwrap_or(LFO_DIV_DEFAULT_INDEX) as f64;
            let def = index_of(&LFO_DIVS, &d.div).unwrap_or(LFO_DIV_DEFAULT_INDEX) as f64;
            let div_fmt = |v: f64| {
                LFO_DIVS[(v.round().max(0.0) as usize).min(LFO_DIVS.len() - 1)]
                    .1
                    .to_string()
            };
            if cx.fader(
                x + 237.0,
                694.0,
                796.0,
                &nm("division"),
                "Rate",
                &mut div,
                lin(0.0, (LFO_DIVS.len() - 1) as f32, def, 1.0),
                Some(cx.th.fam_mod),
                &div_fmt,
            ) {
                l.div = LFO_DIVS[(div.round().max(0.0) as usize).min(LFO_DIVS.len() - 1)]
                    .0
                    .into();
            }
        } else {
            let rate_fmt = |v: f64| {
                if v < 1.0 {
                    format!("{:.1} s", 1.0 / v)
                } else {
                    format!("{v:.2} Hz")
                }
            };
            cx.fader(
                x + 237.0,
                694.0,
                796.0,
                &nm("rate"),
                "Rate",
                &mut l.rate,
                log(0.005, 12.0, d.rate),
                Some(cx.th.fam_mod),
                &rate_fmt,
            );
        }
        cx.fader(
            x + 305.0,
            694.0,
            796.0,
            &nm("depth"),
            "Depth",
            &mut l.depth,
            lin(0.0, 1.0, d.depth, 0.0),
            Some(cx.th.fam_mod),
            &fmt_pct,
        );
    }

    fn filter_section(&mut self, cx: &mut Cx) {
        cx.section(784.0, 657.0, 425.0, 202.0, "Filter");
        let d = self.loaded.filter.clone();
        let f = &mut self.patch.filter;
        cx.group_label(888.0, 679.0, "Type");
        let mut k = index_of(&FILTER_TYPES, &f.kind).unwrap_or(0);
        let labels: Vec<&str> = FILTER_TYPES.iter().map(|t| t.1).collect();
        if cx.radio(
            &[812.0, 848.0, 884.0, 920.0, 960.0],
            719.0,
            30.0,
            cx.th.keys.orange,
            "Filter type",
            &labels,
            &mut k,
        ) {
            f.kind = FILTER_TYPES[k].0.into();
        }
        cx.fader(
            1020.0,
            694.0,
            796.0,
            "Filter cutoff",
            "Cutoff",
            &mut f.cutoff,
            log(40.0, 18000.0, d.cutoff),
            Some(cx.th.fam_tone),
            &fmt_hz,
        );
        cx.fader(
            1090.0,
            694.0,
            796.0,
            "Filter resonance",
            "Reso",
            &mut f.q,
            log(0.1, 20.0, d.q),
            Some(cx.th.fam_tone),
            &|v| format!("{v:.1}"),
        );
        cx.knob(
            1158.0,
            708.0,
            MD,
            "Filter drive (ladder)",
            "Drive",
            &mut f.drive,
            lin(0.0, 1.0, d.drive, 0.0),
            Some(cx.th.fam_tone),
            &fmt_pct,
        );
    }

    fn swell_section(&mut self, cx: &mut Cx) {
        cx.section(1219.0, 657.0, 160.0, 202.0, "Swell");
        let d = self.loaded.env.clone();
        let e = &mut self.patch.env;
        cx.fader(
            1264.0,
            694.0,
            796.0,
            "Swell fade in",
            "Fade In",
            &mut e.attack,
            log(0.05, 60.0, d.attack),
            None,
            &fmt_sec,
        );
        cx.fader(
            1331.0,
            694.0,
            796.0,
            "Swell fade out",
            "Fade Out",
            &mut e.release,
            log(0.05, 60.0, d.release),
            None,
            &fmt_sec,
        );
    }

    fn delay_section(&mut self, cx: &mut Cx) {
        cx.section(1392.0, 657.0, 300.0, 202.0, "Delay");
        let d = self.loaded.delay.clone();
        let dl = &mut self.patch.delay;
        cx.knob(
            1436.0,
            706.0,
            MD,
            "Delay time",
            "Time",
            &mut dl.time,
            log(0.02, 4.0, d.time),
            None,
            &fmt_sec,
        );
        cx.knob(
            1504.0,
            706.0,
            MD,
            "Delay feedback",
            "Feedback",
            &mut dl.feedback,
            lin(0.0, 0.92, d.feedback, 0.0),
            None,
            &fmt_pct,
        );
        cx.knob(
            1573.0,
            706.0,
            MD,
            "Delay tone",
            "Tone",
            &mut dl.tone,
            log(200.0, 12000.0, d.tone),
            None,
            &fmt_hz,
        );
        cx.knob(
            1643.0,
            706.0,
            MD,
            "Delay amount",
            "Amount",
            &mut dl.mix,
            lin(0.0, 1.0, d.mix, 0.0),
            None,
            &fmt_pct,
        );
    }

    fn reverb_section(&mut self, cx: &mut Cx) {
        cx.section(1706.0, 657.0, 160.0, 202.0, "Reverb");
        let d = self.loaded.reverb.clone();
        let r = &mut self.patch.reverb;
        cx.knob(
            1749.0,
            706.0,
            MD,
            "Reverb decay",
            "Decay",
            &mut r.decay,
            log(0.5, 15.0, d.decay),
            None,
            &fmt_sec,
        );
        cx.knob(
            1816.0,
            706.0,
            MD,
            "Reverb amount",
            "Amount",
            &mut r.mix,
            lin(0.0, 1.0, d.mix, 0.0),
            None,
            &fmt_pct,
        );
    }

    fn footer(&mut self, cx: &mut Cx, y: f32) {
        let th = cx.th;
        let p = cx.ui.painter();
        text(p, cx.at(22.0, y), Align2::LEFT_TOP, "Space: play / stop · drag knobs and faders up or down (Shift for fine) · arrow keys when focused · double-click to reset · wheel scrolls · drop a patch file to load it", font(F_LEGEND, 12.0), th.legend_dim, 0.4);
        let mid = match (&self.audio, &self.audio_error) {
            (Some(a), _) => format!("Audio: {}", a.desc),
            (None, Some(e)) => format!("Audio: {e}"),
            _ => "Audio: off".into(),
        };
        text(
            p,
            cx.at(1180.0, y),
            Align2::CENTER_TOP,
            &mid,
            font(F_LEGEND, 12.0),
            th.legend_dim,
            0.4,
        );
        let right = match &self.notice {
            Some((msg, when)) if now() - when < 10.0 => (msg.clone(), FOCUS),
            _ => (
                "Everything runs on this computer. Nothing is sent anywhere.".into(),
                th.legend_dim,
            ),
        };
        text(
            p,
            cx.at(1898.0, y),
            Align2::RIGHT_TOP,
            &right.0,
            font(F_LEGEND, 12.0),
            right.1,
            0.4,
        );
    }

    fn layout(&self) -> Layout {
        if self.s.view == View::Panel {
            return Layout {
                ctrl: true,
                seq: None,
                looper: None,
                expr: None,
                keys: None,
                height: DESIGN.y,
                perf: 0.0,
            };
        }
        let ctrl = self.s.show_ctrl;
        let perf = if ctrl { 881.0 } else { 657.0 };
        let mut y = perf;
        // The Sequencer has its own window (its tab opens it); it isn't part of the panel.
        let seq = None;
        let looper = (self.s.show_loop && !self.s.pop_loop).then(|| {
            let at = y;
            y += loopview::HEIGHT + 21.0;
            at
        });
        let expr = (self.s.show_expr && !self.s.pop_expr).then(|| {
            let at = y;
            y += 218.0 + 21.0;
            at
        });
        let keys = (self.s.show_keys && !self.s.pop_keys).then(|| {
            let at = y;
            y += 270.0 + 21.0;
            at
        });
        Layout {
            ctrl,
            seq,
            looper,
            expr,
            keys,
            height: y + 24.0,
            perf,
        }
    }

    /// The Play view's Performance block: its tabs, the plates and the Keys, and their gestures.
    fn performance(&mut self, cx: &mut Cx, lay: &Layout, contacts: &[Contact]) {
        // Tabs on the block's top edge, right to left: Keys, Expression, Looper, Sequencer, Controls
        // (show or hide; at least one of the plates and the Keys stays shown), then a Window tab for the
        // first section below.
        if let Some(sy) = lay.seq {
            self.seq_section(cx, sy, seqview::HEIGHT);
        }
        if let Some(ly) = lay.looper {
            self.loop_section(cx, ly);
        }
        let voices = self.audio.as_ref().map(|a| a.shared.key_voices());
        let mut cmds = Vec::new();
        let mut lcd_msg = None;
        let mut log = Vec::new();
        let t = now();
        let mut sink = Sink {
            cmds: &mut cmds,
            voices,
            now: t,
            lcd: &mut lcd_msg,
            log: &mut log,
        };
        if let Some(ey) = lay.expr {
            self.perf
                .draw_expr(cx, ey, &mut self.patch, &self.loaded, self.solo, t, sink.cmds);
        }
        if let Some(ky) = lay.keys {
            self.perf.draw_keys(cx, ky, &mut self.patch, &self.loaded, &mut sink);
        }
        // The tabs go on after the sections, so a look that fills its sections doesn't cover them.
        let y = lay.perf;
        let mut x = 1854.0;
        let tabs = [
            ("Keys", 2),
            ("Expression", 1),
            ("Looper", 4),
            ("Sequencer", 3),
            ("Controls", 0),
        ];
        for (label, k) in tabs {
            let on = [
                self.s.show_ctrl,
                self.s.show_expr,
                self.s.show_keys,
                self.s.show_seq,
                self.s.show_loop,
            ][k];
            let w = tab_width(cx, label);
            if tab(cx, x, y, label, on, label) {
                match k {
                    0 => self.s.show_ctrl = !on,
                    1 if !on || self.s.show_keys => {
                        self.s.show_expr = !on;
                        self.s.pop_expr = false;
                    }
                    2 if !on || self.s.show_expr => {
                        self.s.show_keys = !on;
                        self.s.pop_keys = false;
                    }
                    3 => self.s.show_seq = !on,
                    4 => {
                        self.s.show_loop = !on;
                        self.s.pop_loop = false;
                    }
                    _ => {}
                }
                let what = if !on { "Shown" } else { "Hidden" };
                cx.touch_lcd(label, what);
            }
            x -= w + 6.0;
        }
        // Each docked section's Window tab: the first's sits by the tabs above, the second's on its own edge.
        let mut first = true;
        let tops = [(Pop::Loop, lay.looper), (Pop::Expr, lay.expr), (Pop::Keys, lay.keys)];
        for (which, top) in tops {
            let Some(top) = top else { continue };
            // By the tabs when the section is at the top of the block; otherwise on its own edge.
            let tx = if first && top == lay.perf { x - 8.0 } else { 1854.0 };
            first = false;
            if tab(cx, tx, top, "Window", false, &format!("window-{which:?}")) {
                *self.s.popped(which) = true;
                cx.touch_lcd(which.title(), "In its own window");
            }
        }
        let show = (lay.expr.is_some(), lay.keys.is_some());
        self.perf
            .gestures(cx.ui, Space::plain(cx.o), contacts, &mut self.patch, show, &mut sink);
        self.perf.expr.apply(&self.patch, self.solo, t, &mut cmds);
        self.note_log.append(&mut log);
        for c in cmds {
            self.send(c);
        }
        if let Some((a, b)) = lcd_msg {
            self.touch(&a, &b);
        }
    }

    /// The Sequencer section, its top edge at `y`, `h` tall.
    fn seq_section(&mut self, cx: &mut Cx, y: f32, h: f32) {
        let out = seqview::draw(
            cx,
            y,
            h,
            &mut self.patch,
            &mut self.sl,
            &mut self.seqv,
            self.audio.as_mut(),
            self.s.keys_two,
        );
        if out.start_drone && !self.playing {
            self.toggle_play();
        }
    }

    /// The Looper section, its top edge at `y`.
    fn loop_section(&mut self, cx: &mut Cx, y: f32) {
        let out = loopview::draw(cx, y, &mut self.s.looper, &mut self.sl, self.audio.as_mut());
        if out.export {
            self.export_loops();
        }
    }

    /// The computer keyboard plays the Keys (in either view and from the Keys window), unless a name is
    /// being typed. Returns whether this window has the keyboard.
    fn keyboard(&mut self, ui: &Ui) -> bool {
        let focused = ui.input(|i| i.focused);
        if !focused || self.modal.is_some() || ui.ctx().egui_wants_keyboard_input() {
            return false;
        }
        self.with_sink(|perf, patch, sink| perf.keys.keyboard(ui, patch, sink));
        true
    }

    /// Run something that plays notes, then send its commands and show its message.
    fn with_sink(&mut self, f: impl FnOnce(&mut Perf, &mut Patch, &mut Sink)) {
        let voices = self.audio.as_ref().map(|a| a.shared.key_voices());
        let mut cmds = Vec::new();
        let mut lcd_msg = None;
        let mut log = Vec::new();
        let mut sink = Sink {
            cmds: &mut cmds,
            voices,
            now: now(),
            lcd: &mut lcd_msg,
            log: &mut log,
        };
        f(&mut self.perf, &mut self.patch, &mut sink);
        self.note_log.append(&mut log);
        for c in cmds {
            self.send(c);
        }
        if let Some((a, b)) = lcd_msg {
            self.touch(&a, &b);
        }
    }

    /// The plates or the Keys in their own window. It scales its section to fit, can stay on top of
    /// other windows (Pin), and docks back into the Play view with Dock or by closing it. Returns whether
    /// it has the keyboard.
    /// The Effects window: the patch's effects bank, scaled to whatever size the window is.
    fn fx_window(&mut self, ctx: &egui::Context, th: &Theme) {
        let design = super::fxwin::DESIGN;
        let id = egui::ViewportId::from_hash_of("fx-window");
        let builder = egui::ViewportBuilder::default()
            .with_title("Effects · Drone Box")
            .with_app_id("drone-box");
        let (at, zoom) = WinRect::opening(&mut self.open_at[2], self.s.win_fx, ctx.zoom_factor());
        let builder = WinRect::apply(at, builder, design * 0.8, zoom)
            .with_min_inner_size(design * 0.4)
            .with_icon(crate::icon::icon());
        ctx.show_viewport_immediate(id, builder, |ui, _class| {
            let ctx = ui.ctx().clone();
            set_visuals(&ctx, th);
            if let Some(now) = WinRect::current(&ctx) {
                if self.s.win_fx != Some(now) {
                    self.s.win_fx = Some(now);
                }
            }
            let screen = ui.max_rect();
            ui.painter().rect_filled(screen, 0, th.page);
            let s = (screen.width() / design.x).min(screen.height() / design.y);
            let shift = screen.center() - design * s / 2.0;
            let t = egui::emath::TSTransform::new(shift.to_vec2(), s);
            let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new("fx-layer"));
            ctx.set_transform_layer(layer, t);
            let area = Rect::from_min_size(Pos2::ZERO, design);
            let mut touch = None;
            ui.scope_builder(egui::UiBuilder::new().layer_id(layer).max_rect(area), |ui| {
                ui.set_clip_rect(area);
                draw_panel_bg(ui.painter(), area, th);
                let mut cx = Cx {
                    ui,
                    th: *th,
                    o: Vec2::ZERO,
                    touch: &mut touch,
                };
                super::fxwin::draw(&mut cx, &mut self.patch.fx);
            });
            if let Some(t) = touch {
                self.touch(&t.name, &t.value);
            }
            if ctx.input(|i| i.viewport().close_requested()) {
                self.s.show_fx = false;
            }
        });
    }

    fn popout(&mut self, ctx: &egui::Context, which: Pop, th: &Theme) -> bool {
        let mut design = which.design();
        // The Sequencer opens tall, to show plenty of lanes.
        let first = if which == Pop::Seq {
            Vec2::new(design.x, 640.0)
        } else {
            design
        };
        let pin = *self.s.pinned(which);
        let id = egui::ViewportId::from_hash_of(("pop", which.title()));
        let saved = *self.s.win(which);
        let (remembered, zoom) = WinRect::opening(&mut self.open_at[which.slot()], saved, ctx.zoom_factor());
        let builder = egui::ViewportBuilder::default()
            .with_title(format!("{} · Drone Box", which.title()))
            .with_app_id("drone-box");
        let builder = WinRect::apply(remembered, builder, first * 0.75, zoom)
            .with_min_inner_size(design * 0.3)
            .with_icon(crate::icon::icon())
            .with_window_level(if pin {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            });
        let mut keyboard = false;
        ctx.show_viewport_immediate(id, builder, |ui, _class| {
            let ctx = ui.ctx().clone();
            set_visuals(&ctx, th);
            // Remember where the window is and how big, for next time.
            if let Some(now) = WinRect::current(&ctx) {
                let slot = self.s.win(which);
                if *slot != Some(now) {
                    *slot = Some(now);
                }
            }
            {
                let screen = ui.max_rect();
                ui.painter().rect_filled(screen, 0, th.page);
                if which == Pop::Seq {
                    // The Sequencer fills its window's width and grows downwards with it: a taller
                    // window shows more lanes.
                    design.y = design.y.max(screen.height() * design.x / screen.width());
                }
                let s = (screen.width() / design.x).min(screen.height() / design.y);
                let shift = screen.center() - design * s / 2.0;
                let t = egui::emath::TSTransform::new(shift.to_vec2(), s);
                // Middle, not Background: egui's own root layer is a Background layer too, and if it
                // sorts above ours its (hover-only) rect stops the hit test there, so keys under it
                // never get clicked.
                let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new(("pop-layer", which.title())));
                ctx.set_transform_layer(layer, t);
                // The section's design x runs from 34; its top edge is 24 down.
                let o = Vec2::new(-34.0, 0.0);
                let space = Space { o, t };
                let contacts = match which {
                    Pop::Expr => contacts(ui, space, &mut self.perf.mouse_expr),
                    Pop::Keys => contacts(ui, space, &mut self.perf.mouse_keys),
                    Pop::Seq | Pop::Loop => Vec::new(),
                };
                let area = Rect::from_min_size(Pos2::ZERO, design);
                let mut touch = None;
                let mut dock = false;
                ui.scope_builder(egui::UiBuilder::new().layer_id(layer).max_rect(area), |ui| {
                    ui.set_clip_rect(area);
                    draw_panel_bg(ui.painter(), area, th);
                    let mut cx = Cx {
                        ui,
                        th: *th,
                        o,
                        touch: &mut touch,
                    };
                    let t_now = now();
                    let voices = self.audio.as_ref().map(|a| a.shared.key_voices());
                    let mut cmds = Vec::new();
                    let mut lcd_msg = None;
                    let mut log = Vec::new();
                    let mut sink = Sink {
                        cmds: &mut cmds,
                        voices,
                        now: t_now,
                        lcd: &mut lcd_msg,
                        log: &mut log,
                    };
                    match which {
                        Pop::Expr => self.perf.draw_expr(
                            &mut cx,
                            24.0,
                            &mut self.patch,
                            &self.loaded,
                            self.solo,
                            t_now,
                            sink.cmds,
                        ),
                        Pop::Keys => self
                            .perf
                            .draw_keys(&mut cx, 24.0, &mut self.patch, &self.loaded, &mut sink),
                        Pop::Seq => self.seq_section(&mut cx, 24.0, design.y - 40.0),
                        Pop::Loop => self.loop_section(&mut cx, 24.0),
                    }
                    // Dock and Pin on the section's top edge (the Sequencer has no Dock: close it).
                    let w = if which == Pop::Seq {
                        -6.0
                    } else {
                        dock = tab(&mut cx, 1854.0, 24.0, "Dock", false, "dock");
                        tab_width(&cx, "Dock")
                    };
                    if tab(&mut cx, 1854.0 - w - 6.0, 24.0, "Pin", pin, "pin") {
                        *self.s.pinned(which) = !pin;
                        let what = if pin { "Not on top" } else { "On top" };
                        cx.touch_lcd(&format!("{} window", which.title()), what);
                    }
                    if matches!(which, Pop::Expr | Pop::Keys) {
                        let show = (which == Pop::Expr, which == Pop::Keys);
                        self.perf
                            .gestures(cx.ui, space, &contacts, &mut self.patch, show, &mut sink);
                    }
                    if which == Pop::Expr {
                        self.perf.expr.apply(&self.patch, self.solo, t_now, sink.cmds);
                    }
                    self.note_log.append(&mut log);
                    for c in cmds {
                        self.send(c);
                    }
                    if let Some((a, b)) = lcd_msg {
                        self.touch(&a, &b);
                    }
                });
                if let Some(t) = touch {
                    self.touch(&t.name, &t.value);
                }
                // Any section's window plays the Keys from the computer keyboard while it has focus.
                keyboard = self.keyboard(ui);
                // Dock, or closing the window, brings the section back into the Play view.
                if dock || ctx.input(|i| i.viewport().close_requested()) {
                    if which == Pop::Seq {
                        self.s.show_seq = false;
                    } else {
                        *self.s.popped(which) = false;
                    }
                }
            }
        });
        keyboard
    }

    /// The Save / Delete prompts and the Audio setup window.
    fn windows(&mut self, ctx: &egui::Context) {
        let mut close = false;
        match &mut self.modal {
            Some(Modal::SaveAs(name)) => {
                let mut save = false;
                egui::Modal::new(egui::Id::new("save")).show(ctx, |ui| {
                    ui.heading("Save patch");
                    ui.label("Name:");
                    let r = ui.text_edit_singleline(name);
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    save |= ui.input(|i| i.key_pressed(Key::Enter));
                    ui.horizontal(|ui| {
                        save |= ui.button("Save").clicked();
                        close |= ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                    });
                });
                let name = name.trim().to_string();
                if save && !name.is_empty() {
                    self.patch.name = name.clone();
                    self.s.patches.insert(name.clone(), self.patch.to_json());
                    self.s.selected = format!("u:{name}");
                    self.loaded = self.patch.clone();
                    self.touch("Saved", &name);
                    close = true;
                }
            }
            Some(Modal::Delete(name)) => {
                let name = name.clone();
                egui::Modal::new(egui::Id::new("delete")).show(ctx, |ui| {
                    ui.heading(format!("Delete patch \"{name}\"?"));
                    ui.horizontal(|ui| {
                        if ui.button("Delete").clicked() {
                            self.s.patches.remove(&name);
                            self.s.selected.clear();
                            close = true;
                        }
                        close |= ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                    });
                });
            }
            None => {}
        }
        if close {
            self.modal = None;
        }

        if self.show_audio {
            let mut open = true;
            let mut apply = false;
            egui::Window::new("Setup").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.strong("Panel");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.s.fit, Fit::Width, "Fill the width (scroll up and down)");
                    ui.radio_value(&mut self.s.fit, Fit::Whole, "Show it whole");
                });
                ui.add_space(6.0);
                ui.separator();
                ui.strong("Audio");
                let a = &mut self.s.audio;
                egui::Grid::new("audio-grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Audio system");
                    let cur = a.backend.clone().unwrap_or_else(|| "Default".into());
                    egui::ComboBox::from_id_salt("backend").selected_text(cur).show_ui(ui, |ui| {
                        if ui.selectable_label(a.backend.is_none(), "Default").clicked() {
                            a.backend = None;
                            a.device = None;
                        }
                        for b in &self.backends {
                            if ui.selectable_label(a.backend.as_deref() == Some(b), b).clicked() {
                                a.backend = Some(b.clone());
                                a.device = None;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Output");
                    let cur = a.device.as_ref().and_then(|d| self.devices.iter().find(|x| &x.id == d)).map_or("Default".into(), |d| d.label.clone());
                    egui::ComboBox::from_id_salt("device").width(320.0).selected_text(cur).show_ui(ui, |ui| {
                        if ui.selectable_label(a.device.is_none(), "Default").clicked() {
                            a.device = None;
                        }
                        for d in &self.devices {
                            if ui.selectable_label(a.device.as_deref() == Some(&d.id), &d.label).clicked() {
                                a.device = Some(d.id.clone());
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Input (looper)");
                    let cur = a
                        .input
                        .as_ref()
                        .and_then(|d| self.inputs.iter().find(|x| &x.id == d))
                        .map_or("None".into(), |d| d.label.clone());
                    egui::ComboBox::from_id_salt("input").width(320.0).selected_text(cur).show_ui(ui, |ui| {
                        if ui.selectable_label(a.input.is_none(), "None").clicked() {
                            a.input = None;
                        }
                        for d in &self.inputs {
                            if ui.selectable_label(a.input.as_deref() == Some(&d.id), &d.label).clicked() {
                                a.input = Some(d.id.clone());
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Sample rate");
                    let cur = a.sample_rate.map_or("Device default".into(), |r| format!("{r} Hz"));
                    egui::ComboBox::from_id_salt("rate").selected_text(cur).show_ui(ui, |ui| {
                        ui.selectable_value(&mut a.sample_rate, None, "Device default");
                        for r in [44100, 48000, 88200, 96000] {
                            ui.selectable_value(&mut a.sample_rate, Some(r), format!("{r} Hz"));
                        }
                    });
                    ui.end_row();
                    ui.label("Buffer");
                    let cur = a.buffer.map_or("Default".into(), |b| format!("{b} samples"));
                    egui::ComboBox::from_id_salt("buffer").selected_text(cur).show_ui(ui, |ui| {
                        ui.selectable_value(&mut a.buffer, None, "Default");
                        for b in [64, 128, 256, 512, 1024, 2048] {
                            ui.selectable_value(&mut a.buffer, Some(b), format!("{b} samples"));
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    apply = ui.button("Apply").clicked();
                    if ui.button("Refresh devices").clicked() {
                        self.devices = audio::outputs(self.s.audio.backend.as_deref());
                        self.inputs = audio::inputs(self.s.audio.backend.as_deref());
                    }
                });
                ui.add_space(4.0);
                match (&self.audio, &self.audio_error) {
                    (Some(r), _) => ui.label(format!("Running: {}", r.desc)),
                    (None, Some(e)) => ui.colored_label(FOCUS, e),
                    _ => ui.label("Off"),
                };
                ui.small("Smaller buffers respond faster but need more CPU headroom. Higher sample rates cost more CPU for no audible gain.");
            });
            if apply {
                self.devices = audio::outputs(self.s.audio.backend.as_deref());
                self.inputs = audio::inputs(self.s.audio.backend.as_deref());
                self.start_audio();
            }
            self.show_audio = open;
        }
    }
}

impl Cx<'_> {
    /// Report a touch from code that handles its own keys.
    pub fn touch_lcd(&mut self, name: &str, value: &str) {
        *self.touch = Some(Touch {
            name: name.into(),
            value: value.into(),
            changed: true,
        });
    }
}
