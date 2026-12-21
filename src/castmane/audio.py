"""Audio source resolution: microphone, desktop (system sound), or both.

Why this module exists: PulseAudio/PipeWire exposes the microphone as the
default source and desktop audio as a `.monitor` source of the current sink.
Recording "the screen's sound" therefore needs a *different* device than the
mic, and recording both needs *two* inputs mixed together. This module keeps
that device logic in one place so both backends (ffmpeg/X11 and
GStreamer/portal) share it.

- Mic source: ``AppConfig.audio_source`` ("auto"/"default"/"mic" -> "default").
- Desktop source: ``AppConfig.audio_desktop_source`` ("auto" -> the first
  `.monitor` source reported by `pactl`, "" when none is found).
"""
from __future__ import annotations

import shutil
import subprocess

# Optional Rust core (Phase 2, see docs/RUST_MIGRATION_ROADMAP.md): the
# pure resolution decisions delegate to castmane-core::audio when the
# extension is built; `pactl` listing stays here. Absent extension =
# the original Python implementations below, unchanged.
try:
    from . import _core as _rust_core
except ImportError:  # extension not built on this machine
    _rust_core = None  # type: ignore[assignment]

MIC_ALIASES = ("", "auto", "default", "mic")
DESKTOP_ALIASES = ("", "auto")


def normalize_audio_mode(mode: str) -> str:
    """Clamp any input to "mic", "desktop" or "both" (fallback: "mic")."""
    if _rust_core is not None:
        return _rust_core.audio_normalize_mode(mode or "")
    m = (mode or "").strip().lower()
    return m if m in ("mic", "desktop", "both") else "mic"


def list_pulse_sources() -> list[str]:
    """Return PulseAudio source names via `pactl list short sources`.

    Returns [] when pactl is missing or fails (e.g. bare PipeWire without
    the pulse-compat CLI). Never raises.
    """
    if shutil.which("pactl") is None:
        return []
    try:
        r = subprocess.run(
            ["pactl", "list", "short", "sources"],
            capture_output=True, timeout=5, check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return []
    if r.returncode != 0:
        return []
    names: list[str] = []
    for line in r.stdout.decode(errors="replace").splitlines():
        parts = line.split()
        if len(parts) >= 2:
            names.append(parts[1])
    return names


def detect_monitor_source(sources: list[str] | None = None) -> str:
    """Pick the desktop-audio (`.monitor`) source, or "" when there is none.

    `sources` is injectable for tests; when None it is read from pactl.
    """
    if sources is None:
        sources = list_pulse_sources()
    if _rust_core is not None:
        return _rust_core.audio_detect_monitor(list(sources))
    for name in sources:
        if name.endswith(".monitor"):
            return name
    return ""


def resolve_mic_source(value: str) -> str:
    """Map mic aliases to the PulseAudio "default" device."""
    if _rust_core is not None:
        return _rust_core.audio_resolve_mic(value or "")
    if (value or "").strip().lower() in MIC_ALIASES:
        return "default"
    return value.strip()


def resolve_desktop_source(value: str) -> str:
    """Map "auto" to the detected `.monitor` device ("" when not found)."""
    if _rust_core is not None:
        detected = (
            detect_monitor_source()
            if (value or "").strip().lower() in DESKTOP_ALIASES
            else ""
        )
        return _rust_core.audio_resolve_desktop(value or "", detected)
    if (value or "").strip().lower() in DESKTOP_ALIASES:
        return detect_monitor_source()
    return value.strip()


def effective_gains(cfg) -> tuple[float, float]:
    """Per-source (mic, desktop) gains with legacy `audio_gain` fallback.

    Old settings files only have `audio_gain`: when both new gains are at
    default (1.0) but the legacy master is not, the master applies to both.
    """
    if _rust_core is not None:
        def _f(v):
            try:
                return float(v)
            except (TypeError, ValueError):
                return 1.0

        return _rust_core.audio_effective_gains(
            _f(getattr(cfg, "audio_gain", 1.0)),
            _f(getattr(cfg, "mic_gain", 1.0)),
            _f(getattr(cfg, "desktop_gain", 1.0)),
        )
    from .config import clamp_gain

    legacy = clamp_gain(getattr(cfg, "audio_gain", 1.0))
    mic = clamp_gain(getattr(cfg, "mic_gain", 1.0))
    desk = clamp_gain(getattr(cfg, "desktop_gain", 1.0))
    if mic == 1.0 and desk == 1.0 and legacy != 1.0:
        return legacy, legacy
    return mic, desk
