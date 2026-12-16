# Panel design

The visual language of the Drone Box panel. New controls should follow these rules so the instrument keeps looking like one piece of hardware.

The native panel is the browser panel redrawn in egui, at the same 1920 × 900 design size and the same positions: `src/ui/app.rs` places every section and control at design coordinates, using `controls.rs` and the widgets and themes of **TAW-Panel** (the family's shared panel crate, re-exported as `src/ui/widgets.rs` and `theme.rs`), which took them from this panel. When in doubt, the browser version (`browser/drone-box.html`) is the reference for how something looks.

## Inspiration

Roland Jupiter-series synths (Jupiter-8 and Jupiter-X), in these details:
- a black panel with thin outlined sections and spaced uppercase section titles
- black slider caps with a white line, and knurled black knobs
- rows of coloured rectangular keys with a red LED above each
- red LED displays
- the red, orange, yellow and cream stripe

## Looks

A look changes the hardware, not just the colours: the knobs, the keys or switches, the faders, how sections are framed, the stripe, the logo and the legend type. Nine, picked from the **Look** menu in the top strip and remembered between runs. They live in TAW-Panel (`theme::Look`, drawn by its widgets), so every Box instrument can have them; `docs/looks-review.html` is the reviewed mock-up (Ivory, all sliders and toggles, was dropped). The names are Drone Box's own; the looks are nods to classic instruments, named only here and in the review.

| Look | Knobs | Keys | Sections | Also | A nod to |
|---|---|---|---|---|---|
| **Panel** (default) | knurled, coloured caps | coloured keys, LEDs above | outlined, title in the edge | four-colour stripe, slanted logo | Roland Jupiter-8 |
| **Blue Line** | black on a silver skirt with line marks | square buttons, LEDs | a title over a pale blue rule | silver fader caps, a blue rule for the stripe | Oberheim OB-Xa / OB-8 |
| **Walnut** | knurled black, brushed aluminium tops | cream keys, LEDs | outlined | wooden cheeks, a hairline | Sequential Prophet-5 |
| **Rocker** | black on silver skirts with a printed 0–10 scale (big knobs) | rocker switches, no LEDs (they show their state by how they sit) | title centred between lines | wooden cheeks, a metal strip, lower-case logo, plain dark glass displays | Moog Minimoog |
| **Patchbay** | small black on white skirts | as Panel | printed white boxes, reversed titles | a patch bay with a yellow cable in the top strip | Korg MS-20 |
| **Mocha** | flat rotaries with a coloured index | flat membrane keys | coloured block headings | flat fader caps, grey-green LCD, a model-number logo | Yamaha DX7 |
| **Prism** | small black with coloured caps | lit round buttons | colour-coded filled modules | blue LEDs | Buchla 200 |
| **TAW Linen** | flat discs with an amber arc | rounded keys lit in the accent; segmented controls for the choices; a Play switch | raised rounded cards | Hanken Grotesk in sentence case, soft faders, a paper display | TAW Equaliser 0.3.5 (the hi-fi apps) |
| **TAW Graphite** | the same, dark | | | | TAW Equaliser, dark |

Every control is in every look, in the same place: a look changes how a control is drawn, never whether it's there. Picking a look puts it in its own colours; the **colours** menu under it can then put any colour theme on it (or go back to "Look's own").

## Colours (themes)

Fifteen colour themes, picked from the **colours** menu under the Look menu. Each one sets the panel colour and finish, the legends and frames, the stripe, the five key colours (by role), the knob skirts, optional wooden end cheeks, and **the displays and LEDs**: the main display, every value readout, the patch and panel menus, Monitor's screens, the output meter and the LEDs above the keys. They're defined in TAW-Panel's `Theme::colours()` (`taw_panel::theme`). The names are Drone Box's own; the looks are nods to classic instruments.

| Theme | Look | Displays and LEDs | A nod to |
|---|---|---|---|
| **Black** (default) | `#171717` panel, cream legends, red-orange-yellow-cream stripe | red LED | Roland Jupiter-8 |
| **Silver** | `#d5d2ca` brushed panel, near-black legends | red LED | Roland Jupiter-X silver |
| **Walnut** | black panel between walnut cheeks, white legends, metal-skirted knobs, orange / blue / white keys, aluminium stripe | red LED | Moog Minimoog, Sequential Prophet-5 |
| **Midnight** | blue-black panel, silver-blue legends and frames, blue keys and stripe | blue-green VFD, cyan LEDs | Oberheim OB-series, Matrix-12 |
| **Ember** | charcoal panel, orange frames, orange keys and stripe | red LED | Korg Polysix and MS-20 |
| **Ivory** | white panel, black legends, black and orange stripe, black wave keys | red LED | ARP Odyssey |
| **Bronze** | brushed brown-bronze panel, cream legends, blue and yellow keys | amber, like lamps | Yamaha CS-80 |
| **Maple** | cream panel between teak cheeks, black legends, red, blue and green keys | amber | EMS VCS3 |
| **Prism** | black panel, colour-coded red, yellow, blue and green keys and stripe, blue frames | blue LED | Buchla |
| **Slate** | mid-grey panel, white legends, red and blue keys | red LED | Roland SH-101 and Juno-106 |
| **Gold** | black panel, gold legends, frames, stripe and pointers | red LED | Sequential Pro-One |
| **Cobalt** | blue panel, white legends | yellow-green backlit LCD (dark segments) | PPG Wave |
| **Mint** | dark brown body, membrane-style mint and burgundy keys | grey-green LCD (dark segments) | Yamaha DX7 |
| **Linen** | warm paper faceplate, dark legends, amber accent | paper | TAW Equaliser's Linen |
| **Graphite** | dark grey faceplate, light legends, amber accent | paper (dark) | TAW Equaliser's Graphite |

Things that stay the same on every theme: the knob family colours (blue pitch, green tone, red modulation), the black fader caps, the focus ring and the meters' layout. On the red-LED themes the output meter keeps its green, yellow and red segments; on the others it's drawn in the display's own colour, with the top segments in the LED colour.

**Displays** (`Display` in TAW-Panel's `theme`): `RED_LED`, `AMBER_LAMP`, `VFD`, `BLUE_LED`, `GREEN_LCD`, `BACKLIT_LCD`, `DARK_GLASS`, and paper (the hi-fi palettes: no bezel, Hanken and Chivo type). A display is its glass, ink, dim (grid lines) and glow; an LCD has dark ink on light glass and no glow. Menus' drop-down lists stay plain dark menus on every theme, so they're always readable.

A new colour theme or look is made in TAW-Panel (see its CHANGELOG), then the pin in `Cargo.toml` moves. A colour theme: add a `PanelKind` variant **at the end** (the name is saved), add it to `ALL` with a name and blurb, and describe it in `Theme::colours()` as changes from the Black base (the `dark()` and `light()` helpers derive legends, frames and ticks from three colours). Keep legends readable on the panel colour, keep the five key roles distinct, and check the readouts are legible on its display.

## Type

| Use | Font | Treatment |
|---|---|---|
| Maker wordmark ("Timster's Audio Works - **Drone Box**") | Space Grotesk 500/700 | same badge treatment as Spool: 13px in a thin 3px-radius frame, product name bold |
| Logo, oscillator numbers | Michroma | wide; the logo is slanted −12° like the Jupiter badge |
| Panel legends, section titles, key labels | Barlow Semi Condensed 600/700 | uppercase, letter-spaced 0.1–0.2em, 10.5–12px |
| Displays and value readouts | Share Tech Mono | uppercase, red with a soft glow |

## Which control to use

| Kind of parameter | Control |
|---|---|
| Levels, envelope times, filter cutoff and resonance, LFO rate and depth | **Fader**, as on the Jupiter-8 |
| Continuous settings such as detune, pan, drift, effects and master | **Knob** |
| A list of more than 5 choices (wave, interval, octave, note), and the drone LFOs' wave | **Stepped knob**: it clicks between settings |
| Up to about 5 choices (filter type, LFO destination, Keys LFO wave, noise colour) | **LED button row** |
| On/off state (mute, solo, play) | **Single LED button**: the LED lit means engaged |

## Value readouts

**Every knob and fader has a permanent small red readout under its label.** There are no hover pop-ups. The main LED display also shows the name and value of the last control touched. LED buttons don't need a readout, because their lit LED shows the state.

## Knob colours

Knob colour shows **what a control does**, and each colour means the same thing everywhere on the panel. Colours are muted so they read on both panels.

| Family | Colour | Controls |
|---|---|---|
| Pitch (`FAM_PITCH`) | blue `#4f8cc9` | Interval, Octave, Detune, Drift; Root Note, Octave, A4, Glide; Keys Octave, Scale, Glide |
| Tone (`FAM_TONE`) | green `#5aa86f` | Wave, Fold, FM; Filter Cutoff, Reso, Drive; Keys Wave, Cutoff, Reso, Drive |
| Modulation (`FAM_MOD`) | red `#d24b33` | LFO Wave, Rate and Depth; Keys LFO Rate, Pitch, Filter, Level |
| Level and space (no family) | black | Level, Pan, Noise, Swell, Delay, Reverb, Volume; Keys Attack, Release, Level, Pan |

The **Knobs** switch in the top strip picks between two styles, and the choice is remembered:
- **Colour** (default): the knob top is tinted with the family colour, and the pointer is white.
- **Pointer:** the knob stays black, and only the pointer and its tick scale take the family colour.

In both styles, a fader's cap line takes the family colour.

## Key colours

Each theme recolours these roles (`th.keys.red`, `.orange`, `.yellow`, `.cream`, `.grey`); the table gives the Black theme's colours.

| Colour | Used for |
|---|---|
| Red `K_RED` | Play / Stop (transport) |
| Orange `K_ORANGE` | Mute, filter type (drone and Keys), Keys Tune |
| Yellow `K_YELLOW` | Solo, LFO destination and Sync, Random, Keys Latch |
| Cream `K_CREAM` | Keys LFO wave, noise colour, Keys Voices and Pressure, Save, Export, Import |
| Grey `K_GREY` | Delete, and the Knobs, Audio and View switches (utility) |

## Layout

- **Design size: 1920 × 900.** Everything is placed at design coordinates, and the whole panel is scaled (egui's zoom); it never re-wraps, so it looks the same on a laptop and a large monitor, only bigger or smaller. **Setup › Panel** chooses how: **Fill the width** (the default since 0.8.1) scales the panel to the window's width and scrolls it up and down when it's taller than the window (wheel over the panel, a thin scrollbar in the right margin, Page Up / Page Down, Home, End); **Show it whole** scales it to fit both ways, with bars at the sides or below. Pop-out windows always show their section whole.
- The top strip holds the maker badge and logo, the LED display, the patch menu and its keys (Save, Delete, Random, Export, Import), the output meter, Volume, the Look and colours menus, the Knobs switch, **Audio › Setup** (the audio window) and Play / Stop.
- Row 2: the six oscillator strips (181.8 px apart) on the left, and a side column with Monitor above Root and Noise.
- Row 3: LFO 1, LFO 2, Filter, Swell, Delay and Reverb.
- An LFO's **Wave** is a stepped knob under its Destination row (five shapes since Pump arrived), and its **Sync** key sits to the right of it. While it's lit, the Rate fader turns into a division fader (13 steps, 4 bars to 1/32) under the same "Rate" legend, and its readout shows the note length; the fader keeps its own position for each, so turning Sync off finds the free rate where it was.
- **Every control is reachable in every view.** Views add to the panel; they never take a control away. (The browser's Play view once hid row 3, and with it the drone's LFOs; that's why this is a rule.)
- **View › Play** adds the **Performance** block under row 3: the expression plates and the Keys (the sequencer joins them in step 3), switched by the Expression and Keys tabs on its top edge (at least one stays on). A **Controls** tab (first on that edge) hides row 3 for room; it's a choice, never the default. The Play view is taller than 900 (about 1,430 with everything shown), and scales to fit the window like the Panel view.
- **Windows:** a **Window** tab on the Looper, Expression and Keys sections (the first one's sits beside the show/hide tabs) opens that section in its own window. The window draws the section at its design size (its height plus 40, 1852 wide) scaled to fit, with **Pin** (stay on top: on by default for the plates and the Keys, off for the Sequencer and the Looper) and **Dock** tabs on its top edge. Closing it docks it. The windows stay open in either view.
- **Sequenced plates** glow in the look's accent colour (your hands glow amber), with a ring where the sequencer holds them.
- **Coming in step 3:** the Seq tab, and Monitor's own window.
- Each oscillator strip has a 2-column grid of small knobs: Wave and Octave, Interval and Detune, Pan and Drift, Fold and FM. A tall Level fader runs beside them, as tall as the grid.
- **Devices:** desktops and laptops, Windows and Linux.

## Interaction

- **Knobs** turn through 270° (−135° to +135°). Drag up or right to increase, and use Shift for fine control.
- **Faders:** dragging the cap moves it relative to where you grabbed it. Clicking the track jumps to that point.
- **Feedback:** each control's own readout always shows its value, and every change also shows on the main LED display.
- **Keyboard:** controls can be focused, with an orange focus ring.
  - Arrow keys move 1% of the travel. **Shift + arrow** moves exactly one step of the control's value grid.
  - Page Up/Down move 10%, and Home/End jump to the ends.
- **Mouse wheel:** turns a knob or moves a fader while the pointer is over it (Shift for fine).
- **Value grid:** every continuous control snaps to exact values, so whatever the readout shows is exactly what's stored:
  - an explicit step where one is set, such as 0.1 Hz (A4) or 0.1¢ (Detune, Drift)
  - otherwise 1% for linear controls (levels, amounts, pan)
  - otherwise 3 significant figures for log controls (Cutoff, Reso, Glide, Rate, times)

## Performance block

The Play view's Performance block holds, top to bottom, the **Looper**, the **Expression** plates and the **Keys**, each shown or hidden by its tab on the block's top edge (with **Sequencer**, which opens the Sequencer's window, and **Controls**, which hides the LFO-to-Reverb row). The Keys and the plates follow the browser's design below, at the same positions (`src/ui/perf.rs`); the sequencer and looper are the native app's own. The strips' glow takes the theme's LED colour; the plates stay brushed metal with an amber glow on every theme.

### Keys

- **13 touch strips**, one per just-intonation interval above the root plus the octave (2/1), labelled with the ratio, its name, its frequency and its computer key. They're dark, rounded plates (like the Solar's touch plates); a centre hairline marks the pressure axis.
- A held strip lights from the bottom with a red glow up to the pressure height, with a white dot at the top of the glow.
- Strips outside the current Scale dim to 30% and don't play. In Tune mode every strip gets an orange outline, and its readout shows its tuning in cents instead of Hz.
- Controls, left to right: Latch and Tune (single LED buttons), Voices and Pressure (LED rows), then three groups divided by a thin rule, each with a small title: **Voice** (two rows of four knobs), **Filter** (type buttons over Cutoff, Reso, Drive) and **LFO** (wave buttons over Rate, Pitch, Filter, Level).
- **Playing:** press to play; the height in the strip is pressure (top is full), or a pen's real pressure. Drag sideways to glide between strips in the scale; Shift + drag slides freely. Computer keys A S D F G H J K L ; ' \ walk up the scale, Z and X change octave.

- **2 octaves** and **Piano** are tabs on the section's top edge, next to the title (app settings, remembered between runs). Two octaves give 25 positions, the second octave reusing each interval's tuning; the strips narrow and drop their names and frequencies. The piano layout draws ivory white keys and shorter black ones, with the ratios on them: 1/1 is C, 16/15 C♯, 9/8 D, and so on up to 2/1, the C above. Pressure and gliding work as on the strips; a black key wins over the white keys under it.

### Expression plates

- **Nine plates:** OSC 1–6, a thin divider, then Filter, Space and Bloom. They're **brushed metal** with an **amber** glow, so they never look like the black note Keys with their red glow.
- Each plate shows its name and (for oscillators) its interval at the top. Readouts sit above the two chips at the foot: ↕ for height, ↔ for sideways. A chip opens the browser's own list. A dotted chip has only one choice.
- While played: an amber glow up to the height, a white dot under the finger, and a faint vertical line through it. A held plate (Hold) lights its corner LED.
- The bank's controls sit on the left in a compact block: Swell and Clear (single LED buttons), Release (Spring / Hold), Attack and Return knobs.
- A chip opens a small menu of what that axis can play. A dotted chip (one choice) doesn't open.

### Sequencer

- Always in its own window, opened and closed by the Play view's **Sequencer** tab (Pin on its top edge, no Dock; closing the window turns the tab off). Its controls sit on the left in four rows, its timeline on the right. The window's design width is fixed (1852) and its design height follows the window's shape, so a taller window grows the section downwards: the lanes share the extra room (each 24 to 48 tall), the note grid takes a fifth of it (up to 120 more). It opens 640 tall (design).
- The controls:
  - row 1: **Play** and **Rec** (red, the transport colour), patterns **A–H** (orange), **Chain** (yellow)
  - row 2: **Time** (Tempo / Free), **Tempo** and **Length** knobs (lengths in bars: 1 to 64; in Free time a bar is 4 seconds)
  - row 3: **Quantise notes** (Off, 1/4, 1/8, 1/16, 1/32)
  - row 4: **Copy**, **Paste**, **Clear** (grey), and the **+ Lane…** menu (a display menu listing every control that can move)
- A pattern key shows a dot when the pattern has something in it, and blinks while it's queued (it starts at the end of the one playing). While it plays, the pattern on screen is the one playing.
- **The timeline** is a display, in the look's display style: a ruler with bar numbers (or seconds), the note grid (a row per Keys position, 13 or 25 with two octaves; each note a bar whose brightness follows its pressure, with +1 / −1 for notes octaves away), and the lanes, one per control, named on the left with a × to delete it, the selected one lighter. The playhead is white (the accent on a paper display).
- Editing: click the grid to add a note (on the grid), click a note to delete it, drag it to move it, drag its end to change its length. Drag on a lane to draw values, Shift + drag to rub them out. The wheel scrolls the lanes.

### Looper

- A section of the Play view (the **Looper** tab): the looper's settings on the left, then four track strips divided by thin rules.
- Settings: **Sync** (Free, Master, Bars), **Longest** (how long a new loop can be: 30 s to 5 minutes), **Monitor** (how much of the input you hear directly), **Offset** and **Auto** (the input latency: measured plus the offset, or the offset alone), **Export**, and a small display with the input's name, its level and the latency recordings are moved by.
- Each track: a display with its name, state (Empty, Waiting for the bar, Recording, Overdub, Playing, Stopped), the waveform (the recording grows across against the master length), the playhead (red while overdubbing) and its length; keys **Rec** (which reads Close, Dub or Done as the loop goes on), **Play**, **Undo** (lit when there's something to undo or redo) and **Clear**; the source (**Synth** / **Input**), **Half** and **Rev**; **Level**, **Pan** and **Keep** (how much of the old sound each overdub pass keeps; modulation red).

### Effects window

- Opened by **FX** in the top strip's Audio · FX group, in either view. Its design size is 1324 × 640, scaled to the window like the pop-outs, and it opens where it was last.
- **The flowchart** across the top is the signal path as it stands: Drone (tone green) and Keys (pitch blue) lines from the left through their slots, a Both slot as one tall box across the two lines, cubic curves joining them and splitting three ways (Delay, Dry, Reverb), the Mix slots, then Out. Boxes are rounded, outlined in their line's colour, dimmed when switched off. In the hi-fi looks, where every family shares the accent, the Keys line is grey.
- **Six slots**, each a section titled FX 1–6: the effect menu (a display menu), the Input row (Drone, Keys, Both, Mix: orange keys, or a segmented control in the hi-fi looks), On (yellow, with its LED), Earlier and Later (cream), then the settings, three knobs a row, with the families' colours: rate in modulation red, time in pitch blue, the rest in tone green. A slot that's off keeps its settings, dimmed.

### Pop-out windows

- A section that can float has a small **Window** tab on its top frame edge, at the right (opposite the title). In its window, the tab reads **Dock**.
- The section's place in the panel shows a slim placeholder: the title, "In its own window" and a **Bring back** button.
- A window looks exactly like the section in the panel: same styles and theme, and the theme and knob switches follow live.
- The Performance window holds the expression plates above the Keys (or either alone).
- A narrow Keys window keeps the strips playable: the LFO group hides below 1500 px, Voice below 1250 px, Filter below 1000 px, and the side buttons below 640 px (the same controls are on the panel).
- A tab that glows orange was in its own window last time; one click reopens it.
- Every window opens at the size and place it had last (saved with the app's settings; the place only where the system reports it).

