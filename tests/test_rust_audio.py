"""Phase 2 audio port parity: the Rust resolution decisions in
`castmane._core` must match `castmane.audio` exactly. `pactl` listing
stays Python-side in both paths, so alias cases resolve identically.
Skips when the extension is not built; the fallback path is exercised
by monkeypatching `audio._rust_core` to None.
"""
from types import SimpleNamespace

import pytest

core = pytest.importorskip("castmane._core")

import castmane.audio as audio  # noqa: E402


@pytest.mark.parametrize("mode", ["mic", "DESKTOP", " Both ", "bogus", "", None])
def test_normalize_mode_parity(monkeypatch, mode):
    rust_out = audio.normalize_audio_mode(mode)
    monkeypatch.setattr(audio, "_rust_core", None)
    assert rust_out == audio.normalize_audio_mode(mode)


def test_normalize_mode_rust_values():
    assert core.audio_normalize_mode("DESKTOP") == "desktop"
    assert core.audio_normalize_mode("bogus") == "mic"
    assert audio.normalize_audio_mode(" Both ") == "both"


@pytest.mark.parametrize("value", ["", "auto", "Default", " mic ", "usb-mic", None])
def test_resolve_mic_parity(monkeypatch, value):
    rust_out = audio.resolve_mic_source(value)
    monkeypatch.setattr(audio, "_rust_core", None)
    assert rust_out == audio.resolve_mic_source(value)


@pytest.mark.parametrize("value", ["my.monitor", " sink.monitor "])
def test_resolve_desktop_explicit_parity(monkeypatch, value):
    rust_out = audio.resolve_desktop_source(value)
    monkeypatch.setattr(audio, "_rust_core", None)
    assert rust_out == audio.resolve_desktop_source(value)


def test_detect_monitor_parity(monkeypatch):
    srcs = ["a", "sink.monitor", "b.monitor"]
    assert audio.detect_monitor_source(srcs) == "sink.monitor"
    monkeypatch.setattr(audio, "_rust_core", None)
    assert audio.detect_monitor_source(srcs) == "sink.monitor"
    assert audio.detect_monitor_source([]) == ""


@pytest.mark.parametrize("legacy,mic,desk", [
    (2.0, 1.0, 1.0),   # legacy fallback applies to both
    (2.0, 1.5, 1.0),   # explicit mic wins; legacy ignored
    (9.0, 1.0, 1.0),   # clamped to 5.0 ceiling
    (0.5, 0.25, 3.0),
    ("junk", 1.0, 1.0),  # garbage float -> 1.0 like clamp_gain
])
def test_effective_gains_parity(monkeypatch, legacy, mic, desk):
    cfg = SimpleNamespace(audio_gain=legacy, mic_gain=mic, desktop_gain=desk)
    rust_out = audio.effective_gains(cfg)
    monkeypatch.setattr(audio, "_rust_core", None)
    assert rust_out == audio.effective_gains(cfg)


def test_clamp_gain_rust():
    assert core.audio_clamp_gain(9.0) == 5.0
    assert core.audio_clamp_gain(-2.0) == 0.0
    assert core.audio_clamp_gain(1.25) == 1.25
