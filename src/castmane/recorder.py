"""Crash-safe recording core.

Design note (a cure for OBS-style crashes):
- ffmpeg/GStreamer writes with `-movflags frag_keyframe+empty_moov`:
  the moov atom is written piecewise, not once at the end, so the file
  stays playable even if the process is killed.
- Recording goes to an `.mp4.part` file; on successful stop it is moved
  to the final name with atomic `os.replace()`.
- Watchdog: if the encoder process dies unexpectedly, the last ~5s of log
  is kept and the UI shows "saved: X.mp4.part".
"""
from __future__ import annotations

import os
import signal
import subprocess
import threading
import time
from dataclasses import dataclass
from pathlib import Path

from .config import AppConfig

# Optional Rust core (Phase 1 wiring, see docs/RUST_MIGRATION_ROADMAP.md):
# when the `castmane._core` extension is built it backs the `.part`
# helpers below; when it is absent the pure-Python implementations run.
# Either way the observable behaviour is identical — the Rust side is
# pinned to the Python reference by tests/test_rust_core.py. The
# extension returns paths as `str` (PyO3 PathBuf conversion), so the
# wrappers convert results back to `Path` to keep the public types.
try:
    from . import _core as _rust_core
except ImportError:  # extension not built on this machine
    _rust_core = None  # type: ignore[assignment]


def finalize_part(tmp: Path, final: Path) -> Path | None:
    """Crash-safe finish: atomically rename `.part` to final if healthy.

    On kill/crash the `.part` file stays in place and remains playable
    thanks to fragmented MP4."""
    if _rust_core is not None:
        done = _rust_core.finalize_part(tmp, final)
        return Path(done) if done is not None else None
    if tmp.exists() and tmp.stat().st_size > 0:
        os.replace(tmp, final)
        return final
    return None


def final_name_for_part(tmp: Path) -> Path:
    """Strip the trailing `.part` suffix: `take.mp4.part` -> `take.mp4`."""
    if _rust_core is not None:
        return Path(_rust_core.final_name_for_part(tmp))
    name = tmp.name
    if name.endswith(".part"):
        return tmp.with_name(name[: -len(".part")])
    return tmp.with_suffix("")


def find_stale_parts(output_dir: Path) -> list[Path]:
    """List leftover `.part` files from interrupted recordings.

    Never raises: an unreadable output dir means "nothing to recover".
    """
    if _rust_core is not None:
        return [Path(p) for p in _rust_core.find_stale_parts(output_dir)]
    try:
        target = Path(output_dir)
        if not target.is_dir():
            return []
        return sorted(p for p in target.glob("*.part") if p.is_file())
    except OSError:
        return []


def recover_part(tmp: Path) -> Path | None:
    """Promote one leftover `.part` via the crash-safe atomic rename.

    Empty files are not promoted (same rule as `finalize_part`).
    """
    if _rust_core is not None:
        done = _rust_core.recover_part(tmp)
        return Path(done) if done is not None else None
    return finalize_part(Path(tmp), final_name_for_part(Path(tmp)))


def format_file_size(nbytes: int) -> str:
    """Human size for the recent-recordings list: `800 KB`, `12.4 MB`."""
    try:
        kb = max(0, int(nbytes)) / 1024
    except (TypeError, ValueError):
        return "0 KB"
    if kb < 1024:
        return f"{kb:.0f} KB"
    return f"{kb / 1024:.1f} MB"


def list_recent_recordings(output_dir: Path, limit: int = 10) -> list[Path]:
    """Newest finished recordings first. Never raises; `.part`
    staging files are not recordings yet and are skipped."""
    try:
        target = Path(output_dir)
        if not target.is_dir():
            return []
        files = [
            p for p in (*target.glob("*.mp4"), *target.glob("*.mkv"))
            if p.is_file() and not p.name.endswith(".part")
        ]
        files.sort(key=lambda p: p.stat().st_mtime, reverse=True)
        return files[:max(1, limit)]
    except OSError:
        return []


def _x11_spec(cfg: AppConfig, interactive: bool = False):
    """Fill the Rust X11 spec from cfg fields shared by every command.

    Device/source resolution stays Python-side (audio/camera helpers are
    Phase 2); Rust owns the argv assembly from these resolved values.
    """
    spec = _rust_core.X11CmdSpec()
    spec.window_id = cfg.window_id
    spec.show_cursor = cfg.show_cursor
    spec.region_x = cfg.region_x
    spec.region_y = cfg.region_y
    spec.region_w = cfg.region_w
    spec.region_h = cfg.region_h
    spec.capture_mode = cfg.capture_mode
    spec.display = os.environ.get("DISPLAY", ":0")
    spec.fps = cfg.fps
    spec.interactive = interactive
    return spec


def capture_input_args(cfg: AppConfig, interactive: bool = False) -> list[str]:
    """X11 screen-capture input arguments, shared by the main recording and
    the replay-buffer encoder so both grab the exact same source.

    Video only (no audio inputs): the replay encoder is a second, cheap
    stream and its segments are joined without re-encoding. `interactive`
    adds `-select_region`; only the main recording asks for it, since a
    second encoder must not pop another crosshair prompt.
    """
    if _rust_core is not None:
        return list(_rust_core.build_capture_args(_x11_spec(cfg, interactive)))
    args: list[str] = []
    if cfg.window_id > 0:
        args += ["-window_id", str(cfg.window_id)]
    args += ["-f", "x11grab"]
    args += ["-draw_mouse", "1" if cfg.show_cursor else "0"]
    if cfg.region_w > 0 and cfg.region_h > 0:
        args += [
            "-video_size", f"{cfg.region_w}x{cfg.region_h}",
            "-grab_x", str(cfg.region_x),
            "-grab_y", str(cfg.region_y),
            "-show_region", "1",
        ]
    elif interactive and cfg.capture_mode == "ask" and cfg.window_id <= 0:
        args += ["-select_region", "1", "-show_region", "1"]
    args += ["-framerate", str(cfg.fps), "-i", os.environ.get("DISPLAY", ":0")]
    return args


@dataclass
class RecordingState:
    active: bool = False
    final_path: Path | None = None
    tmp_path: Path | None = None
    mkv_path: Path | None = None  # portal backend intermediate (MKV)
    started_at: float = 0.0
    last_error: str = ""
    paused: bool = False  # frozen via SIGSTOP
    pause_started: float = 0.0
    paused_total: float = 0.0  # total paused time


class FfmpegX11Recorder:
    """X11 fallback backend. Does not work on Wayland (gives black screen),
    but is ideal for testing the crash-safe core logic."""

    name = "ffmpeg (X11)"

    def __init__(self, cfg: AppConfig) -> None:
        self.cfg = cfg
        self.state = RecordingState()
        self._proc: subprocess.Popen[bytes] | None = None
        self._watchdog: threading.Thread | None = None
        self._stop_requested = threading.Event()

    def _build_cmd_rust(self, tmp: Path) -> list[str]:
        """Rust argv assembly (Phase 1): resolve devices/sources/gains
        with the existing Python helpers, then let castmane-core build
        the exact argv list the Python fallback below produces."""
        from .audio import (
            effective_gains,
            normalize_audio_mode,
            resolve_desktop_source,
            resolve_mic_source,
        )
        from .camera import (
            clamp_camera_position,
            clamp_camera_scale,
            resolve_camera_device,
        )
        from .config import normalize_format

        cfg = self.cfg
        cam_dev = ""
        if getattr(cfg, "camera_enabled", False) and getattr(
            cfg, "camera_embed", True
        ):
            cam_dev = resolve_camera_device(
                getattr(cfg, "camera_device", "auto"))
        spec = _x11_spec(cfg, interactive=True)
        spec.camera_device = cam_dev
        spec.camera_scale = clamp_camera_scale(
            getattr(cfg, "camera_scale", 0.22))
        spec.camera_pos_x = clamp_camera_position(
            getattr(cfg, "camera_pos_x", 0.72))
        spec.camera_pos_y = clamp_camera_position(
            getattr(cfg, "camera_pos_y", 0.66))
        spec.audio_enabled = cfg.audio_enabled
        if cfg.audio_enabled:
            mode = normalize_audio_mode(cfg.audio_mode)
            spec.audio_mode = mode
            if mode in ("mic", "both"):
                spec.mic_source = resolve_mic_source(cfg.audio_source)
            if mode in ("desktop", "both"):
                spec.desktop_source = resolve_desktop_source(
                    cfg.audio_desktop_source)
            spec.mic_gain, spec.desk_gain = effective_gains(cfg)
            spec.audio_bitrate_kbps = cfg.audio_bitrate_kbps
        spec.video_codec = cfg.video_codec
        spec.movflags = cfg.movflags
        spec.output_format = normalize_format(cfg.output_format)
        spec.tmp_path = str(tmp)
        return list(_rust_core.build_x11_cmd(spec))

    def build_cmd(self, tmp: Path) -> list[str]:
        if _rust_core is not None:
            return self._build_cmd_rust(tmp)
        from .audio import (
            effective_gains,
            normalize_audio_mode,
            resolve_desktop_source,
            resolve_mic_source,
        )
        from .config import normalize_format

        cmd = ["ffmpeg", "-y"]
        cmd += capture_input_args(self.cfg, interactive=True)
        # Camera picture-in-picture (OBS-style): a v4l2 input burned into
        # the frame via overlay. Position and size are normalised, so the
        # recorded PiP matches what the Studio preview shows. Preview-only
        # mode adds no input here (the Studio preview shows the camera
        # separately).
        from .camera import (
            clamp_camera_position,
            clamp_camera_scale,
            resolve_camera_device,
        )

        cam_dev = ""
        if getattr(self.cfg, "camera_enabled", False) and getattr(
            self.cfg, "camera_embed", True
        ):
            cam_dev = resolve_camera_device(
                getattr(self.cfg, "camera_device", "auto"))
        n_video_inputs = 1 + (1 if cam_dev else 0)
        ai = n_video_inputs  # first audio input index (shifts with camera)
        if cam_dev:
            cmd += ["-f", "v4l2", "-video_size", "320x240", "-i", cam_dev]
        if self.cfg.audio_enabled:
            # Audio mode selects the PulseAudio input(s):
            # "mic" -> default source, "desktop" -> .monitor device,
            # "both" -> two inputs mixed with amix.
            # NOTE: input indices shift by +1 when the camera input above
            # occupies slot 1 (`ai` already accounts for this).
            mode = normalize_audio_mode(self.cfg.audio_mode)
            if mode == "desktop":
                src = resolve_desktop_source(self.cfg.audio_desktop_source)
                cmd += ["-f", "pulse", "-i", src if src else "default"]
            elif mode == "both":
                mic = resolve_mic_source(self.cfg.audio_source)
                desk = resolve_desktop_source(self.cfg.audio_desktop_source)
                cmd += ["-f", "pulse", "-i", mic]
                cmd += ["-f", "pulse", "-i", desk if desk else "default"]
            else:
                src = resolve_mic_source(self.cfg.audio_source)
                cmd += ["-f", "pulse", "-i", src]
        cmd += [
            "-c:v", self.cfg.video_codec,
            "-pix_fmt", "yuv420p",
        ]
        # Filter stage. Without a camera the historic layout is kept
        # verbatim (single-source gain via `-filter:a`, no forced maps);
        # with a camera everything composes in one `-filter_complex`
        # (overlay + optional audio mix/gain) with explicit maps.
        if not cam_dev:
            if self.cfg.audio_enabled:
                cmd += ["-c:a", "aac", "-b:a", f"{self.cfg.audio_bitrate_kbps}k"]
                mode = normalize_audio_mode(self.cfg.audio_mode)
                mic_gain, desk_gain = effective_gains(self.cfg)
                if mode == "both":
                    # Mix mic (1:a) + desktop (2:a) down to one AAC track.
                    # Per-source gain keeps mic/desktop balanced (OBS-style mixer).
                    parts = []
                    if mic_gain != 1.0:
                        parts.append(f"[1:a]volume={mic_gain}[a0]")
                    else:
                        parts.append("[1:a]anull[a0]")
                    if desk_gain != 1.0:
                        parts.append(f"[2:a]volume={desk_gain}[a1]")
                    else:
                        parts.append("[2:a]anull[a1]")
                    parts.append(
                        "[a0][a1]amix=inputs=2:duration=longest:"
                        "dropout_transition=0[aout]"
                    )
                    filt = ";".join(parts)
                    cmd += ["-filter_complex", filt, "-map", "0:v", "-map", "[aout]"]
                # Software gain: no filter added at 1.0.
                elif mode == "desktop":
                    if desk_gain != 1.0:
                        cmd += ["-filter:a", f"volume={desk_gain}"]
                elif mic_gain != 1.0:
                    cmd += ["-filter:a", f"volume={mic_gain}"]
        else:
            # `scale2ref` sizes the camera relative to the captured frame
            # (h=-2 keeps the camera aspect ratio); the overlay x/y
            # expressions use the frame's own width/height, so the same
            # normalised position works at every resolution.
            scale = clamp_camera_scale(
                getattr(self.cfg, "camera_scale", 0.22))
            pos_x = clamp_camera_position(
                getattr(self.cfg, "camera_pos_x", 0.72))
            pos_y = clamp_camera_position(
                getattr(self.cfg, "camera_pos_y", 0.66))
            filters: list[str] = [
                f"[1:v][0:v]scale2ref=w=main_w*{scale:.4f}:h=-2[cam][base];"
                f"[base][cam]overlay=x=(W-w)*{pos_x:.4f}:"
                f"y=(H-h)*{pos_y:.4f},format=yuv420p[vout]"
            ]
            a_out: str | None = None
            if self.cfg.audio_enabled:
                cmd += ["-c:a", "aac", "-b:a", f"{self.cfg.audio_bitrate_kbps}k"]
                mode = normalize_audio_mode(self.cfg.audio_mode)
                mic_gain, desk_gain = effective_gains(self.cfg)
                if mode == "both":
                    parts = []
                    if mic_gain != 1.0:
                        parts.append(f"[{ai}:a]volume={mic_gain}[a0]")
                    else:
                        parts.append(f"[{ai}:a]anull[a0]")
                    if desk_gain != 1.0:
                        parts.append(f"[{ai + 1}:a]volume={desk_gain}[a1]")
                    else:
                        parts.append(f"[{ai + 1}:a]anull[a1]")
                    parts.append(
                        "[a0][a1]amix=inputs=2:duration=longest:"
                        "dropout_transition=0[aout]"
                    )
                    filters.append(";".join(parts))
                    a_out = "[aout]"
                elif mode == "desktop":
                    if desk_gain != 1.0:
                        filters.append(f"[{ai}:a]volume={desk_gain}[aout]")
                        a_out = "[aout]"
                elif mic_gain != 1.0:
                    filters.append(f"[{ai}:a]volume={mic_gain}[aout]")
                    a_out = "[aout]"
            cmd += ["-filter_complex", ";".join(filters)]
            cmd += ["-map", "[vout]"]
            if self.cfg.audio_enabled:
                cmd += ["-map", a_out if a_out else f"{ai}:a"]
        # The staging file name ends in `.part`, which hides the real
        # container from ffmpeg's extension-based muxer guess. Without an
        # explicit `-f` the encoder aborts with rc=234 before writing a
        # single frame, so the muxer is always declared here.
        if normalize_format(self.cfg.output_format) == "mkv":
            # Matroska needs no movflags: it is streamable by design,
            # so a killed recording stays playable as-is.
            cmd += ["-f", "matroska", str(tmp)]
        else:
            cmd += [
                "-movflags", self.cfg.movflags,
                "-f", "mp4",
                str(tmp),
            ]
        return cmd

    def start(self) -> Path:
        if self.state.active:
            raise RuntimeError("recording already active")
        final = self.cfg.next_output_path()
        tmp = self.cfg.tmp_path_for(final)
        cmd = self.build_cmd(tmp)
        self._proc = subprocess.Popen(
            cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
        )
        self.state = RecordingState(
            active=True, final_path=final, tmp_path=tmp,
            started_at=time.time(),
        )
        self._stop_requested.clear()
        self._watchdog = threading.Thread(
            target=self._watch, daemon=True
        )
        self._watchdog.start()
        return final

    def _watch(self) -> None:
        assert self._proc is not None
        out, _ = self._proc.communicate()
        if self._stop_requested.is_set():
            return
        # unexpected death -> crash-safe: the .part file is still there
        tail = (out or b"")[-2000:].decode(errors="replace")
        self.state.last_error = f"encoder exited early (rc={self._proc.returncode}): {tail[-300:]}"
        self.state.active = False

    def stop(self) -> Path | None:
        if not self.state.active or self._proc is None:
            return None
        self._stop_requested.set()
        if self.state.paused:
            # A stopped process ignores signals; resume first.
            self.resume()
        # graceful SIGINT first (ffmpeg writes the trailer), then SIGTERM
        if _rust_core is not None:
            # Rust (nix) owns the SIGINT -> SIGTERM -> SIGKILL escalation;
            # Python still reaps the child it spawned.
            _rust_core.stop_process(self._proc.pid)
            try:
                self._proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self._proc.kill()
        else:
            self._proc.send_signal(signal.SIGINT)
            try:
                self._proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self._proc.terminate()
                try:
                    self._proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    self._proc.kill()
        self.state.active = False
        assert self.state.tmp_path and self.state.final_path
        done = finalize_part(self.state.tmp_path, self.state.final_path)
        if done is None:
            self.state.last_error = "output file was not created"
        return done

    @property
    def elapsed(self) -> float:
        if not self.state.started_at:
            return 0.0
        end = self.state.pause_started if self.state.paused else time.time()
        return end - self.state.started_at - self.state.paused_total

    def pause(self) -> None:
        """Freeze the encoder process (SIGSTOP). The clock freezes too: paused
        time is excluded from `elapsed` and shows up as a jump in the video."""
        if not self.state.active or self._proc is None:
            raise RuntimeError("no active recording to pause")
        if self.state.paused:
            return
        if _rust_core is not None:
            _rust_core.pause_process(self._proc.pid)
        else:
            self._proc.send_signal(signal.SIGSTOP)
        self.state.paused = True
        self.state.pause_started = time.time()

    def resume(self) -> None:
        if not self.state.paused or self._proc is None:
            raise RuntimeError("no paused recording to resume")
        if _rust_core is not None:
            _rust_core.resume_process(self._proc.pid)
        else:
            self._proc.send_signal(signal.SIGCONT)
        self.state.paused_total += time.time() - self.state.pause_started
        self.state.paused = False
        self.state.pause_started = 0.0


@dataclass
class PortalRecorderConfig:
    """Wayland backend target pipeline (phase-2, not wired up yet):

    gst-launch-1.0 pipewiresrc path=<portal-node-id> ! videoconvert !
        openh264enc bitrate=8000 ! h264parse ! \
        mp4mux fragment-duration=1000 ! filesink location=X.mp4.part

    Portal flow: org.freedesktop.portal.Desktop::CreateSession +
    SelectSources(screencast) + Start -> PipeWire node id + fd.
    This file only documents the target; the implementation lives in
    `backends/portal.py` (python-dbus-next + Gst).
    """
    fragment_ms: int = 1000
