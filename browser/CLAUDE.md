# Drone Box (browser version): working conventions

Drone Box is a browser drone synthesizer by Timster's Audio Works. The whole instrument is one file, `drone-box.html`. Read `docs/ARCHITECTURE.md` (in this folder) before changing code, and `docs/DESIGN.md` before changing the panel.

**v0.5.0 is the last browser version.** Drone Box is now a native Rust app (the repository root; see the root `CLAUDE.md`). This folder holds the browser version, which gets **fixes only**: no new features. It is also the reference the native app is checked against (golden renders), so don't change how it sounds.

Paths below are relative to this folder. `CHANGELOG.md` and `ROADMAP.md` are shared, at the repository root.

## Hard rules

- **Keep it one self-contained file.** No build step, no bundler, no npm dependencies for the app itself. The three `Launch on …` scripts are optional wrappers that open it in a clean app-mode window; keep their window size in step with the design size.
- **No network requests at runtime.** No CDNs, remote fonts, analytics or fetches. Embed assets (base64) if they're truly needed.
- **Never break saved patches.** Add new patch fields to `defaultPatch()`. Never rename or repurpose existing ones (see "Patch format" in ARCHITECTURE).
- **Keep the engine free of DOM code.** The UI changes `patch`, then calls `engine.apply…()`.
- **Route every continuous audio parameter change through `Engine.T()`** (smoothed), so nothing clicks. Discrete selectors (wave index, noise colour) use `Engine.set()`.
- **DSP lives in the `dsp-worklet` script block.** Keep `WAVE_IDS` there in step with `WAVES` in the main script, and keep the basic (non-worklet) fallback working.

## Workflow

- Do work on a feature branch. `main` always holds a working version.
- Open a pull request when the user asks, or merge when they ask.
- For every user-visible change, add a line under **Unreleased** in `CHANGELOG.md`.
- When the user calls for a release:
  - move Unreleased into a new version section, with the date
  - bump `VERSION` in `drone-box.html` and the version in this folder's `README.md`
  - a browser fix release is a patch bump of the last browser version (0.5.x), so it never collides with a native version
  - tick off anything finished in `ROADMAP.md`
  - update the tester checklist (`testing/Drone Box Test Checklist.html`): its `VERSION`, plus checks for new features
  - update the user guide (`Drone Box User Guide.html`): the version on its cover, plus anything new or changed (the smoke test checks the version)
  - merge to `main`. That publishes the release: `.github/workflows/release.yml` (at the repository root) sees the new `VERSION`, builds the release zip described in `TESTING.md`, tags the commit `vX.Y.Z` and creates the GitHub release with that version's changelog section as its notes. No manual tagging is needed.
- Until 1.0, a minor bump (0.x.0) means a new stage or feature set, and a patch bump (0.x.y) means fixes and tweaks.
- Run the smoke test before pushing, and add checks to it for new behaviour:
  `NODE_PATH="$(npm root -g)" node browser/tests/smoke.js` (from the repository root)
- For UI changes, take headless screenshots at about 1400 px wide and at tablet size (about 1180 × 820), and look at them before calling the work done. Phones aren't supported, so there's no phone layout to check.
