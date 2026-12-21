"""Phase 1 portal port parity: Rust gst-launch argv assembly must
reproduce the Python PortalRecorder pipeline exactly. The zbus
session negotiation itself needs a real interactive Wayland dialog
(two-stage verification, see docs/RUST_MIGRATION_ROADMAP.md) — here we
only smoke-test that PortalSession can introspect a live broker
without starting a share.
"""
import re
from pathlib import Path

import pytest

core = pytest.importorskip("castmane._core")

import castmane.backends.portal as portal_mod  # noqa: E402
from castmane.backends.portal import PortalRecorder  # noqa: E402
from castmane.config import AppConfig  # noqa: E402


def _both_cmds(monkeypatch, cfg, replay_dir=None, replay_files=0):
    tmp = Path("/tmp/take.mkv.part")
    rust_cmd = PortalRecorder(cfg).build_cmd(42, 9, tmp, replay_dir, replay_files)
    monkeypatch.setattr(portal_mod, "_rust_core", None)
    py_cmd = PortalRecorder(cfg).build_cmd(42, 9, tmp, replay_dir, replay_files)
    return rust_cmd, py_cmd


@pytest.mark.parametrize("kw", [
    {},  # default: mic audio
    {"audio_enabled": False},
    {"audio_mode": "desktop", "audio_desktop_source": "sink.monitor",
     "desktop_gain": 2.0},
    {"audio_mode": "both", "audio_desktop_source": "sink.monitor",
     "mic_gain": 1.5, "desktop_gain": 0.5},
    {"camera_enabled": True, "camera_embed": True,
     "camera_device": "/dev/video0"},
    {"camera_enabled": True, "camera_embed": True,
     "camera_device": "/dev/video0", "audio_mode": "both",
     "audio_desktop_source": "sink.monitor"},
])
def test_portal_build_cmd_parity(tmp_path, monkeypatch, kw):
    cfg = AppConfig(output_dir=tmp_path, **kw)
    rust_cmd, py_cmd = _both_cmds(monkeypatch, cfg)
    assert rust_cmd == py_cmd
    assert rust_cmd[0] == "gst-launch-1.0"
    assert "path=42" in rust_cmd and "fd=9" in rust_cmd


def test_portal_build_cmd_replay_ring_parity(tmp_path, monkeypatch):
    cfg = AppConfig(output_dir=tmp_path, replay_enabled=True, audio_enabled=True)
    ring = tmp_path / "replay"
    rust_cmd, py_cmd = _both_cmds(monkeypatch, cfg, ring, 3)
    assert rust_cmd == py_cmd
    assert "splitmuxsink" in rust_cmd
    assert "rmux.audio_0" in rust_cmd


def test_portal_replay_cmd_parity(monkeypatch):
    cfg = AppConfig()
    rec = PortalRecorder(cfg)
    rec._stream_node, rec._stream_fd = 42, 9
    rust_cmd = rec.build_replay_cmd(Path("/tmp/seg.mkv"))
    monkeypatch.setattr(portal_mod, "_rust_core", None)
    # fallback reads the same stream fields
    py_cmd = rec.build_replay_cmd(Path("/tmp/seg.mkv"))
    assert rust_cmd == py_cmd


def test_portal_token_shape():
    token = core.portal_new_token("castmane")
    assert re.fullmatch(r"castmane\d+_\d+_\d+", token)
    assert core.portal_new_token("castmane") != token


def test_portal_session_introspects_live_broker():
    """Construction only introspects the broker (no dialog, no share).
    Skips when no session portal is reachable (CI/headless)."""
    try:
        session = core.PortalSession()
    except RuntimeError as e:
        pytest.skip(f"no live portal broker: {e}")
    session.close()  # never started: must be a safe no-op
