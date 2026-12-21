"""Capture settings shared between the GTK and Python interfaces."""

import pytest

import castmane.config as config


@pytest.mark.parametrize("use_fallback", [False, True])
def test_window_id_round_trip(tmp_path, monkeypatch, use_fallback):
    if use_fallback:
        monkeypatch.setattr(config, "_rust_core", None)
    path = tmp_path / "settings.json"
    settings = config.AppConfig(capture_mode="window", window_id=291,
                                quality_preset="custom", fps=48)
    settings.save(path)
    loaded = config.AppConfig.load(path)
    assert loaded.capture_mode == "window"
    assert loaded.window_id == 291
    assert loaded.fps == 48


@pytest.mark.parametrize("value", [None, "bad", -2, float("inf")])
def test_invalid_window_id_defaults_to_zero(value):
    assert config.normalize_window_id(value) == 0
