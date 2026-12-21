"""Phase 1 X11 port parity: the Rust argv assembly and signal lifecycle
in `castmane._core` must reproduce the Python `FfmpegX11Recorder`
behaviour exactly (list argv, no shell; SIGINT -> SIGTERM -> SIGKILL;
pause = SIGSTOP). Skips when the extension is not built.
"""
import subprocess
import time
from pathlib import Path

import pytest

core = pytest.importorskip("castmane._core")

import castmane.recorder as recorder  # noqa: E402
from castmane.config import AppConfig  # noqa: E402
from castmane.recorder import FfmpegX11Recorder, capture_input_args  # noqa: E402


def _build_both(monkeypatch, cfg, tmp):
    """Same build_cmd through Rust and through the Python fallback."""
    rust_cmd = FfmpegX11Recorder(cfg).build_cmd(tmp)
    monkeypatch.setattr(recorder, "_rust_core", None)
    py_cmd = FfmpegX11Recorder(cfg).build_cmd(tmp)
    return rust_cmd, py_cmd


def test_capture_args_parity(tmp_path, monkeypatch):
    cfg = AppConfig(output_dir=tmp_path, region_x=5, region_y=6,
                    region_w=800, region_h=600, fps=60, window_id=7)
    assert capture_input_args(cfg) == list(
        core.build_capture_args(recorder._x11_spec(cfg)))
    monkeypatch.setattr(recorder, "_rust_core", None)
    # fallback must agree too
    assert capture_input_args(cfg, interactive=True) == [
        "-window_id", "7", "-f", "x11grab", "-draw_mouse", "1",
        "-video_size", "800x600", "-grab_x", "5", "-grab_y", "6",
        "-show_region", "1", "-framerate", "60", "-i",
        capture_input_args(cfg)[-1],
    ]


@pytest.mark.parametrize("kw", [
    {},  # default mp4, audio on (mic)
    {"audio_enabled": False},
    {"audio_mode": "desktop", "audio_desktop_source": "sink.monitor",
     "desktop_gain": 2.0},
    {"audio_mode": "both", "audio_desktop_source": "sink.monitor",
     "mic_gain": 1.5, "desktop_gain": 0.5},
    {"audio_mode": "mic", "mic_gain": 2.0},
    {"output_format": "mkv"},
    {"region_x": 1, "region_y": 2, "region_w": 640, "region_h": 480},
    {"window_id": 99},
    {"camera_enabled": True, "camera_embed": True,
     "camera_device": "/dev/video0", "audio_mode": "both",
     "audio_desktop_source": "sink.monitor", "mic_gain": 1.25},
    {"camera_enabled": True, "camera_embed": True,
     "camera_device": "/dev/video0", "audio_enabled": False},
])
def test_build_cmd_parity(tmp_path, monkeypatch, kw):
    cfg = AppConfig(output_dir=tmp_path, **kw)
    rust_cmd, py_cmd = _build_both(monkeypatch, cfg, tmp_path / "take.mp4.part")
    assert rust_cmd == py_cmd


def _proc_state(pid):
    stat = Path(f"/proc/{pid}/stat").read_text()
    return stat[stat.rfind(")") + 2]


def test_signal_lifecycle_real_process():
    if not Path("/proc/self/stat").exists():
        pytest.skip("no /proc")
    proc = subprocess.Popen(["sleep", "30"])
    try:
        core.pause_process(proc.pid)
        deadline = time.time() + 2
        while _proc_state(proc.pid) != "T" and time.time() < deadline:
            time.sleep(0.01)
        assert _proc_state(proc.pid) == "T"  # SIGSTOP froze it

        core.resume_process(proc.pid)
        deadline = time.time() + 2
        while _proc_state(proc.pid) == "T" and time.time() < deadline:
            time.sleep(0.01)
        assert _proc_state(proc.pid) != "T"

        started = time.time()
        core.stop_process(proc.pid)  # SIGINT escalation path
        assert time.time() - started < 5
        assert proc.wait(timeout=5) is not None  # Python reaps its child
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)
