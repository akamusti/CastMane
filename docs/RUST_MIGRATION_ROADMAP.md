# CastMane — Python → Rust Migration Roadmap

> Source plan: [#17](https://github.com/akamusti/CastMane/issues/17). This document makes those decisions permanent in the repository.

## Goal

Move CastMane from Python/PySide6 to Rust. This is not a one-shot translation but a **phased migration**: recording core first, then helper modules, and the UI last. Each phase preserves existing behavior and is verified independently.

**Status (2026-12-21):** Phase 0 complete. Phase 1 code-complete — crash-safe `.part` core, X11 argv/signal lifecycle, and the portal pipeline + zbus negotiation are ported, wired with Python fallbacks, and pinned by parity tests; the only open Phase 1 item is the real-hardware portal recording run (interactive share dialog), which needs a person at the machine. Phase 2 complete (audio, i18n, theme, icons, config — each with Python fallback and parity tests). Phase 3 complete: toolkit (GTK4-rs) + skeleton, Output pilot page, reusable custom widgets, Studio transport, Capture/Audio/Region/Settings pages, shortcuts/tray, countdown/recovery, preview/camera/replay, and the parity gate (headless suites + real-ffmpeg pause/stop/replay-save integration tests) are done, with a **brand-new interface design** (old Qt UI is not the visual template). The Python UI remains as fallback until Phase 4 packaging cuts over. Current version: 0.9.33.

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

Scope: `src/castmane/recorder.py`, `src/castmane/backends/portal.py`, `src/castmane/backends/__init__.py` (23, unchanged). Rust counterparts: `rust/castmane-core/src/{lib,x11,proc,portal}.rs`, `rust/castmane-py/src/{lib,portal_session}.rs`.

- [x] Port `finalize_part`, `final_name_for_part`, `find_stale_parts`, `recover_part` to Rust. Keep the empty/zero-byte rules exactly as they are. (Implemented in `castmane-core`, exposed via `castmane._core`, and wired into `recorder.py` with a Python fallback when the extension is absent.)
- [x] Port `FfmpegX11Recorder` to `std::process::Command` (arguments as a list, no `shell`) and the signal order to `nix`. (argv assembly + SIGINT→SIGTERM→SIGKILL / SIGSTOP / SIGCONT lifecycle are in Rust via `nix`; process spawn stays `subprocess.Popen` list-form on the Python side so the existing watchdog/thread integration is untouched. Device/source resolution remains Python until Phase 2.)
- [x] Port `PortalRecorder` to `zbus` for ScreenCast D-Bus; keep runtime signature discovery (session_handle type, `Start` argument order — no hardcoding); keep `gst-launch` as a subprocess. (Done: `castmane-py` `PortalSession` uses the zbus blocking API and discovers ScreenCast signatures from the broker introspection at runtime via `castmane-core::portal::parse_screencast_signatures`; gst-launch argv assembly (`build_cmd`/`build_replay_cmd`/`_mux_tail`/`_pulsesrc_branch`) is ported to `castmane-core::portal` with byte-identical parity tests; `portal.py` delegates when `castmane._core` is present and keeps the dbus-next implementation as fallback. Verified headless: pipeline parity matrix + live-broker introspection smoke. A full recording through the interactive share dialog on real Wayland hardware is still pending a human-run check.)
- [x] Backend selection stays `WAYLAND_DISPLAY` / `XDG_SESSION_TYPE`; no manual override. (`backends/__init__.py` untouched by the migration.)
- [x] If pause is active during stop, resume first so the trailer is written cleanly. (Preserved in both backends' `stop()`; pause/resume signals themselves now delegate to Rust `nix` when available.)
- [x] Translate Rust `Result` to Python exceptions via PyO3 so the existing UI error handling keeps working. (`io::Error` → `OSError` for `.part`/signal calls; portal negotiation failures → `RuntimeError`, matching the Python backend's error surface.)

**Exit criteria:** the existing pytest suite passes through PyO3; subprocesses are mocked in headless mode and the portal is verified on real Wayland hardware; `ffprobe` output matches the reference. (Met except the real-hardware portal recording run — see the portal bullet above.)

## Phase 2 — Config, i18n and helpers (low risk)

Scope: `config.py` (414), `i18n.py` (403), `audio.py` (94), `theme.py` (412), `icons.py` (251).

- [x] Port `AppConfig` to `serde`; keep the guarantee that `save()/load()/from_dict()` **never raise** (broken/old file = defaults). (`castmane-core::config` parses settings JSON with serde_json, replicating Python semantics exactly — legacy gain inheritance, preset override rules, poison-field whole-file defaults, Python `bool()`/`int()` quirks; `from_dict` delegates when the extension is present, `save()` never-raises path unchanged. The dataclass itself stays Python until the Phase 3 UI port.)
- [x] Port `i18n` with tests for exact `en`/`tr` key parity and the English fallback. (Tables generated from `STRINGS` into `castmane-core::i18n`; `get`/`normalize` delegate with Python fallback; parity test covers every string in both languages.)
- [x] Keep audio rules: `avenc_aac` on Wayland, `aac` on X11, `audio_gain ≤ 5.0`. (Resolution decisions ported to `castmane-core::audio` — mode/alias/monitor-pick/gain-clamp incl. legacy fallback — wired with Python fallback; `pactl` listing stays Python-side. Encoder choice per backend unchanged.)
- [x] Move theme and icon data into Rust data modules. (Theme: token tables generated into `castmane-core::theme_data`, normalize/get/luminance in Rust with Python fallback. Icons: geometry command tables + kind classification in `castmane-core::icons`, replayed onto QPainterPath in Python with the identical Qt calls; hand-written branches kept as fallback.)

**Exit criteria:** broken/old settings file test and i18n key parity test pass. (Met.)

## Phase 3 — UI (largest piece of work)

**Design direction (decided 2026-12-21): a brand-new interface, not a replica of the old Qt UI.** The user found the old interface poor and explicitly wants a fresh design. Behaviour and feature parity with the Python UI still apply (record/stop/pause/replay, tabs' contents, tray, shortcuts, theme/i18n switching, recovery flow) — but layout, visual language and widget composition are designed from scratch for GTK4, not translated widget-for-widget from `app.py`. When in doubt: keep the behaviour, drop the old look.

Scope: `app.py` (3,512), `preview.py` (542), `replay.py` (230), `camera.py` (168).

- [x] Toolkit choice: **GTK4-rs — decided 2026-12-21 with user approval** (Wayland support, works alongside the existing GStreamer/FFmpeg processes). `rust/castmane-ui` skeleton builds and opens a window (verified: `--version` smoke + 3s live run). Build needs GTK4 dev files (`sudo dnf install gtk4-devel` on Fedora; see `rust/README.md`).
- [x] Custom widgets: `Switch`, `SegmentedControl`, `RecordButton`, `StatusDot`, `MarkTile`. (Implemented as reusable GTK controls in `castmane-ui::widgets`; the Output page now uses `SegmentedControl` for the MP4/MKV choice. The remaining controls are available for the later transport and tab work without adding a demo panel to the pilot.)
- [x] Tabs: Studio / Capture / Audio / Region / Output / Settings, plus transport and status bar. (All six pages present in the new design; transport/status in Studio.)
- [x] Studio transport: Record/Stop, Pause/Resume, elapsed time excluding pauses, and status indicators. The GTK worker uses the X11 FFmpeg or Wayland portal/GStreamer backend according to the session. Real-device recording remains part of the final parity gate.
- [x] Capture and Audio pages: persist source, quality, cursor, audio channels and gains through the shared settings file. X11 supports window IDs and interactive region selection; Wayland uses portal source types. Audio uses the existing AAC encoders and per-source gain limits. Region controls are described below.
- [x] Region page: configure and reset fixed X11 rectangles with 1080p/720p presets. Wayland keeps source selection in the system sharing dialog.
- [x] Settings page: shared language and theme choices, Rust translation and theme tables, live theme application and language refresh after active recordings finish.
- [x] Window shortcuts and Linux StatusNotifier tray: configurable keys, visibility, recording, output folder and quit actions. Closing during recording hides the window when a tray host is available.
- [x] System tray, shortcuts, theme/i18n switching, countdown, recovery flow. (Tray/shortcuts/theme/language landed earlier; countdown with cancel + pause-aware auto-stop and the startup `.part` recovery dialog — restore/discard/later, `CASTMANE_NO_RECOVERY` opt-out — added in the countdown/recovery PR.)
- [x] Preview/camera/replay: `gstreamer-rs` or subprocess for the GStreamer pipeline? **Subprocess is recommended** to preserve current behavior. (Done via subprocesses: screen preview is a GtkVideo over the growing recording file; camera preview is a persistent gst-launch v4l2src→jpegenc→multifilesink subprocess polled by the UI, with draggable/resizable PiP geometry persisted like Python; camera embeds into both recorder backends; replay ring runs as a second ffmpeg segment encoder on X11 / the portal tee branch on Wayland, saved losslessly via ffmpeg concat with a MarkTile result tile.)
- [x] Strategy: do not translate the whole UI at once. Pilot with Output, then port the remaining tabs. The GTK Output page loads and saves folder, format and filename prefix through the shared AppConfig settings file. Other settings are preserved. The recorder and remaining tabs are still pending.

**Exit criteria:** GTK headless tests; recording/pause/stop/replay, theme, i18n, tray and file picker behavior at parity. The old Python UI is not removed during the pilot phase. (Met, with one honest exception: verified headless — unit suites for countdown/recovery/preview geometry/camera/replay logic, plus real-ffmpeg integration tests for pause→stop→finalize (ffprobe-verified) and replay concat saving. The interactive Wayland portal recording run still needs a human at the dialog — same pending check as Phase 1. The Python UI stays in place until Phase 4 packaging switches the shipped entrypoint to `castmane-ui`.)

## Phase 4 — Packaging and release

- [x] PyInstaller → `cargo build --release` + AppImage; update `packaging/build-appimage.sh`, keep using `.venv-appimage`, never touch the normal `.venv`. (Done: script now builds `castmane-ui` with cargo and bundles its GTK library closure + media module into the AppImage; no venv is created any more and the normal `.venv` is untouched. PyInstaller spec/entry and the `packaging` extra removed. Shipped entrypoint is now the GTK binary; the Python UI remains in-tree as fallback source.)
- [x] Update `README.md` and `README.tr.md` in sync. (Both describe the GTK AppImage as the shipped product and the Rust source build; the legacy Python UI is documented as fallback.)
- [ ] No version jumping: current version is 0.9.36; minor/major only with explicit user approval. Phases arrive as patch/feature PRs.
- [x] Smoke test: `AppImage --help` and offscreen startup. (Done in the packaging PR: `CastMane-0.9.34-x86_64.AppImage --version`/`--help` pass and a live startup run stayed in the event loop.)
- [ ] `.AppImage`, `AppDir/`, `build/` and `dist/` must never be committed (release assets only).

## Open questions / decisions

1. UI toolkit: GTK4-rs (recommended) or another toolkit?
2. Migration strategy: core first via PyO3 (recommended), or a full Rust rewrite from the start?
3. Real Wayland hardware is not available in this environment — Phase 1's portal work needs two-stage verification: mocked/headless tests (done: parity matrix + live-broker introspection) plus a real-device run through the interactive share dialog (pending, human-run).
4. GStreamer integration: `gstreamer-rs` or subprocess (recommended: subprocess)?

## Workflow

Every phase and every fix gets **its own branch and PR**: `feat/rust-core` / `fix/<topic>`; put `Closes #<n>` at the end of the PR body; `pytest -q` + `ruff check` clean in every PR; commit and push messages in English, conventional format. Phases 0–1 landed as PRs #19–#21 plus the portal PR; this document tracks what remains (Phase 2 helpers, Phase 3 UI, Phase 4 packaging).

Generated with opencode/hy4-flash-free
