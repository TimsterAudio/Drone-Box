# Drone Box

Timster's Audio Works · native **v0.6.0 in progress** · browser **v0.5.0**

A six-oscillator drone synthesizer: just-intonation intervals, slow drift and beating, a ladder filter, swells, long delays and huge reverbs, for drones that breathe for as long as you let them.

Drone Box began as a single web page (versions 0.1 to 0.5) and is now becoming a **native app** for Windows and Linux, written in Rust: one folder, no install, no browser, and proper audio drivers. This repository holds both, so its history shows the whole evolution.

| | Where | Status |
|---|---|---|
| **Native app** | the repository root | In progress: the engine and the full panel work ("Going native" step 1). Keys, plates and the sequencer come next. First release: 0.6.0. |
| **Browser version** | [`browser/`](browser/) | Finished at v0.5.0: everything, including Keys, expression plates and the sequencer. Fixes only. [Download it from Releases](https://github.com/TimsterAudio/Drone-Box/releases/tag/v0.5.0). |

## The native app

### Trying it

There's no release yet. Every push builds a Linux and a Windows package: open the repository's **Actions** tab, pick the latest **CI** run, and download **drone-box-windows-x86_64** or **drone-box-linux-x86_64** from its Artifacts. Unzip it anywhere and run `drone-box.exe` (Windows) or `./drone-box` (Linux).

Or build it yourself with [Rust](https://rustup.rs):

```sh
cargo run --release
```

On Linux, building needs the ALSA headers (`sudo apt install libasound2-dev pkg-config` on Ubuntu or Debian). Sound goes through ALSA, so PipeWire, PulseAudio and JACK systems all work through their ALSA support.

### What it does (step 1)

- **The whole panel**, control for control as in the browser version: six oscillators (wave, interval, octave, detune, pan, drift, fold, FM, level, mute, solo), Root, Noise, two LFOs, Filter (LPF, BPF, HPF, Notch, Ladder), Swell, Delay, Reverb and Volume. The panel is drawn at 1920 × 900 and scales to fit the window.
- **Sounds like the browser version.** The engine reproduces the browser's Web Audio graph; an automatic test renders every factory patch in both and compares them.
- **Monitor:** scope, spectrum and output meters.
- **Patches:** the factory patches, Random, Save and Delete your own, and Export / Import as `.dronebox.json`. These are the same files as the browser version's, so your exported patches move across (sequences, plates and Keys settings included, even though the native app doesn't play those yet). Drop a patch file on the window to load it.
- **Audio setup** (top strip, Audio › Setup): audio system (WASAPI on Windows; ALSA on Linux), output device, sample rate and buffer size.
- **Thirteen panel themes**, each with its own displays and LEDs (red LED, amber, fluorescent, blue LED or LCD): Black, Silver, Walnut, Midnight, Ember, Ivory, Bronze, Maple, Prism, Slate, Gold, Cobalt and Mint. They and the **Colour or Pointer** knobs are remembered between runs, along with the patch on the panel.

### Playing it

- **Space** or **Play / Stop** starts and stops the drone. It swells in and out over the Swell times.
- **Knobs and faders:** drag up or down (Shift for fine), use the mouse wheel, or click and use the arrow keys. Double-click resets a control to its value when the patch loaded. Clicking a fader's track jumps there.
- **Mute / Solo:** any solo wins, even over mute. Solo isn't saved, and clears when a patch loads.
- The red display shows the patch, Play / Stop, and the last control you touched.

## Project docs

| File | What it's for |
|---|---|
| [CHANGELOG.md](CHANGELOG.md) | What changed in each version (browser and native) |
| [ROADMAP.md](ROADMAP.md) | The plan: "Going native" and the stages after it |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | How the native app is built: engine, audio, panel, patch format, tests |
| [docs/DESIGN.md](docs/DESIGN.md) | Panel design rules: colours, fonts, which control to use for what |
| [CLAUDE.md](CLAUDE.md) | Working conventions for Claude Code sessions on this repo |
| [browser/README.md](browser/README.md) | The browser version: running it, features, testing |

## Fonts

Built into the app (and embedded in the browser version), all under the SIL Open Font License 1.1 (see `assets/fonts/`):

- [Michroma](https://fonts.google.com/specimen/Michroma) (Vernon Adams)
- [Barlow Semi Condensed](https://fonts.google.com/specimen/Barlow+Semi+Condensed) (Jeremy Tribby)
- [Share Tech Mono](https://fonts.google.com/specimen/Share+Tech+Mono) (Carrois Apostrophe)
- [Space Grotesk](https://fonts.google.com/specimen/Space+Grotesk) (Florian Karsten), the Timster's Audio Works wordmark
