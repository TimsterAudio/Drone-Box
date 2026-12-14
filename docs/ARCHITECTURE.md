# Architecture (native app)

How the native Drone Box is put together. The browser version's own notes are in `browser/docs/ARCHITECTURE.md`; the sound described there is the sound this engine reproduces.

## Layout

| Path | What's there |
|---|---|
| `crates/drone-core/` | The sound and the patch format. Plain Rust: no UI, no audio devices. |
| `crates/drone-core/src/patch.rs` | The patch (`Patch`), loading any JSON the browser's way, the factory patches, Random |
| `crates/drone-core/src/engine.rs` | The engine: `Params`, `Engine::set_params / play / stop / set_solo / set_reverb / set_expr / key_on / key_move / key_off / tick` |
| `crates/drone-core/src/keys.rs` | The Keys synth: four voices (osc → drive → biquad / ladder → pressure → envelope → pan) and its LFO |
| `crates/drone-core/src/fx.rs` | The effects bank: the six effects, their settings (`FX_KINDS`), checking a patch's `fx`, `FxParams` and `FxBank` |
| `crates/drone-core/src/transport.rs` | The Transport: the clock the sequencer and the looper share (tempo or free time, bars) |
| `crates/drone-core/src/params.rs` | The parameter registry: every control that can move by itself (stable id, panel name, range), with `get` / `set` on the patch and `apply` on `Params` |
| `crates/drone-core/src/seq.rs` | The sequencer: the patch's `sequencer` (checking it, compiling it to `SeqData`) and the `Sequencer` the engine plays it with |
| `crates/drone-core/src/looper.rs` | The looper: `LoopBuf` (shared two-layer audio), tracks, overdub and undo, sync, and a WAV writer |
| `crates/drone-core/src/expr.rs` | The expression plates' offsets: their layout (`ExprVals`) and the browser's key names |
| `crates/drone-core/src/dsp/` | Building blocks: wavetables and the oscillator, noise, biquad (Web Audio's formulas), ladder, LFO, delay line, convolver (the reverb), compressor (the limiter), `Smooth`, random generators |
| `crates/drone-core/src/golden.rs` | Offline renders and their analysis, matching `browser/tests/golden.js` |
| `crates/drone-core/tests/golden.rs` | The golden-render test, against `tests/golden.json` |
| `src/audio.rs` | Sound out (and the looper's input) through cpal, the command queue, the garbage queue, shared state, the reverb builder |
| `src/ui/app.rs` | The panel: state, saving, every section, the Save / Delete prompts and the Setup window (the panel's fit, and the audio) |
| `src/ui/controls.rs` | Knobs, faders and LED-key rows bound to patch values, with legends and readouts |
| `src/ui/widgets.rs`, `theme.rs` | The panel hardware, looks and colours: re-exports of TAW-Panel's Box looks (`taw_panel::widgets`, `taw_panel::theme`), pinned to a commit in `Cargo.toml`. Change them in TAW-Panel, release a version there, then move the pin |
| `src/ui/monitor.rs` | Scope, spectrum and meter levels |
| `src/ui/fxwin.rs` | The Effects window: the flowchart and the six slots |
| `src/ui/seqloop.rs` | The panel's side of the sequencer and looper: sending, mirroring lanes onto the knobs, recording, loop buffers, the looper's settings |
| `src/ui/seqview.rs`, `loopview.rs` | The Sequencer and Looper sections of the Play view |
| `src/ui/perf.rs` | The Play view's Performance block: the plates and the Keys, their drawing, and mouse, touch and keyboard playing |

**Pop-out windows** are egui immediate viewports (`DroneApp::popout`). egui's zoom is shared by every window, so a pop-out draws its section on a layer with its own transform (`Context::set_transform_layer`), scaled to fit the window; `perf::Space` maps window positions to design coordinates for gestures, and egui maps them for the knobs and menus. The Effects window works the same way (`DroneApp::fx_window`). Each window's place and size are saved (`WinRect`) in the window system's units, not egui's zoomed points, and applied only when the window opens: a builder that changed every frame would keep resizing it. The zoom used to convert them is the one at opening (`WinRect::opening`): opening another pop-out re-zooms the panel, and a builder built from the new zoom would move the window. The transformed layer is `Order::Middle`, not `Background`: the window's own root layer is a Background layer, and when it sorted above ours its hover-only rect stopped egui's hit test, so a patch of keys at the top-left ignored clicks. `Ui::rect_contains_pointer` doesn't see these layers (egui's `layer_id_at` only finds Areas); `seqview::pointer_over` does the check by hand.

The browser version (fixes only) and its tests are in `browser/`.

## Signal flow

The same graph as the browser's Web Audio one, computed one sample at a time in `Engine::tick()`:

```
6 × osc → level → pan ─┐
noise → level → pan ───┴ bus (×0.22) → filter (biquad or ladder, crossfaded) → amp (tremolo) → swell ─┬─ dry ───────────┐
                                                                                                      ├─ delay ⟲ tone ──┤
                                                                                                      └─ reverb ────────┤
                                                                          sum → master → limiter → out ◄────────────────┘
```

With effects (`crates/drone-core/src/fx.rs`), the drone (after the swell) and the Keys each run through the slots set to their input before they reach the Delay, Reverb and dry sum, and the Mix slots process the sum before the master:

```
drone → [Drone and Both slots] ─┐                     ┌─ dry ─────┐
                                ├─ delay / reverb sends ┼─ delay ───┼─ sum → [Mix slots] → master → limiter → out
keys  → [Keys and Both slots] ──┘                     └─ reverb ──┘
```

- **The effects bank** (`FxBank`): six slots in order. A slot on Both runs two copies of its effect (one per input) with one shared sweep, so the drone and the Keys stay apart for the Dry plate. Every slot's delay lines (up to 2.1 s of tape, 50 ms for chorus and flanger) for both copies are allocated in `FxBank::new`, so changing an effect or its input never allocates on the audio thread; a slot that changes effect or input, or comes back on, starts clean. On/off is a 20 ms fade; settings glide (the tape's time slowly, like a tape machine). An empty or switched-off bank is skipped altogether, so the golden renders are untouched. A full bank costs about 1.7% of one core at 48 kHz.

- **Oscillators** read band-limited wavetables (one table per octave band, built at the device's sample rate) with fold and FM. FM runs in a ring: each oscillator is modulated by the one before it, and OSC 1 by OSC 6.
- **LFOs** add to filter detune (cents), oscillator detune, the amp gain or the pans (odd and even oscillators move opposite ways), as in the browser. A synced LFO (native only; `sync` and `div` in the patch) takes one cycle every `LFO_DIV_BEATS[div]` beats: while the Transport plays its phase is set from the beat every sample (`Lfo::at`, the saw half a cycle on so its drop lands on the beat), and while it's stopped it ticks freely at the tempo's rate. Its output goes through a one-pole de-click (`SYNC_DECLICK`, 1.5 ms) so the saw's drop and the square's edges don't click; free LFOs skip it, so they stay as in the browser.
- **Drift** is a random walk every 150 ms per oscillator.
- **Delay:** Chromium delays a feedback loop by one 128-sample render quantum, so the browser's echoes repeat every *time + 128 samples*. The engine keeps that (`LOOP_QUANTUM`), so echoes fall in the same places.
- **Reverb:** the browser's generated impulse (noise that darkens as it decays), normalised as Web Audio's ConvolverNode does it, through a zero-latency partitioned convolver. The first 128 samples are convolved directly; levels of 128 to 16384-sample blocks cover the rest. The longest level's work is spread over the next block, so there are no CPU spikes. A new decay builds a new convolver on a worker thread (200 ms after the knob stops), which is swapped in whole.
- **Limiter:** the static curve and make-up gain of Chromium's DynamicsCompressor (threshold −6 dB, knee 6, ratio 12), with a simple attack/release envelope.
- **Gating:** oscillators and the ladder run only while the drone plays or fades out; the convolver skips its work once its input has been silent for longer than the impulse. A Keys voice runs only while its note is held or releasing.
- **The Keys** join after the swell, so they sound with the drone stopped; they feed the delay and the reverb with the drone, and go straight to the mix. Each voice: wavetable → drive (Web Audio's waveshaper curve, tanh(4x)) → biquad and ladder, crossfaded → pressure → envelope; one Keys LFO moves every voice's pitch and filter, and the shared tremolo. A note takes a free voice or steals the oldest (gliding from where it was). The panel keeps the notes: which are held, latched or waiting for a voice, and which come back when one frees up, as the browser does; the engine reports which ids have voices (`Shared::key_voices`).
- **The plates** don't change the patch: the panel works out every plate's offsets (`perf.rs`, the browser's `exprContrib`) and sends them as one `ExprVals`; the engine glides each offset with its own time constant and adds it to the drone's parameters (clamped to their ranges, as Web Audio does).

### Sequencer and looper

Both run **in the engine**, on the audio thread, sample by sample: they keep time whether or not the panel is drawing (a minimised window, a busy computer), and the same engine could later run inside a plug-in host. They share one clock, the **Transport** (`transport.rs`): beats at a tempo, or one a second in Free time, four to a bar. Later, a host's transport or MIDI clock can drive it from outside.

- **The parameter registry** (`params.rs`) lists every control that can move by itself: an id that's saved in patches (`filter.cutoff`, `osc3.level`, `fx2.tape.time`), the name the panel reports when it's touched, its range, and how to read and write it in a `Patch` and how to apply it to `Params` (without allocating). A test checks the two paths agree for every parameter. Sequencer lanes use it now; plug-in automation and MIDI learn are meant to use the same list.
- **The sequencer** (`seq.rs`): the panel compiles the patch's `sequencer` into `SeqData` (plain data) whenever it changes and sends it (`Cmd::Seq`); the old one comes back through the garbage queue. Each sample the `Sequencer` moves on by the Transport's step, starts and ends notes (they go straight into the Keys synth, with ids that have the top bit set, so they never clash with the panel's), and every 64 samples reads its lanes. A lane's value is applied over the panel's settings (`Engine::set_params` keeps the panel's as `base`, and while the sequencer plays re-applies the lanes on top), so a lane keeps hold of its control. A hand on a control sends `Cmd::SeqHold`, and the lane stands back for 0.4 s. On Stop, notes end and the controls stay where their lanes left them (the panel has already copied the values into the patch).
  - A note can carry moves (`m`: beats in, cents from its pitch, pressure), what the hand did while holding it; the `Sequencer` sends them as `NoteMove` events and the engine slides the voice (`key_move`).
  - **Plates** are registry parameters too (`plate.filter.on`, `.y`, `.x`; `Target::PlateOn/PlateY/PlateX`), but they aren't in the patch: they only ever come from lanes, into `Params::plates`. The plate maths lives in `expr.rs` (`contrib`, `PlateMixer`), used by both sides: the panel turns your hands into offsets (`Cmd::Expr`, as before), and the engine turns the sequencer's plates into offsets of its own and glides to the sum (`push_expr`). A hand on a plate sends `SeqHold` for its three parameters, and the engine puts that plate back to the panel's (released) at once.
  - `drone.play` (Play / Stop) and `reverb.decay` are registry parameters that `Params` can't hold: the engine plays or stops when the `drone.play` lane moves (the panel follows the lane), and the panel builds a new reverb when a mirrored decay settles.
- **The looper** (`looper.rs`): up to eight tracks (the panel shows four). Each records the synth (the mix after the effects, without the loops) or the audio input, and adds its loop before the master volume and limiter. A track's audio is a `LoopBuf`: two layers of stereo samples, stored as atomics so the panel can draw and export them while the engine plays. The panel allocates it (`Cmd::LoopBuffer`) the first time a track records; a cleared track's buffer comes back through the garbage queue. An overdub writes the old sound times the decay plus the new into the *other* layer, reading the part not yet reached from the current one; when it ends early, the rest is copied across 16 frames a sample; then the layers swap, so undo and redo are instant swaps back. Sync: **Master** (the first loop sets the length; later ones round to a multiple, a half or a quarter of it), **Bars** (start and end on the Transport's bar lines while it runs) or **Free**. Recordings from the input are moved earlier by the input's latency.
- **The audio input** (`audio.rs`) is its own cpal stream on the output's host, at the output's sample rate; its callback pushes frames into a ring that the output callback reads one frame per frame (skipping ahead if the two devices' clocks drift apart). The latency recordings are moved by is the two streams' delays (from their timestamps) plus the frames waiting in the ring, plus an offset you can set.

The panel's side (`seqloop.rs`): it mirrors the values the lanes hold (`Shared::lanes`) into the patch while the sequencer plays, so the knobs move; and while recording it writes what you touch into the current pattern (touch automation: from where you took hold of a control to where you are, a point every 40 ms at most, tidied when recording stops) and the Keys notes you play (quantised), with their moves (one every 30 ms at most), and the plates (`SeqLoop::plates`, every frame). **Take** (`SeqLoop::take`): while Rec and Take are on and it plays, the pattern is stretched to `seq::MAX_LEN` (2048 beats), and when the take ends it's cut to the bar after where it got to.

## Panel and engine

The panel owns the `Patch`. Each frame it draws the controls (which change the patch), builds `Params::from_patch()` and sends `Cmd::Params` if anything changed. Loading a patch sends `Cmd::Params(.., true)`, so pitches jump instead of gliding while the drone is stopped, and clears Solo.

Playing sends `Cmd::KeyOn / KeyMove / KeyOff` and `Cmd::Expr`. Commands go through a lock-free `rtrb` queue into the output callback, which applies them before computing the next buffer. Nothing in the callback allocates or frees: `Params` is plain data, a new reverb arrives already built, and the old one goes back through the garbage queue.

The callback copies its output into a third queue for the Monitor, and raises the per-channel peaks in `Shared` for the meters.

## Patch format

The same JSON as the browser version (see `browser/docs/ARCHITECTURE.md`, "Patch format"). `Patch::from_value()` follows the browser's `normalize()` exactly: it merges whatever comes in onto `default_value()` field by field, only where the type matches, checks sequencer patterns with `clean_pattern()` and clamps Keys tuning. So patches from any browser version, partial files and damaged files all load.

`sequencer` (the native sequencer, 0.8) is native only, like `fx`: `seq::normalize()` checks it (eight patterns; notes and points clamped and sorted; lanes for parameters this version doesn't know are kept). The browser version's own `seq` stays as it was loaded and is saved back untouched, so nothing is lost either way; it isn't played natively.

`fx` (the effects bank) is native only: `fx::normalize()` checks it (unknown effects become empty slots, settings are clamped, missing ones take their defaults), and the browser version ignores it. The engine's `Params` take what they need from `keys` (`KeysParams`) and `fx` (`FxParams`); octave, scale and tuning only change the pitches the panel sends (and the sequencer's, which the engine works out the same way from `Params::key_hz`).

## Saving

eframe's storage (`app.ron` in the user's data folder: `~/.local/share/drone-box` on Linux, `%APPDATA%\drone-box` on Windows) holds `Saved`: the panel and knob styles, the audio settings (output and the looper's input), the looper's settings, the patch on the panel, your saved patches (as patch JSON) and the menu's selection. Export and Import write and read `.dronebox.json` files; dropping a file on the window, or passing it on the command line, imports it.

## Testing

- `cargo test --workspace`: patch loading and saving, the DSP blocks (biquad responses, convolver against direct convolution, wavetables, the mulberry32 generator against JavaScript), the engine (play / stop / fade, mute and solo, extreme and random settings stay finite and bounded), and the golden renders.
- **Golden renders:** `browser/tests/golden.js` renders each factory patch, and some Keys and plate scenarios, for 16 s in the browser's real engine, offline, with drift off, oscillators starting at phase 0 and the reverb impulse from a seeded mulberry32. Each case is rendered three times; it writes the mean loudness and third-octave spectrum (10–16 s), and how far the runs were apart, to `crates/drone-core/tests/golden.json`, with each scenario's full patch, notes and plate offsets. The Rust tests render the same way and must match within 1 dB of loudness and 3 dB per band, plus the browser's own spread (only Metallic FM's feedback ring varies). Regenerate the reference only if the browser version's sound changes on purpose.
- `cargo run --release -p drone-core --example variants -- file.json` renders the Init patch with changes and prints each one's loudness, for comparing parts of the engine with the browser.
- **Screenshots** (no display needed):
  ```sh
  Xvfb :99 -screen 0 1920x900x24 & export DISPLAY=:99
  WINIT_UNIX_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1 target/debug/drone-box &
  W=$(xdotool search --name "Drone Box" | head -1); xdotool windowmove $W 0 0 windowsize $W 1920 900
  import -window root shot.png
  ```
  `xdotool` can click and drag at design coordinates when the window is 1920 × 900. Without a sound card, point ALSA's default at the `null` device to run the audio path.
