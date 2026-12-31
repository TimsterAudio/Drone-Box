# Drone Box

Timster's Audio Works · native **v0.8.2** · browser **v0.5.0**

A six-oscillator drone synthesizer: just-intonation intervals, slow drift and beating, a ladder filter, swells, long delays and huge reverbs, for drones that breathe for as long as you let them.

Drone Box began as a single web page (versions 0.1 to 0.5) and is now becoming a **native app** for Windows, macOS and Linux, written in Rust: one folder, no install, no browser, and proper audio drivers. This repository holds both, so its history shows the whole evolution.

| | Where | Status |
|---|---|---|
| **Native app** | the repository root | **v0.8.2**: the engine, the full panel, the Keys and the expression plates, an effects bank, the sequencer and the looper (with audio input), tempo-synced LFOs, and now a Mac version. [Download it from Releases](https://github.com/TimsterAudio/Drone-Box/releases/latest). |
| **Browser version** | [`browser/`](browser/) | Finished at v0.5.0: everything, including Keys, expression plates and the sequencer. Fixes only. [Download it from Releases](https://github.com/TimsterAudio/Drone-Box/releases/tag/v0.5.0). |

## The native app

### Trying it

The user guide, *Drone Box for Dummies*, is [`Drone Box User Guide.html`](Drone%20Box%20User%20Guide.html) (also in every download). Download the latest release from [Releases](https://github.com/TimsterAudio/Drone-Box/releases/latest): `drone-box-…-windows-x86_64.zip`, `drone-box-…-macos-universal.dmg` or `drone-box-…-linux-x86_64.tar.gz`. Unpack it anywhere and run `drone-box.exe` (Windows) or `./drone-box` (Linux); on a Mac, open the disk image and drag **Drone Box** to Applications. Nothing to install. Windows may warn that the app is from an unknown publisher: choose More info › Run anyway. The Mac app isn't signed with an Apple developer certificate, so the first time macOS won't open it: choose Done, then System Settings › Privacy & Security › Open Anyway.

Between releases, every push builds the same packages: open the repository's **Actions** tab, pick the latest **CI** run, and download them from its Artifacts.

Or build it yourself with [Rust](https://rustup.rs):

```sh
cargo run --release
```

On a Mac, `packaging/macos/bundle.sh VERSION NAME` builds the universal app and its disk image (it needs Xcode's command-line tools). On Linux, building needs the ALSA headers (`sudo apt install libasound2-dev pkg-config` on Ubuntu or Debian). Sound goes through ALSA, so PipeWire, PulseAudio and JACK systems all work through their ALSA support.

### What it does (steps 1 and 2)

- **The whole panel**, control for control as in the browser version: six oscillators (wave, interval, octave, detune, pan, drift, fold, FM, level, mute, solo), Root, Noise, two LFOs, Filter (LPF, BPF, HPF, Notch, Ladder), Swell, Delay, Reverb and Volume. The panel is drawn at 1920 × 900 and scales to fit the window.
- **Sounds like the browser version.** The engine reproduces the browser's Web Audio graph; an automatic test renders every factory patch in both and compares them.
- **The Keys:** thirteen touch strips playing a 1–4 voice synth over the drone (with its own filter and LFO), plus Latch, Tune mode and scales. They play from the computer keyboard too.
- **Expression plates:** nine plates that bend, fold, sweep, throw and bloom the drone while you hold them.
- **The Play view** (View › Play): the plates and the Keys under the panel, with tabs to show or hide them and the LFO-to-Reverb row. Mouse, pen and multi-touch.
- **Their own windows:** the Window tab puts the plates or the Keys in a window of their own, as big as you like, on top of other windows if you want.
- **Monitor:** scope, spectrum and output meters.
- **Patches:** the factory patches, Random, Save and Delete your own, and Export / Import as `.dronebox.json`. These are the same files as the browser version's, so your exported patches move across, sequences included (the native app doesn't play sequences yet). Drop a patch file on the window to load it.
- **Audio setup** (top strip, Audio › Setup): audio system (WASAPI on Windows; ALSA on Linux), output device, sample rate and buffer size.
- **Nine looks** that change the hardware, not just the colours: knobs, keys or switches, faders, how sections are framed, the logo and the displays. Panel (the original), Blue Line, Walnut, Rocker, Patchbay, Mocha, Prism, and the TAW hi-fi look as TAW Linen and TAW Graphite.
- **Fifteen colour themes**, each with its own displays and LEDs (red LED, amber, fluorescent, blue LED, LCD or paper), to put on any look, or keep the look's own colours: Black, Silver, Walnut, Midnight, Ember, Ivory, Bronze, Maple, Prism, Slate, Gold, Cobalt, Mint, Linen and Graphite. The look, the colours and the **Colour or Pointer** knobs are remembered between runs, along with the patch on the panel.

### Playing it

- **Space** or **Play / Stop** starts and stops the drone. It swells in and out over the Swell times.
- **Knobs and faders:** drag up or down (Shift for fine), use the mouse wheel, or click and use the arrow keys. Double-click resets a control to its value when the patch loaded. Clicking a fader's track jumps there.
- **Mute / Solo:** any solo wins, even over mute. Solo isn't saved, and clears when a patch loads.
- **Keys:** press a strip to play it, higher up for louder and brighter. Drag sideways to glide; hold **Shift** to slide freely. **Latch** holds notes until you press them again; **Tune** lets you drag a strip up or down to retune it (double-click resets it). On the computer keyboard, **A S D F G H J K L ; ' \** play up the scale, and **Z** / **X** change the octave.
- **Expression plates:** press a plate and move up for more; slide sideways for its second control. Let go and it springs back (or choose **Hold**, then tap to let go). The chips at the foot of each plate pick what it plays.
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
