# Drone Box: working conventions

Drone Box is a drone synthesizer by Timster's Audio Works. Since 0.6 it is a **native Rust app** (egui for the panel, cpal for sound), at the root of this repository. Read `docs/ARCHITECTURE.md` before you change code, and `docs/DESIGN.md` before you change the panel. The roadmap's "Going native" section is the plan.

The browser version (0.1 to 0.5) lives in `browser/`, with its own `browser/CLAUDE.md`. It gets **fixes only**, and it is the reference the native engine is checked against, so don't change how it sounds.

## Hard rules

- **Native, not HTML.** No web views or browser shells.
- **One folder, no install.** A single executable with its fonts and icon built in. No installer, no runtime downloads.
- **No network requests at runtime.**
- **Keep the audio callback real-time safe.** It must not lock, allocate, free, do file I/O or log. The panel talks to the engine only through the command queue (`audio::Cmd`); old reverbs come back through the garbage queue to be freed off the audio thread.
- **The engine stays free of UI and audio-device code.** Everything in `crates/drone-core` is plain Rust and unit tested. The panel changes the patch; the engine only ever sees `Params` (plain numbers) and commands.
- **Glide every continuous change** through a `Smooth` with the browser's time constants, so nothing clicks. Discrete choices (wave, filter type, noise colour) switch at once.
- **It must sound like the browser version.** The golden-render test compares every factory patch's loudness and spectrum with renders from the browser (`browser/tests/golden.js`). If you change the engine on purpose, say why in the changelog; never loosen the tolerances to get a test through.
- **Never break saved patches.** The patch JSON is shared with the browser version, field for field. Add new fields to `default_value()` in `patch.rs` (and to the browser's `defaultPatch()` if the browser should keep them). Never rename or repurpose existing fields. `Saved` (the app's settings) uses `#[serde(default)]`: add fields with defaults, never rename them.
- **Every control is reachable in every view.** Views add to the panel; they never take a control away.

## Checks before pushing

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                                                    # includes the golden renders
cargo clippy --workspace --target x86_64-pc-windows-gnu -- -D warnings   # Windows still compiles
```

If you touch the browser version, also run its smoke test: `NODE_PATH="$(npm root -g)" node browser/tests/smoke.js`.

For panel changes, take screenshots and look at them before calling the work done: run the app under Xvfb at about 1920 × 900, 1400 wide and tablet size (1180 × 820), size the window with `xdotool`, and capture it with `import -window root` (see `docs/ARCHITECTURE.md`, "Testing").

## Workflow

- Work on a feature branch. `main` always holds a working version.
- Open a pull request when the user asks, or merge when they ask.
- For every user-visible change, add a line under **Unreleased** in `CHANGELOG.md`.
- Keep the user guide (`Drone Box User Guide.html`, *Drone Box for Dummies*) up to date with every user-visible change; it ships in every download. Its look (TAW Graphite), fonts and screenshots live in `docs/guide/`: after changing them, or when the panel changes enough that a picture is out of date, retake the picture and run `python3 docs/guide/embed.py`, which builds them into the one file. The browser version keeps its own guide in `browser/`.
- Until 1.0, a minor bump (0.x.0) means a new stage or feature set, and a patch bump (0.x.y) means fixes and tweaks.
- For a native release: move Unreleased into a section headed `## [X.Y.Z] — YYYY-MM-DD` (the release notes are taken from it), and bump `version` under `[workspace.package]` in `Cargo.toml` and the version in `README.md`. Merging that to `main` publishes the release: `.github/workflows/release.yml` creates the `vX.Y.Z` tag and release with the Windows zip, the Mac disk image (`packaging/macos/bundle.sh`, a universal app built on GitHub's macOS runner) and the Linux tarball. No manual tagging. The first native release was 0.6.0 (2026-11-30, after step 2); 0.7.0 (2026-12-01) added the effects bank; 0.8.0 (2026-12-02) the sequencer and the looper. CI also builds the packages on every push (Actions › the run › Artifacts). The browser version's releases come from `release-browser.yml`.
