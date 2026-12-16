# Roadmap

This is where Drone Box is heading, and the to-do list that keeps it on track. It's a plan, not a promise: items move, merge or get dropped as the instrument takes shape.
- When something ships, tick it here and record it in [CHANGELOG.md](CHANGELOG.md).
- New ideas go in the right section, or in **Ideas parking lot** if they don't fit yet.

**Where we are:** v0.5.0 is the last browser version (in `browser/`, fixes only). The native app is under way: **steps 1 and 2 are done** (the engine, the full panel with nine looks and fifteen colour themes, the Keys and the expression plates, all checked against the browser's sound), released as the first native version, **v0.6.0** (2026-11-30), for testing before step 3. **v0.7.0** (2026-12-01) adds what testing asked for: an effects bank, two-octave and piano Keys, and windows that remember their place. **v0.8.0** (2026-12-02) adds the sequencer and the looper.

**Up next, in order:**
1. **Going native, step 3:** sequencer, Monitor window, the Perform view; then the native v0.8.0
2. Step 4: the looper (Stage 6), the reason for going native
3. Then the rest of Stage 3 (Setup window, Swarm, XY pad), Stage 4 (modulation) and Stage 5 onward, all in Rust

---

## Now: the test round (v0.2.0, continuing with v0.3.0)

- [ ] Hand out the release zip and the tester checklist (`testing/Drone Box Test Checklist.html`)
- [ ] Collect reports. Log each problem as a GitHub issue (bug or idea).
- [ ] Fix anything that blocks testing, as patch releases (v0.3.x)
- [ ] Hand testers v0.3.0 and its updated checklist (Keys and windows sections)
- [ ] Gather the "what would you want next?" answers, and adjust this roadmap

## Going native: Drone Box in Rust

**Decision (November 2026):** v0.5.0 is the last browser version. Drone Box becomes a **native desktop app written in Rust**, in this repository, so its history shows the whole evolution. This replaces the October plan (a Rust engine compiled to WebAssembly, then a Tauri app around the HTML panel; kept below for the record).

**Why:** browser audio limits buffer size, drivers (no ASIO), thread priority and device choice, and its garbage collector can cause dropouts. v0.3.0 showed how close to those limits the heavier features (looper, granular, Swarm, oversampling) would run, and the looper needs dependable audio input. EQ Box (TimsterAudio/eq-box) has since proved the native stack, including Drone Box's knobs, faders and LED buttons drawn in egui, so a full native port is now the shorter road.

**The stack** (as EQ Box):
- **Rust**, with the panel in **egui** (via eframe), drawn natively; no web view or browser
- audio through **cpal**: ASIO and WASAPI on Windows, ALSA / PipeWire / JACK on Linux, CoreAudio on macOS (untested at first); device and buffer size choice
- **one folder, no install:** a single executable with the fonts and icon built in; GitHub Actions build the Windows and Linux packages and publish the release

**Rules carried over:**
- **Every control is reachable in every view.** Views add to the panel; they never take a control away. (The browser's Play view used to hide the drone's LFOs; fixed in 0.5.0, and now a design rule.)
- **Saved patches keep working.** The native app reads and writes the same patch JSON, sequences included, so presets and exported `.dronebox.json` files carry over. Patches saved only in the browser need one Export, then Import.
- **The engine is free of panel code**, and real-time safe: no locks, allocation, file I/O or logging in the audio callback.
- **It sounds the same.** Golden renders: the factory patches rendered offline by the browser version are the reference, and the native engine's renders are checked against them in the tests.

**The repository:** the browser version is in `browser/` (with its launchers, user guide, checklist and smoke test) and keeps working from there. The Rust workspace sits at the root, with its own `CLAUDE.md` and `docs/`.

### Step 1: Engine and the full panel ✅
- [x] Cargo workspace: an engine crate (`drone-core`: plain Rust, unit tested) and the app crate; CI with fmt, clippy, tests and release builds on Linux and Windows, plus the browser version's smoke test
- [x] The engine: six wavetable oscillators (with Drift, Fold, FM), noise, the filters (including the ladder), two LFOs, Swell, delay, reverb (zero-latency partitioned convolution), limiter; smoothed parameters throughout
- [x] Golden renders from the browser version, and a test comparing against them (within 0.4 dB loudness and 1.8 dB per band at the start)
- [x] The whole panel in egui at the 1920 × 900 design size, scaling to fit the window; Black and Silver panels; Colour and Pointer knobs; Monitor
- [x] Presets, Random, Save, Delete, Export and Import, in the same patch format (Keys, plates and sequences kept on the round trip)
- [x] Audio settings: system, device, buffer size, sample rate
- [x] Panel themes (13), with displays and LEDs to match: Black, Silver, Walnut, Midnight, Ember, Ivory, Bronze, Maple, Prism, Slate, Gold, Cobalt, Mint
- [x] Looks (9) that change the hardware as well as the colours, from the reviewed mock-ups (`docs/looks-review.html`): Panel, Blue Line, Walnut, Rocker, Patchbay, Mocha, Prism, TAW Linen, TAW Graphite. Built in TAW-Panel 0.6 so the other Box instruments can have them; the colour themes go on any look, and Linen and Graphite joined them
- [ ] ASIO builds for Windows (the `asio` feature exists; it needs the SDK in CI, as EQ Box does)
- [ ] A CPU check on real hardware: the engine renders about 40× faster than real time in release builds, but measure it in the app at small buffers

### Step 2: Keys and expression plates ✅
- [x] The Keys synth (1–4 voices, its filter and LFO, Latch, Tune, scales, computer keys)
- [x] The nine expression plates, with their targets, Spring / Hold and Swell
- [x] The Play view: the Performance block under the panel, with Controls, Expression and Keys tabs
- [x] Mouse, pen and multi-touch playing; the computer keyboard plays the Keys
- [x] Golden renders for the Keys and the plates (four Keys and two plate scenarios), and each case rendered three times in the browser, so the test allows for the browser's own run-to-run variation (an FM feedback ring, in Metallic FM)

### Released: v0.6.0, the first native Drone Box (2026-11-30)
- [x] A release workflow for the native app (Linux and Windows packages, as EQ Box's): a new version in `Cargo.toml` on `main` publishes it
- [x] Release v0.6.0: steps 1 and 2, released early at the user's request so the native app can be tested before step 3

### Released: v0.7.0, from testing v0.6.0 (2026-12-01)
- [x] The Expression and Keys windows (and the Effects window) remember their size and place
- [x] Keys: two octaves, and a piano keyboard layout, both optional
- [x] The native user guide, *Drone Box for Dummies* for v0.7.0
- [x] An effects bank: six slots (chorus, flanger, phaser, tape delay, drive, tremolo), each on the drone, the Keys, both or the whole mix, in its own window with a flowchart of the signal path

### Step 3 (and 4): Sequencer and looper (released as v0.8.0, 2026-12-02; the rest below follows)
Started 2026-12-02. The two are separate modules in the engine (`seq.rs`, `looper.rs`) sharing one clock (`transport.rs`), with a parameter registry (`params.rs`) that plug-in automation and MIDI learn can use later. The native sequencer is its own design (not a port of the browser's): patches keep the browser's `seq` untouched.
- [x] The sequencer, in the engine, with sample-accurate timing: eight patterns of Keys notes and control lanes, Tempo or Free time, Chain and queued switching, quantise, touch-automation recording, editing on a timeline
- [x] The looper (step 4, brought forward): see Stage 6
- [ ] Plate gestures in the sequencer (the browser's sequencer recorded them)
- [ ] Sequencer and Looper in their own windows, and an always-on-top Performance window; Monitor in its own window
- [x] Monitor (scope, spectrum, meters), in the panel (step 1)
- [ ] The Perform view and pop-out windows, including an always-on-top Performance window and Monitor (the Play view came with step 2)
- [x] A native user guide (v0.7.0)
- [ ] A native tester checklist
- [ ] Release v0.8.0

### Step 4: The looper
- [x] Stage 6 (below), with audio input and latency compensation: started in v0.8.0

### Later, once native
- [ ] Drone Box as a **plugin** (VST3 / CLAP, via nih-plug) inside a DAW
- [ ] Use more than one CPU core for heavy parts (granular, many loop tracks)
- [ ] MIDI in (keyboards and controllers for the Keys, plates and knobs)
- [ ] **MIDI file import into the Sequencer:** load a standard MIDI file (`.mid`, type 0 or 1) into a pattern as Keys notes, with velocities as pressure. Choose the track or channel, and whether the drone's root follows the file's key; the tempo comes from the file or keeps the patch's; notes outside the Keys' range fold into it by octaves; pitch bends become slides (as the sequencer already records). The pattern's length rounds up to whole bars. Export of a pattern to a MIDI file could follow.

<details><summary>The October 2026 plan (superseded)</summary>

#### Engine pathway: from browser audio to a native engine

**Decision (October 2026):** Drone Box will move its sound engine out of the browser in stages, toward a desktop app with a native (Rust) audio engine, keeping the current panel as the UI. It's mainly for one player (the author), so the goal is the best instrument, not the widest reach: project rules ("one file, no build step") may change on the way, as noted below.

**Why:** browser audio limits buffer size, drivers (no ASIO), thread priority and device choice, and its garbage collector can cause dropouts. v0.3.0 showed how close to those limits the roadmap's heavier features (looper, granular, Swarm, oversampling) would run. A native engine removes them.

**The seam it builds on:** the panel never makes sound itself. It changes `patch` and calls `engine.apply…()`, `play()`, `stop()` and `keyOn()`/`keyOff()`. Each phase keeps that seam and makes it cleaner, so the engine can be swapped without rebuilding the panel.

#### Phase 0: Harden the browser engine (v0.3.x, now)
- [x] Gate silent DSP, block-rate maths, no allocation in worklets, a 48 kHz cap, and the footer audio readout (v0.3.1)
- [ ] A **performance budget** in the smoke test: render a worst-case patch offline and fail if it costs more than an agreed share of a core, measured against a reference task so it works on any machine
- [ ] Rules for new DSP in `CLAUDE.md`: gated when silent, block-rate parameters, no allocation, benchmark before and after
- [ ] **Audio buffer** choice (Low / Normal / Safe), and an **Eco mode** offered when dropouts are detected
- [ ] A "Check performance" button (Setup window): renders the current patch offline and reports its cost on this machine

*Exit check:* the heaviest factory patch with four Keys runs clean on the reference Windows machine, and the smoke test guards the budget.

#### Phase 1: A clean engine interface (small; do soon)
- [ ] Document the **engine API** in `ARCHITECTURE.md`: everything the panel may call or read
- [ ] Stop the panel reaching into Web Audio internals. Today it reads `engine.ctx`, the three analysers, `keyMap`, `ready` and `dsp` directly. Replace them with engine methods:
  - `status()`: running / fading / stopped, sample rate, latency, dropouts, mode
  - `scope(buf)`, `spectrum(buf)` and `levels()` for the Monitor and meters
  - `notesSounding()` for the Keys glow and the KEYS status
- [ ] A **patch format version** field (from the backlog), ahead of any changes the new engine needs
- [ ] **Golden renders:** offline renders of the factory patches saved as reference spectra, so a new engine can be checked against the current sound

*Exit check:* the panel uses only the documented API; the smoke test and golden renders pass.

#### Phase 2: DSP in Rust, running in the browser as WebAssembly (before Stage 5)
- [ ] Set up a Rust DSP crate, compiled to WebAssembly and run inside one AudioWorklet
- [ ] Port the custom processors first (oscillator, ladder, noise), behind the same parameters; check them against the golden renders
- [ ] Then move the built-in Web Audio parts (filters, delay, reverb, panning, mixing) into Rust as well, so the whole sound engine is one Rust graph in one worklet
- [ ] New DSP from here on (Stage 5 effects, Swarm, oversampling) is written once, in Rust
- [ ] **Rule change:** the *source* gets a build step (Rust and wasm-pack, plus a script that embeds the compiled engine as base64). The *shipped* browser version stays one self-contained, offline HTML file. CI builds it on every push.
- [ ] Retire the "basic mode" fallback (non-worklet browsers), or keep a minimal one; decide then

*Exit check:* the browser version runs the Rust engine, sounds the same (golden renders), and costs less than the JavaScript engine.

*Why before Stage 5:* Stage 5 is the DSP-heavy stage (new reverb, tape delay, shimmer, chorus). Doing Phase 2 first means writing those once, in Rust, instead of in JavaScript and again later. Stage 4 (modulation) is mostly control-rate, so it can come first.

#### Phase 3: Desktop app (Tauri + native engine)
- [ ] A Tauri app for Windows, macOS and Linux: the existing panel as the UI, the same Rust engine running natively, connected through Tauri commands and events in place of Web Audio
- [ ] Native audio I/O (`cpal`): choice of device and **buffer size**; **ASIO** on Windows, CoreAudio on Mac, ALSA / PipeWire / JACK on Linux; multichannel outputs
- [ ] Audio **inputs** with known latency (needed by the Stage 6 looper)
- [ ] Installers built by GitHub Actions for all three systems
- [ ] Code signing: optional while it's for personal use (unsigned apps can be allowed on your own machines); revisit if it's ever shared widely
- [ ] The browser version continues from the same Rust engine (WebAssembly), as a no-install option

*Exit check:* all factory patches play on the desktop app at a lower latency than in the browser, on Windows and one other system.

#### Phase 4: Optional extras once native
- [ ] Drone Box as a **plugin** (VST3 / CLAP, via nih-plug) inside a DAW
- [ ] Use more than one CPU core for heavy parts (granular, many loop tracks)

</details>

---

## Stage 1: Drone box (v0.1.0) ✅

- [x] Six oscillators with just-intonation intervals, detune, drift, level, pan, mute and solo
- [x] Filter, two LFOs, swell envelope
- [x] Delay and reverb
- [x] Meters, scope, spectrum
- [x] Patches: presets, save, randomize, export/import
- [x] Jupiter-style hardware panel (Black / Silver)

## Stage 2: Movement and texture (v0.2.0, part 1 done) ✅

- [x] Oscillators written as AudioWorklets, with band-limited wavetables (no aliasing)
- [x] Ladder filter with drive
- [x] FM between oscillators (each one modulated by its neighbour)
- [x] Wavefolder
- [x] Noise source (white, pink, brown)
- [x] Panel: knob colours by function (Colour or Pointer style), a readout on every control, the 1920×900 layout with fit-to-window scaling
- [x] Stand-alone app-window launchers for Windows, macOS and Linux

## Stage 3: Keys and performance (v0.3.0: Keys and windows; v0.4.0: expression plates)

Keyboard-style playing, inspired by the Elta Solar 42N's touch plates and drone buttons, designed for a mouse first.

**Touch-strip keyboard**
- [x] 12 tall strips, one per just-intonation interval above the root, plus a 13th for the octave
- [x] A new **Keys** section (1–4 voices, mono legato) to play them: wavetable oscillator, attack/release envelope, filter amount, level and pan, sitting over the drone
- [x] Press a strip to start a note, and release it to stop. A **Latch** button holds notes instead.
- [x] Vertical position inside a strip stands in for **pressure**: it controls level and brightness, and changes continuously while held
- [x] Drag sideways across strips to **glide**, with a Portamento knob for the speed. Shift + drag gives a free pitch slide with no scale.
- [x] **Tune mode:** drag a strip up or down to retune it by ±50 cents (the microtonal mode)
- [x] A **Scale** stepped knob (all 12, pentatonic, raga-like sets and so on). Strips outside the scale go dark.
- [x] Computer-keyboard playing: A S D F G H J K L ; ' play the 12 strips, and Z / X shift the octave
- [ ] On touchscreens, two fingers play two notes, and real pressure is used where the device reports it (built, and pen pressure works; needs testing on a real touchscreen)
- [x] A Keys LFO: wave, rate, and depth to pitch (vibrato), filter and level (tremolo)
- [x] A Keys filter: LPF, BPF, HPF or Ladder, with cutoff, resonance and drive
- [ ] A simple arpeggiator (up, down, random; rate synced to an LFO)
- [ ] Let the drone's LFO 1 / 2 drive the Keys too (a Keys destination, or through the Stage 4 matrix)
- [x] LED glow on each strip that follows the note's pressure

**Pop-out windows**
- [x] Monitor in its own window
- [x] Keys in their own always-on-top window (Document Picture-in-Picture, with a popup fallback)
- [x] Panel / Play view switch, with the Keys docked in the Play view
- [x] Windows remember their size, and last session's windows glow ready to reopen
- [ ] A **Setup** window for set-and-forget settings (A4 tune, glide, swell times, master options)
- [ ] Test the always-on-top window on Windows, macOS and Linux by hand

**Drone performance**
- [x] **Expression plates** (v0.4.0): touch plates that shape the drone itself, growing the Solar-style per-oscillator Swell buttons into something more playable. Mock-ups: [Play view](docs/mockups/expression-play-view.png), [Performance window](docs/mockups/expression-performance-window.png), [(a) vs (c)](docs/mockups/expression-a-vs-c.png).
  - Plates: OSC 1–6, plus Filter (sweep), Space (throw into delay and reverb) and Bloom (a per-patch macro). They're brushed metal with an amber glow, so they read differently from the note Keys.
  - Each plate is a small XY surface:
    - **Press / release** starts and ends the gesture (an oscillator plate can swell its oscillator in)
    - **↕ height** is the main amount, absolute (top is full)
    - **↔ sideways** is a second amount, relative to where you pressed, so it's good for bipolar controls like bend, detune or pan; it can be set to Off
    - **Pressure** where a pen or touchscreen reports it
    - Two chips on each plate pick the ↕ and ↔ targets; they're saved with the patch.
  - **Release behaviour:** Spring (return on release) is the default; Hold keeps plates where you leave them (tap to let go, or Clear). Attack and Return times apply to the whole bank.
  - Shipped in v0.4.0: all nine plates with height and sideways controls, the chips, Swell, Spring / Hold, Attack / Return, Clear, and the Keys / Expression / Both tabs in the Play view and the Performance window. Space was strengthened into a dub-style throw (dry duck, sends past the panel's maximum, rising delay feedback).
  - **Layout (decided):** a **Keys / Expr / Both** switch in the Play view, and the same three options in a single **Performance** pop-out window. The browser allows only one always-on-top window, so Keys and plates share it. Plates on each oscillator strip of the main panel (option c) is not preferred, because it grows the panel.
  - Audio cost: negligible. Each plate is a smoothed value added to existing settings, through `Engine.T()`.
  - In the Stage 4 Patch view, each plate becomes patchable sources: Gate, X, Y and Pressure.
  - **To decide after playing:** the default target of each plate (does an oscillator plate swell the level, or only shape it?), and whether Bloom stays a macro.
- [ ] Expression plates, follow-ups:
  - [ ] Settle each plate's default controls and ranges after playing (does Swell stay on by default? is Bloom right as a macro?)
  - [ ] Pen and touchscreen **pressure** as a plate control
  - [ ] A compact Keys mode for Both (only Latch and Voices), so the strips get more width
  - [ ] Plates playable from the computer keyboard (for example, number keys 1–9)
- [ ] A **Swarm** knob on each oscillator: up to 5 detuned copies inside one oscillator
- [ ] An **XY pad** that drives two parameters at once (it becomes a matrix source in Stage 4)

## Stage 4: Modulation

- [ ] Random modulators: sample-and-hold, random walk and smooth random, each with a rate
- [ ] Very long envelopes (seconds to many minutes) as modulation sources
- [ ] **Modulation matrix:** any source to any destination, with an amount for each pairing
  - Sources: LFO 1 and 2, random, envelopes, Keys pressure, XY pad
  - Destinations: any knob or fader
- [ ] Free FM routing: any oscillator can modulate any other, replacing the fixed neighbour ring
- [ ] More LFOs, with phase offset, retrigger and tempo or clock sync
- [ ] Modulation shown on the panel: a moving ring around each knob that's being modulated

**Patch view (for later review)**

A semi-modular patch bay: the modulation matrix drawn as cables. Mock-up: [docs/mockups/patch-view.png](docs/mockups/patch-view.png).
- A third View option: Panel / Play / **Patch**
- **Audio lane:** Oscillators (Pitch, FM, Fold in; Out), Noise, Filter, Swell, Delay, Reverb, Output
- **Modulation lane:** LFO 1 and 2 (with Rate inputs), Random, Slow Envelope, Keys (Pitch, Pressure, Gate), XY pad
- Built-in (normalled) connections shown dotted, so it plays with no cables; a cable into the same input replaces its dotted line
- Orange cables for audio, blue for modulation; output sockets have an inverted label plate
- A **Cables / Matrix** switch: the same connections as a list or a grid, with a cable limit (24?) to keep the audio cost bounded
- Builds on the modulation matrix above: the matrix does the sound, this view draws it
- Open questions:
  - Which sockets? The mock-up has about 40 musically useful ones, not every knob.
  - Where's the amount set: on a small knob at the destination socket (as in the mock-up), or on the cable?
  - What's the cable limit?
  - How do busy patches stay readable: fade all but the hovered cable, or a "hide cables" toggle?

## Stage 5: Effects and space

- [ ] Better reverb: a feedback delay network with size, damping, modulation and freeze
- [ ] Convolution reverb that loads your own impulse responses (stored locally)
- [ ] Tape delay with wow, flutter, saturation and age
- [ ] Overdrive or saturation before the effects (the Solar has one, and it suits drones)
- [ ] Chorus or ensemble
- [ ] Shimmer: reverb with a pitch-shifted feedback path
- [ ] Master EQ (tilt, low cut, high cut)

## Sequencer (v0.5.0) ✅

- [x] Record knob and fader moves, LED buttons, Mutes, expression plates and Keys notes into a pattern, with "touch" overwriting
- [x] Playback on the audio clock (notes scheduled ahead), lanes that pause while you hold their control
- [x] A timeline editor: note grid (add, delete, move, lengthen), lanes (draw, erase, delete, add by hand)
- [x] Patterns A–D with their own lengths, queued switching, Chain; Tempo or Free time; Quantise and Snap; Copy, Paste, Clear, Keep
- [x] Saved with the patch, checked on load
- [ ] Record Keys glides and pressure changes during a note (notes keep their starting pitch and pressure for now)
- [ ] A song mode: patterns in any order, with repeats
- [ ] Per-lane options: smooth or stepped, and a lane on/off switch
- [ ] Undo for recording passes and edits
- [ ] Swing and note probability (gentle variation for long drones)

## Stage 6: The looper

**Decided (October 2026):** the looper is the reason to go native. Recording a mic or instrument in time, holding long takes in memory and saving loops as WAV files are all where the browser is weakest. It's the headline feature of the native Drone Box (Step 4 of **Going native**).


- [x] 4 loop tracks (the engine has room for 8) with record, overdub and undo (and redo) (v0.8.0)
- [x] Half-speed and reverse per track (v0.8.0)
- [x] Per-track decay ("Keep"), so overdubs slowly fade away (v0.8.0)
- [x] Loops locked to a master length or to the sequencer's bars, or free lengths that drift out of phase (v0.8.0)
- [x] Recording from the synth and from mic or line input, with latency compensation (measured, plus an offset) (v0.8.0)
- [x] Per-track level and pan (v0.8.0)
- [x] WAV export of each loop (v0.8.0)
- [ ] WAV export of the whole session (a mixdown), and importing a WAV into a track
- [ ] A latency test (a click out, measured back in) to set the input offset exactly
- [ ] Loops kept between runs (saved as WAVs beside the settings)

## Stage 7: More ambitious

- [ ] Granular processing of loops and samples
- [ ] A generative **Evolve** mode, where the patch slowly mutates itself within limits you set
- [ ] Scenes or snapshots, with slow morphing between them
- [ ] A fully free modular (add any number of modules, patch anything): **parked**. It's a different instrument with open-ended audio cost; the Stage 4 Patch view covers patching within fixed modules.
- [ ] Web MIDI: MIDI learn for any control, and notes in to the Keys section (Chrome, Edge and Brave only)
- [ ] Multichannel output for audio interfaces with more than two outputs
- [ ] A real installed app: now the native Rust app (**Going native**, above)

---

## Backlog: panel and usability

- [ ] **Record the output to a WAV file:** a record button for the master output. This would also help testers share what they hear.
- [ ] Undo and redo of control changes
- [ ] A/B compare of two patch states
- [ ] Preset browser with categories, favourites and notes on each patch
- [ ] Randomize per section, and a lock on sections you don't want randomized
- [ ] Initialise one section without touching the rest
- [ ] Mouse-wheel control on knobs (needs a way not to hijack page scrolling, for example only while hovering with a modifier key)
- [ ] An exclusive solo option (one oscillator at a time)
- [ ] An in-app help overlay: what each section does, plus the keyboard shortcuts
- [ ] Better touch support on tablets: bigger hit areas, and no accidental page zoom
- [ ] Accessibility review: screen-reader labels, focus order, contrast
- [ ] Check the knob colours for colour-blind users, and add a shape or label cue if needed
- [ ] Output device selection where the browser allows it

## Backlog: sound engine

- [ ] 2× oversampling for the wavefolder and ladder, to remove aliasing at extreme settings
- [x] An audio readout: sample rate, latency, and dropouts where the browser reports them
- [ ] A real audio-load meter (how close the audio thread is to running out of time)
- [ ] Handle the audio device or sample rate changing while playing
- [ ] Cache generated reverb impulses so decay changes are instant
- [ ] Limiter options: off, soft or hard; show gain reduction on the meter

## Backlog: platform, release and process

- [ ] Test on Firefox and Safari, and note any differences in the README
- [ ] Test on macOS and Linux with the launchers (so far only Windows has been tested by hand)
- [ ] Bring the default-browser and encoded-address launcher fixes to **Spool** (in Spool's own repo)
- [ ] A patch format version field, for future migrations
- [x] Publish releases automatically: the Release workflow builds the zip, tags the version and creates the GitHub release when a new `VERSION` reaches `main`
- [ ] Keep the tester checklist up to date with each release
- [x] A user guide: `Drone Box User Guide.html` ("Drone Box for Dummies"), shipped in the release zip. Keep it in step with each release.

## Known issues

- High Fold settings can add some harshness (aliasing), because the wavefolder isn't oversampled yet.
- FM always goes from the previous oscillator to the next (OSC 6 modulates OSC 1). Free routing comes with the matrix.
- Firefox and Safari haven't been tested yet.
- Phones aren't supported (desktop, laptop and tablet only). On a tablet in portrait, the panel fits the width and leaves the lower part of the screen empty.
- The macOS and Linux launchers have only been tested by simulation, not on real machines.
- Version tags can't be pushed from the Claude Code session, so releases are tagged on GitHub by hand.

## Ideas parking lot

Ideas that came up but don't have a home yet:
- Per-oscillator envelopes that retrigger on a slow clock (rhythmic drones)
- A "tanpura" pluck mode: a soft repeating attack on chosen oscillators
- Tuning tables beyond just intonation: Pythagorean, meantone, Scala `.scl` file import
- A binaural mode: a small detune between the left and right channels per oscillator
- Linking with Spool: play a recording into the looper or the convolution reverb
