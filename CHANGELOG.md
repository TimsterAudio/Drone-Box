# Changelog

All notable changes to Drone Box are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and version numbers follow [Semantic Versioning](https://semver.org/). Until 1.0, a minor bump (0.x.0) marks a new stage or feature set, and a patch bump (0.x.y) marks fixes and small tweaks.

## [Unreleased]

## [0.8.2] — 2026-12-31

Drone Box comes to the Mac.

### Added
- **Drone Box for the Mac:** a disk image with *Drone Box.app*, one program for Apple silicon and Intel Macs (macOS 11 or later), with its own icon. Sound goes through CoreAudio, and the looper's Input asks for the microphone the first time. It isn't signed with an Apple developer certificate, so the first open goes through System Settings › Privacy & Security › Open Anyway (the user guide shows how).
- **The user guide** has a new recipe, *The pump, with a free drone on top*: record a tempo-synced pump into the looper, take it off the live drone, and play freely over it.

### Changed
- **The user guide has pictures**, and a new look to match the app's **TAW Graphite** look: the panel, the top strip, the oscillators, the bottom row, the Keys, the expression plates, Setup, and the Effects, Sequencer and Looper windows. Still one file that opens in any browser, with nothing downloaded.

## [0.8.1] — 2026-12-14

From testing v0.8.0: the sequencer records the whole performance, the LFOs can keep time with the tempo, the panel fills the window's width (and scrolls), the Sequencer and Looper get their own windows, and the looper stops clicking.

### Added
- **The sequencer records everything you play** (run the drone, play it live, and the sequencer picks up every part of it):
  - **Expression plates:** each plate's press, height and sideways movement go into lanes (*Filter plate*, *Filter plate height*, and so on). The engine plays them back on top of whatever your hands are doing; take hold of a plate and it's yours until you let go. Plates the sequencer is playing light up in the panel's accent colour, with a ring where it holds them.
  - **Keys slides and pressure:** a note keeps what your hand did while holding it (sliding to other strips or freely with Shift, pressing harder or softer), and plays it back.
  - **Play / Stop** of the drone, the Keys' **octave**, **voices**, **pressure** mode and **LFO wave**, and the reverb's **decay** can be recorded and drawn as lanes too.
  - **Take**, next to the Length knob: with Take on, a recording doesn't go round the pattern but runs on as one long performance; when you stop, the pattern becomes as long as the take (to the next bar). Patterns can now be up to 512 bars (almost 23 minutes at 90 BPM).
- **Tempo-synced LFOs:** each LFO has a **Sync** key. With it on, the LFO keeps time with the sequencer's tempo and the Rate fader picks a note length instead (from 4 bars down to 1/32, dotted and triplet values included). While the sequencer plays, the LFO is locked to the beat: a saw on Volume ducks on every beat for the trance pump, and a square at 1/16 gates the drone in time. Stopped, it runs at the tempo's rate. A synced LFO's jumps (the saw's drop, the square's edges) are rounded off over a millisecond or two, so the pump and the gate don't click. Sync and the division can be recorded and drawn as lanes. They're saved with the patch; the browser version ignores them and plays the Rate as before.
- **The panel fills the window's width** and scrolls up and down to the rest (mouse wheel or touchpad, a scrollbar at the right edge, Page Up / Page Down, Home, End), so it's a usable size on a laptop. **Setup › Panel › Show it whole** brings back the old fit, with the whole panel in view however small. (The Audio window is now called Setup, after its key.)
- **Sequencer and Looper windows** ([#16](https://github.com/TimsterAudio/Drone-Box/issues/16)): the Looper has a **Window** tab, like the plates and the Keys, with **Pin** and **Dock**, and remembers its size and place.

### Changed
- **The Sequencer is a window of its own** rather than a section of the panel: the Play view's **Sequencer** tab opens and closes it. The window grows downwards as you make it taller, showing more lanes (each lane stretches to fill the room, up to twice its height, and the note grid grows a little too), and opens tall.

### Fixed
- **Pop-out windows grew or shrank on every restart** when the panel was zoomed ([#13](https://github.com/TimsterAudio/Drone-Box/issues/13)). They now open exactly as they were left, size and place.
- **Keys in pop-out windows sometimes didn't respond**: in the Sequencer, Looper, Expression, Keys and Effects windows, a patch near the top-left corner (how big depended on the zoom) ignored clicks, so Play, Rec and the pattern keys could do nothing.
- **The wheel didn't scroll the Sequencer's lanes** in its window.
- **The Looper's window jumped back** to where it opened, at its first size, whenever another section was opened in a window.
- **The looper clicked** ([#17](https://github.com/TimsterAudio/Drone-Box/issues/17)): where a loop wraps round, a 10 ms crossfade joins its end to its start; overdubs fade in and out rather than punching in; and Clear fades a playing loop out before emptying it.

## [0.8.0] — 2026-12-02

The sequencer and the looper, the reason Drone Box went native: both run inside the sound engine, sample-accurately, sharing one clock. Not yet in this version: recording the expression plates in the sequencer, and keeping loops between runs (export them).

### Added
- **The sequencer** (the Play view's **Sequencer** tab), redesigned for the native app and played by the engine itself, sample-accurately, so it keeps time even with the window minimised. Eight patterns (A–H) of Keys notes and control lanes, up to 64 bars each, in Tempo (20–300 BPM) or Free time (seconds). Play, Rec, Chain (plays every pattern with something in it, in turn) and queued pattern changes (at the end of the bar). Recording writes the Keys notes you play (quantised) and the controls you move (touch automation: from where you take hold of a control to where you let go; a lane holds its control while it plays, and lets go while your hand is on it). The timeline shows the notes and lanes; click to add or delete notes, drag to move or lengthen them, draw lanes with the mouse (Shift to rub out), add a lane for any control from the **+ Lane** menu, and Copy, Paste and Clear patterns. Every knob, fader and switch that can move by itself can have a lane, including the effects and the Keys' controls. Saved with the patch (as `sequencer`; a patch's browser-version sequence is kept untouched).
- **The looper** (the **Looper** tab): four tracks that record the synth or an audio input, play it back in a loop, overdub (with **Keep**: how much of the old sound each pass keeps, so layers can fade away), undo and redo the last overdub, play at **Half** speed or **Rev**ersed, with their own level and pan. Loops keep time with the first loop (**Master**), with the sequencer's bars (**Bars**), or run **Free**. Each track shows its waveform. **Export** writes each loop as a WAV file. Loops aren't saved with patches or between runs: export them.
- **Audio input:** Audio › Setup has an **Input** for the looper. Recordings from it are moved earlier by the input's latency (measured, plus an **Offset** you can set), so they line up with what you heard; **Monitor** lets you hear the input directly.

## [0.7.0] — 2026-12-01

From testing v0.6.0: an effects bank, more ways to play the Keys, and windows that remember where they were.

### Added
- **Effects:** an **FX** key in the top strip opens the Effects window, a bank of six slots saved with the patch. Each slot holds a Chorus, Flanger, Phaser, Tape Delay (wow and flutter, darkening repeats), Drive or Tremolo (with a Stereo auto-pan), switches on and off without clicks, moves earlier or later, and takes its input from the **Drone**, the **Keys**, **Both** (each through its own copy of the effect, so they stay apart) or the whole **Mix** after the Delay and Reverb. A flowchart across the top of the window draws the signal path as it stands: the drone and Keys lines through their slots, joining for the Delay, the dry sound and the Reverb, then the Mix slots and the output. A patch with no effects sounds exactly as before (and as the browser version); the browser version ignores a patch's effects.
- **The user guide** for the native app, *Drone Box for Dummies* (`Drone Box User Guide.html`, in every download): getting started, the looks, the Audio and Effects windows, the Keys' new layouts, windows, recipes with effects, and troubleshooting for Windows and Linux.
- **Keys:** **2 octaves** (25 positions; the second octave uses the same tuning) and a **Piano** layout (white and black keys: 1/1 is C, 16/15 C♯, and so on), from tabs on the Keys section's top edge. Both are remembered between runs, not saved in patches.

### Changed
- The Expression and Keys windows open at the size and place they were last, and so does the new Effects window. (Positions aren't restored on Wayland, which doesn't let apps place their windows.)

## [0.6.0] — 2026-11-30

The first native Drone Box: a Rust app for Windows and Linux, at the end of "Going native" step 2 (released early, for testing; the sequencer comes with step 3). One folder, no install, no browser. The browser version stays at v0.5.0.

### Added
- **The native Drone Box, step 1** (Rust, for Windows and Linux). One folder, no install, no browser.
  - The whole panel, control for control as in the browser version, at the same 1920 × 900 design size, scaling to fit the window: six oscillators, Root, Noise, two LFOs, Filter, Swell, Delay, Reverb, Volume, Monitor (scope, spectrum, meters), Black and Silver panels, Colour and Pointer knobs.
  - A native engine that sounds like the browser version: an automatic test renders every factory patch in both and compares loudness and spectrum (today within 0.4 dB and 1.8 dB per third of an octave).
  - Patches: the factory patches, Random, Save and Delete, Export and Import, and dropping a patch file on the window. Patch files are the same as the browser version's, both ways, including the Keys, plates and sequences the native app doesn't play yet.
  - **Audio › Setup:** audio system (WASAPI on Windows, ALSA on Linux), output device, sample rate and buffer size.
  - The panel, settings and patch are remembered between runs.
  - **The Keys** (step 2): thirteen touch strips playing a 1–4 voice synth over the drone, with its wave, octave, scale, glide, envelope, level and pan; its filter (LPF, BPF, HPF, Ladder) with cutoff, resonance and drive; its LFO to pitch, filter and level; Latch, Tune mode (drag a strip to retune it, double-click to reset), Voices (Mono to 4) and Pressure (Level, Tone or Both). Height is pressure; drag sideways to glide, Shift + drag to slide freely. The computer keys **A S D F G H J K L ; ' \** play up the scale, and **Z** / **X** change the octave.
  - **The expression plates** (step 2): nine plates that shape the drone (OSC 1–6, Filter, Space and Bloom), each with a height and a sideways control picked from the chips at its foot; Swell, Clear, Spring or Hold, Attack and Return.
  - **The Play view:** **View › Play** adds the Performance block under the panel, with **Controls**, **Expression** and **Keys** tabs; Controls hides the LFO-to-Reverb row for room.
  - **Their own windows:** the **Window** tab on Expression or Keys opens it in a window of its own, which scales to whatever size you make it and stays on top of other windows (**Pin** turns that off). **Dock**, or closing the window, brings it back. The windows stay open in either view, and the computer keys play the Keys from the Keys window too. Several fingers play at once on a touch screen, and a pen's pressure is used.
  - The Keys and the plates sound like the browser version's: the comparison test now covers four Keys and two plate scenarios as well.
  - **Looks:** nine, from the **Look** menu in the top strip, each changing the hardware as well as the colours: **Panel** (the original: knurled knobs with coloured caps, LED keys, outlined sections, the four-colour stripe), **Blue Line** (silver-skirted knobs, square keys, silver faders, sections marked by blue rules), **Walnut** (aluminium-topped knobs between wooden cheeks, a hairline for the stripe), **Rocker** (knobs with printed 0–10 scales, rocker switches, section names centred between lines, a metal strip, a lower-case logo), **Patchbay** (white-skirted knobs, printed boxes with reversed titles, a little patch bay), **Mocha** (flat rotaries, membrane keys, coloured block headings, a grey-green LCD, a model-number logo), **Prism** (colour-coded modules, capped knobs, lit round buttons, blue LEDs), and **TAW Linen** and **TAW Graphite**, the TAW hi-fi look of the family's hi-fi apps (arc knobs, soft faders, segmented controls, a Play switch, raised cards, a paper display). A look comes in its own colours; the **colours** menu under it puts any colour theme on it. The looks are TAW-Panel's (0.6), so the other Box instruments can have them too.
  - **Panel themes**, now **colour themes**: fifteen, each with its own displays and LEDs, for any look: Black and Silver (red LEDs, as before), **Walnut** (black between wooden cheeks, metal-skirted knobs), **Midnight** (blue-black, a blue-green fluorescent display), **Ember** (charcoal and orange), **Ivory** (white with black and orange), **Bronze** (brushed bronze, amber lamps), **Maple** (cream in a teak cabinet, amber), **Prism** (colour-coded, blue LEDs), **Slate** (grey with red and blue), **Gold** (black and gold), **Cobalt** (blue, a backlit LCD), **Mint** (dark brown with mint and burgundy keys, a grey-green LCD), and **Linen** and **Graphite** (the hi-fi palettes, with a paper display). The display, readouts, menus, Monitor, output meter and key LEDs all follow the colours.

### Changed
- The browser version moved into `browser/`, with its own README and conventions. It keeps working, and gets fixes only.
- GitHub releases are published by a workflow when a new version reaches `main` (no hand-made tags). Releases for v0.3.0, v0.3.1, v0.4.1 and v0.4.2 were added with their zips.
- Native releases come from their own workflow: a new version in `Cargo.toml` on `main` publishes `vX.Y.Z` with a Windows zip and a Linux tarball. The browser version's workflow is now "Release (browser)".

## [0.5.0] — 2026-11-28

The last browser version of Drone Box. From here it becomes a native Rust app, in this repository (see the Roadmap's "Going native"). The browser version gets fixes only.

### Added
- **Sequencer.** Records what you do and plays it back, so the drone can evolve on its own while you play over it. Open it with the new **Seq** tab on the Performance block (in the Play view or the Performance window).
  - **Record:** press **Rec** and **Play**, then move knobs and faders, press LED buttons and Mutes, hold expression plates and play the Keys. Everything is written into the current pattern as the playhead passes. Touching a control overwrites its lane only from where you start to where you let go.
  - **Play back:** notes are scheduled on the audio clock, so they land on time. Control lanes move the panel as they play, and grabbing a control pauses its lane until you let go.
  - **Edit** on the timeline: click the note grid to add notes (snapped to the grid), click to delete, drag to move, drag a note's end to lengthen it. Drag on a lane to draw values, Shift-drag to erase, **×** deletes a lane, and **+ Add lane…** makes one for any control to draw.
  - **Patterns A–D**, each with its own length. While playing, a new pattern starts at the end of the current one. **Chain** plays every pattern with content in order.
  - **Time:** **Tempo** (20–240 BPM, 1–32 bars) or **Free** (seconds, up to 10 minutes per pattern). **Quantise notes** (Off, 1/4, 1/8, 1/16) and **Snap**.
  - **Copy**, **Paste**, **Clear**; **Keep** holds the sequence when you load another patch.
  - Sequences are saved with the patch (Save, Export and Import keep them together); older patches load with an empty sequence.
- The user guide has a new **Part 8½: The sequencer**, plus a recipe ("The slow evolution") and troubleshooting entries.

### Changed
- **The Play view keeps every control.** It used to swap out the row with the LFOs, Filter, Swell, Delay and Reverb, so the drone's LFOs couldn't be reached while playing. Now that row stays, with the Performance block below it. A new **Controls** tab hides the row when you want bigger Keys and plates (remembered), and with the Performance block in its own window the row always shows.
- The Performance block's tabs are now **Seq**, **Expression** and **Keys**, and each one switches on and off independently (they used to be Keys / Expression / Both).
- Fit to window double-checks its result, so tall layouts never need a scrollbar at small scales.

## [0.4.2] — 2026-10-21

A documentation release: Drone Box gets its user guide.

### Added
- **A user guide:** `Drone Box User Guide.html` ("Drone Box for Dummies"), a cheeky but complete guide to every part of the panel, the Keys, the expression plates, views and windows, patches, recipes and troubleshooting. It's one offline page, styled like the panel, and prints cleanly. It's included in the release zip.

## [0.4.1] — 2026-10-09

A fix release: delay echoes now ring out naturally instead of stopping dead.

### Fixed
- **Delay echoes stopping dead a few seconds after Stop** (or after the last Key note, or a Space throw). To save CPU, Drone Box switches the audio off once nothing is sounding, but it only allowed time for the fade-out and the reverb, not for delay feedback. It now listens to the output and waits until it's truly silent, for at least one full delay time, before switching off, so echoes and tails always ring out naturally.

## [0.4.0] — 2026-10-09

Drone performance arrives: nine **expression plates** let you play the drone itself (fold, FM, swell, bend, a filter sweep, a dub-style throw into the delay and reverb, and a Bloom macro), alongside the Keys. The Keys window becomes the **Performance** window, showing the Keys, the plates or both.

### Added
- **Expression plates.** Nine brushed-metal touch plates that shape the drone itself: OSC 1–6, Filter, Space and Bloom.
  - **Height** plays each plate's main control (top is full). **Sliding sideways** plays a second one, measured from where you pressed, so there's no jump. One plate-width either way is the full amount.
  - **OSC plates:** height plays Fold, FM, Swell (level), Detune or Drift. Sideways plays Bend (±50 cents), Pan or Detune. With **Swell** on, pressing an oscillator plate also brings that oscillator in, even a muted one.
  - **Filter** opens the cutoff (sideways: resonance). **Space** is a dub-style throw: the dry drone ducks, the delay and reverb sends rise well past the panel's maximum, and the delay feedback climbs so the echoes build. Let go and the tails ring out. Sideways leans toward delay or reverb. **Bloom** opens fold, the filter and the reverb together (sideways: bend).
  - Each plate has two chips (↕ and ↔) that pick its controls; they're saved with the patch.
  - **Release:** Spring (the default) returns to the panel's settings over the **Return** time when you let go. Hold keeps a plate where you left it (its LED lights); tap it to let go, or press **Clear**. **Attack** sets how fast a plate comes in.
  - Several plates can be played at once with several fingers on a touchscreen, and plates work while you play the Keys from the computer keyboard.
- **Keys / Expression / Both** tabs on the Play view's top edge choose what it shows; the choice is remembered.

### Changed
- The Keys window is now the **Performance** window, with the same Keys / Expression / Both tabs. View › **Keys** is now View › **Perform**.
- Fit to window rounds its scale down and leaves 2 px spare, so tall layouts never need a scrollbar.

## [0.3.1] — 2026-10-09

A fix release: the sound no longer breaks up on slower machines and on audio devices set to high sample rates.

### Fixed
- **Sound breaking up**, especially on Windows and when playing the Keys. The audio engine now does far less work: about 35% less than v0.3.0 with the Keys playing, and 45% less when they're idle (less than v0.2.0).
  - Silent parts are switched off: the four Keys voices when no note is sounding, the drone's oscillators and noise once it has faded out after Stop, and the ladder filters unless Ladder is selected.
  - The oscillators and ladder filter compute pitch and cutoff once per block instead of for every sample, and the ladder no longer creates garbage that the browser has to clear up mid-sound.
  - Audio devices set to 88.2 kHz or more (common with USB interfaces) now run the engine at 48 kHz, instead of doubling or quadrupling the work.

### Added
- An **audio readout** in the footer: the sample rate, the output latency and, in browsers that report it, how many times the sound has dropped out.

## [0.3.0] — 2026-10-08

Stage 3 begins: Drone Box gets a playable **Keys** section with touch strips, its own filter and LFO, and up to four voices, plus pop-out windows (the Keys can float on top of other apps) and a Panel / Play view. Drone Box now targets desktops, laptops and tablets.

### Added
- **Keys (Stage 3).** Thirteen touch strips play a new Keys section over the drone: one strip per just-intonation interval above the root, plus the octave (2/1), so a slide can cross a whole octave.
  - Press a strip to play it. The height you press at is pressure: it sets the level, the tone or both (**Pressure** switch). A pen's real pressure is used.
  - Drag sideways to glide to the next strip; Shift + drag slides freely between them.
  - **Latch** holds notes until you press them again. **Tune** mode lets you drag a strip up or down to retune it by up to ±50 cents (double-click resets it).
  - **Voices:** Mono, 2, 3 or 4. When a held note loses its voice to a newer one, it comes back when you let go of the newer one. In Mono that gives legato playing: hold one strip, tap another, and it glides back.
  - **Voice** knobs: Wave, Octave, Scale (all 12, pentatonic, major, minor, Bhairav, harmonic), Glide, Attack, Release, Level and Pan. Strips outside the scale go dark.
  - **Filter** on each voice: LPF, BPF, HPF or Ladder, with Cutoff, Reso and Drive (a soft-clipping drive before the filter, or the ladder's own drive).
  - **LFO** for the Keys: four wave shapes, Rate (0.05–12 Hz), and depths for Pitch (vibrato), Filter (up to ±2 octaves) and Level (tremolo).
  - Computer keys A S D F G H J K L ; ' \ play up the scale, and Z / X change the octave.
  - Each strip glows up to the pressure while it plays.
  - The Keys go through the delay and reverb, not the drone's filter, and play even while the drone is stopped (the display shows KEYS).
- **View switch** in the top strip. **Play** swaps the LFO, filter and effects row for the Keys; **Panel** brings it back.
- **Pop-out windows.** Monitor and Keys can each move into a window of their own (the **Window** tab on the section's top edge, or **View › Keys**), and come back with **Dock**, **Bring back** or by closing the window.
  - The Keys window stays on top of other windows where the browser supports it (Chrome, Edge and Brave), so you can play while you work in another app. Elsewhere it's an ordinary window.
  - Windows remember their size. A section that was in its own window last time glows, ready to reopen with one click.

### Changed
- The swell fade now applies to the drone only, so delay and reverb tails ring out naturally after Stop.
- The top strip is slightly tighter to make room for the View switch.

### Removed
- **Phone layout.** Drone Box now targets desktops, laptops and tablets. Every window, tablets included, gets the same scaled panel, and the stacked phone layout is gone.

## [0.2.0] — 2026-10-06

The first part of Stage 2 plus a big panel update. Drone Box gets a new alias-free oscillator engine with Fold, FM, a ladder filter and noise; a 1920 × 900 panel that scales to any window; colour-coded knobs; and stand-alone app-window launchers. This is the release for the first round of outside testing.

### Added
- Timster's Audio Works maker wordmark ("Timster's Audio Works - **Drone Box**") in the panel header, in the same style and font (Space Grotesk) as Spool's.
- App icon (an amber sine wave on a dark rounded square, matching Spool's icon style) and the page title "Timster's Audio Works - Drone Box".
- **New oscillator engine (Stage 2).** The oscillators now run as AudioWorklets, playing band-limited wavetables, so high notes and pitch sweeps stay free of aliasing.
- **Fold** knob on each oscillator: a sine wavefolder that adds bright, metallic overtones.
- **FM** knob on each oscillator. Each one is frequency-modulated by the previous one (OSC 6 modulates OSC 1). A muted oscillator still works as a modulator.
- **Ladder** filter type: a four-pole ladder low-pass with saturation, plus a **Drive** knob for it.
- **Noise** section: white, pink or brown noise with level and pan, running through the filter. It's silent while any oscillator is soloed.
- Factory presets showing off the new features: **Folded Fifths**, **Metallic FM** and **Ladder Wind**.
- If the browser can't run AudioWorklets, the synth falls back to the v0.1 sound and the display says "Basic audio mode".
- **Knob colours by function:** blue for pitch, green for tone, red for modulation, and black for level and space. A new **Knobs** switch picks **Colour** (tinted knob tops, the default) or **Pointer** (black knobs with coloured pointers and scales). The choice is remembered.
- **Stand-alone window launchers:** `Launch on Mac.command`, `Launch on Windows.bat` and `Launch on Linux.sh` open Drone Box in a clean app window, with no address bar, tabs or toolbars, at 1920 × 930. They use your default browser when it's Chromium-based (Chrome, Edge, Brave, Vivaldi, or Chromium on Linux), otherwise the first one installed, and they skip the browser's first-run and default-browser prompts. If none is found, they fall back to a normal browser tab. On Windows the page address is passed fully encoded and unquoted, so folders with spaces, apostrophes, `&` or brackets work.
- **Testing kit:** `TESTING.md`, an offline tester checklist (`testing/Drone Box Test Checklist.html`) that produces a report to send back, and GitHub issue templates for bugs and ideas.
- **Full roadmap:** `ROADMAP.md` now lists every planned stage (Keys and performance next, then Modulation, Effects, the Looper and more), plus backlogs, known issues and an ideas parking lot.
- **Fit to window:** on desktop-sized windows, the whole panel scales to fit the window, so it never scrolls or wraps, whether in the app window, on a 1366 × 768 laptop or on a large monitor. Phone-width windows keep the stacked layout.

### Changed
- **The panel is laid out for a 1920 × 900 window** and fits it without scrolling:
  - Memory moves into the top strip.
  - The oscillators sit beside a column with Monitor, Root and Noise.
  - The LFOs, Filter, Swell, Delay and Reverb share one row.
  - The scope and spectrum are taller.
  - Smaller windows still wrap, down to phone width.
- **Value readouts are consistent:** every knob and fader now has a permanent red readout, and the hover pop-ups are gone. Before, only some knobs had a permanent readout and all of them showed a pop-up on hover.
- Delay's four knobs sit in one row, and Reverb's two sit side by side.
- The oscillator Level faders are taller, to match the extra row of knobs.
- Patches gain new fields (`oscs[].fold`, `oscs[].fm`, `filter.drive`, `noise`). Older patches load with all of them off and sound as they did.

### Fixed
- **Fine control lands on exact values.** Shift + arrow now moves exactly one step: 0.1 Hz on A4 Tune, 0.1¢ on Detune, 1% on levels and amounts, 1 unit on Pan, and 3 significant figures on log controls such as Cutoff, Glide and Rate. Before, it moved by a fraction of the travel, which rounded to uneven 0.1 and 0.2 jumps and could skip values such as 440.0 Hz.
- Dragging and plain arrow keys also land on that same grid, so stored values are exact (50%, not 49.73%). Arrow steps are measured from the current value, so they no longer drift.

## [0.1.0] — 2026-10-05

The foundation release: a complete six-oscillator drone synth with a Jupiter-style hardware panel, in a single offline HTML file.

### Sound
- Six oscillators, each with:
  - waveform: Sine, Triangle, Warm, Saw, Hollow, Square or Organ (the last three are custom harmonic recipes)
  - just-intonation interval (12 ratios from 1/1 to 15/8) and octave shift (−2 to +3)
  - fine detune (±25 cents)
  - level and pan
  - Drift: a slow random pitch wander of up to ±20 cents
- Root note, octave (0–4), A4 reference (400–480 Hz) and glide time (10 ms to 10 s).
- Filter: low-pass, band-pass, high-pass or notch, with cutoff and resonance.
- Two LFOs with sine, triangle, square or saw shapes, rate from 0.005 Hz to 12 Hz, and destinations: filter cutoff (±4 oct), pitch (±30 ¢), volume (tremolo) or pan. On pan, odd and even oscillators move in opposite directions.
- Swell envelope: fade in and fade out, 50 ms to 60 s each.
- Delay of up to 4 s, with tone-filtered feedback.
- Generated stereo reverb, 0.5–15 s decay, fed by both the dry signal and the delay.
- Master volume and a safety limiter.
- The audio context suspends itself once the fade-out and effect tails have finished, to save CPU.

### Panel
- Hardware-style panel inspired by Roland Jupiter-series synths, with a Black / Silver panel switch.
- Rotary knobs that turn as you drag them. Stepped knobs for wave, interval, octave and note show their setting in a small red display.
- Faders with slider caps, for levels, filter, LFO rate and depth, and swell times.
- LED radio buttons for filter type, LFO destination and LFO wave.
- Per-oscillator **Mute** (saved with the patch) and **Solo**. Solo isn't saved, overrides mute, allows several solos at once, and clears when you load a patch.
- Red two-line LED display showing the patch name, play state and the last control touched.
- Segmented L/R output meters with peak hold, an oscilloscope, and a log-frequency spectrum.
- Controls:
  - drag up or down (Shift for fine)
  - click a fader's track to jump there
  - arrow keys, Page Up/Down and Home/End on a focused control
  - double-click to reset
  - Space plays and stops
- Fonts (Michroma, Barlow Semi Condensed, Share Tech Mono) are embedded, so the page makes no network requests.

### Patches
- Factory presets: Tanpura Fifths, Dark Cathedral, Beating Sines, Harmonic Seventh and Init.
- Randomize, which keeps to consonant intervals.
- Save and delete your own patches in browser storage. The current patch is autosaved and restored on reload.
- Export and import patches as `.dronebox.json` files. Imports are merged onto defaults, so partial or older files still load.

[Unreleased]: https://github.com/TimsterAudio/Drone-Box/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/TimsterAudio/Drone-Box/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/TimsterAudio/Drone-Box/releases/tag/v0.1.0
