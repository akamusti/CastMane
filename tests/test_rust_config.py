"""Phase 2 config port parity: AppConfig.from_dict/load through the
Rust parser must match the Python implementation, including the
never-raise guarantee (broken/old file = defaults). Skips when the
extension is not built; fallback exercised via monkeypatch.
"""
import pytest

core = pytest.importorskip("castmane._core")

import castmane.config as config_mod  # noqa: E402
from castmane.config import AppConfig  # noqa: E402


def _both_from_dict(monkeypatch, data):
    rust_cfg = AppConfig.from_dict(data)
    monkeypatch.setattr(config_mod, "_rust_core", None)
    py_cfg = AppConfig.from_dict(data)
    monkeypatch.undo()
    return rust_cfg, py_cfg


CASES = [
    {},
    {"fps": 48, "quality_preset": "custom", "video_bitrate_kbps": 12000},
    {"fps": 48},  # missing preset -> balanced overrides to 30/8000
    {"quality_preset": "high"},
    {"quality_preset": "ultra", "fps": 48},  # unknown preset keeps stored
    {"audio_gain": 2.5},  # legacy gain inherits to mic/desktop
    {"audio_gain": 2.5, "mic_gain": 1.5},
    {"audio_gain": "junk", "fps": 48},  # poison -> whole-file defaults
    {"region_x": "junk", "fps": 48},  # poison -> whole-file defaults
    {"fps": "junk"},  # self-guarding clamp -> 30
    {"countdown_s": 7, "auto_stop_min": 999},
    {"countdown_s": "5"},
    {"show_cursor": "false"},  # Python bool("false") is True
    {"region_w": 3.9, "region_h": True},
    {"filename_prefix": "my video!!"},
    {"camera_device": "/dev/video3"},
    {"camera_device": "bogus"},
    {"camera_pos_x": 2.0, "camera_scale": 0.01},
    {"shortcut_record": "x" * 40, "shortcut_pause": ""},
    {"language": "tr-TR", "theme": "Nord", "output_format": ".MKV"},
    {"replay_seconds": 99999, "replay_enabled": True},
    {"output_dir": "/tmp/somewhere-else"},
    {"unknown_key": 1, "fps": 33, "quality_preset": "custom"},
]


@pytest.mark.parametrize("data", CASES)
def test_from_dict_parity(monkeypatch, data):
    rust_cfg, py_cfg = _both_from_dict(monkeypatch, data)
    assert rust_cfg.to_dict() == py_cfg.to_dict()


def test_from_dict_non_dict_and_garbage(monkeypatch):
    for data in (None, [], "junk", 42):
        rust_cfg, py_cfg = _both_from_dict(monkeypatch, data)
        assert rust_cfg.to_dict() == py_cfg.to_dict()


def test_load_corrupt_file_is_defaults(tmp_path, monkeypatch):
    bad = tmp_path / "settings.json"
    bad.write_text("{not json at all", encoding="utf-8")
    rust_cfg = AppConfig.load(bad)
    monkeypatch.setattr(config_mod, "_rust_core", None)
    py_cfg = AppConfig.load(bad)
    assert rust_cfg.to_dict() == py_cfg.to_dict()
    assert AppConfig.load(tmp_path / "missing.json").to_dict() == \
        AppConfig().to_dict()


def test_roundtrip_save_load(tmp_path):
    cfg = AppConfig(output_dir=tmp_path, fps=48, quality_preset="custom",
                    language="tr", theme="nord", audio_gain=2.0)
    path = tmp_path / "settings.json"
    cfg.save(path)
    back = AppConfig.load(path)
    assert back.to_dict() == cfg.to_dict()


def test_sanitize_prefix_parity(monkeypatch):
    for raw in ["my video!!", "  ", "!!!", "demo_2026-01", "a" * 50, ""]:
        assert AppConfig(filename_prefix=raw).filename_prefix == \
            config_mod.sanitize_prefix(raw)
        rust_out = config_mod.sanitize_prefix(raw)
        monkeypatch.setattr(config_mod, "_rust_core", None)
        assert rust_out == config_mod.sanitize_prefix(raw)
        monkeypatch.undo()
    assert core.config_sanitize_prefix("my video!!") == "my_video"
