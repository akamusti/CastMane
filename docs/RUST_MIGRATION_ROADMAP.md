# CastMane — Python → Rust Migration Roadmap

> Source plan: [#17](https://github.com/akamusti/CastMane/issues/17). This document makes those decisions permanent in the repository.

## Goal

Move CastMane from Python/PySide6 to Rust. This is not a one-shot translation but a **phased migration**: recording core first, then helper modules, and the UI last. Each phase preserves existing behavior and is verified independently.

## Why incremental?

- The codebase is ~7,181 lines; `app.py` alone is 3,512 lines. The UI is the largest and riskiest block.
- Invariants that must be preserved: `finalize_part()` never promotes an empty/zero-byte `.part` file and never deletes crash leftovers; shutdown order is `SIGINT → SIGTERM → SIGKILL`; pause = `SIGSTOP`, resume = `SIGCONT`, and resume must happen first on stop; portal signatures are discovered at runtime; `AppConfig.save/load/from_dict` never raise; `shell=True` is forbidden.
- Changing the core and the UI at the same time multiplies regression risk. Moving the core first and calling it from Python via PyO3 is the safest path.

## Phase 0 — Preparation (no behavior change)

- [x] Create a Cargo workspace and `castmane-core` crate under `rust/` (independent of Python packaging).
- [x] Add a PyO3 + maturin bridge `castmane._core` callable from Python; register it as an optional dependency in `pyproject.toml`.
- [x] Golden test set: pin the existing pytest suite as reference behavior; rerun the same scenarios through Rust in every phase (`tests/test_rust_core.py` parity tests).
- [x] `ffprobe` evidence: save the codec/container/metadata output of current recordings as fixtures (`tests/fixtures/ffprobe_reference.json`).

**Exit criteria:** the Rust module imports from Python, no behavior changed, `pytest -q` + `ruff check` clean.

## Phase 1 — Crash-safe core (highest value)

Scope: `src/castmane/recorder.py` (392), `src/castmane/backends/portal.py` (641), `src/castmane/backends/__init__.py` (23).

- [x] Port `finalize_part`, `final_name_for_part`, `find_stale_parts`, `recover_part` to Rust. Keep the empty/zero-byte rules exactly as they are. (Implemented in `castmane-core`, exposed via `castmane._core`, and wired into `recorder.py` with a Python fallback when the extension is absent.)
- [x] Port `FfmpegX11Recorder` to `std::process::Command` (arguments as a list, no `shell`) and the signal order to `nix`. (argv assembly + SIGINT→SIGTERM→SIGKILL / SIGSTOP / SIGCONT lifecycle are in Rust via `nix`; process spawn stays `subprocess.Popen` list-form on the Python side so the existing watchdog/thread integration is untouched. Device/source resolution remains Python until Phase 2.)
- [ ] Port `PortalRecorder` to `zbus` for ScreenCast D-Bus; keep runtime signature discovery (session_handle type, `Start` argument order — no hardcoding); keep `gst-launch` as a subprocess.
- [ ] Backend selection stays `WAYLAND_DISPLAY` / `XDG_SESSION_TYPE`; no manual override.
- [ ] If pause is active during stop, resume first so the trailer is written cleanly.
- [ ] Translate Rust `Result` to Python exceptions via PyO3 so the existing UI error handling keeps working.

**Exit criteria:** the existing pytest suite passes through PyO3; subprocesses are mocked in headless mode and the portal is verified on real Wayland hardware; `ffprobe` output matches the reference.

## Phase 2 — Config, i18n and helpers (low risk)

Scope: `config.py` (414), `i18n.py` (403), `audio.py` (94), `theme.py` (412), `icons.py` (251).

- [ ] Port `AppConfig` to `serde`; keep the guarantee that `save()/load()/from_dict()` **never raise** (broken/old file = defaults).
- [ ] Port `i18n` with tests for exact `en`/`tr` key parity and the English fallback.
- [ ] Keep audio rules: `avenc_aac` on Wayland, `aac` on X11, `audio_gain ≤ 5.0`.
- [ ] Move theme and icon data into Rust data modules.

**Exit criteria:** broken/old settings file test and i18n key parity test pass.

## Phase 3 — UI (largest piece of work)

Scope: `app.py` (3,512), `preview.py` (542), `replay.py` (230), `camera.py` (168).

- [ ] Toolkit choice: **GTK4-rs is recommended** (Wayland support, works alongside the existing GStreamer/FFmpeg processes). `slint`/`iced` are alternatives — this is an architectural decision and needs user approval.
- [ ] Custom widgets: `Switch`, `SegmentedControl`, `RecordButton`, `StatusDot`, `MarkTile`.
- [ ] Tabs: Studio / Capture / Audio / Region / Output / Settings, plus transport and status bar.
- [ ] System tray, shortcuts, theme/i18n switching, countdown, recovery flow.
- [ ] Preview/camera/replay: `gstreamer-rs` or subprocess for the GStreamer pipeline? **Subprocess is recommended** to preserve current behavior.
- [ ] Strategy: do not translate the whole UI at once. Pilot with a single tab (e.g. Output/Settings), find the gaps, then port the remaining tabs.

**Exit criteria:** GTK headless tests; recording/pause/stop/replay, theme, i18n, tray and file picker behavior at parity. The old Python UI is not removed during the pilot phase.

## Phase 4 — Packaging and release

- [ ] PyInstaller → `cargo build --release` + AppImage; update `packaging/build-appimage.sh`, keep using `.venv-appimage`, never touch the normal `.venv`.
- [ ] Update `README.md` and `README.tr.md` in sync.
- [ ] No version jumping: current version is 0.9.12; minor/major only with explicit user approval. Phases arrive as patch/feature PRs.
- [ ] Smoke test: `AppImage --help` and offscreen startup.
- [ ] `.AppImage`, `AppDir/`, `build/` and `dist/` must never be committed (release assets only).

## Open questions / decisions

1. UI toolkit: GTK4-rs (recommended) or another toolkit?
2. Migration strategy: core first via PyO3 (recommended), or a full Rust rewrite from the start?
3. Real Wayland hardware is not available in this environment — Phase 1's portal work needs two-stage verification: mocked tests plus a real-device run.
4. GStreamer integration: `gstreamer-rs` or subprocess (recommended: subprocess)?

## Workflow

Every phase and every fix gets **its own branch and PR**: `feat/rust-core` / `fix/<topic>`; put `Closes #<n>` at the end of the PR body; `pytest -q` + `ruff check` clean in every PR; commit and push messages in English, conventional format. This document is a plan and contains no working code; once approved, Phase 0 starts on its own branch.

Generated with opencode/hy4-flash-free
