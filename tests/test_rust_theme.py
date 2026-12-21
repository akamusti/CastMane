"""Phase 2 theme port parity: Rust token tables must equal the Python
THEMES registry for every theme; normalize/luminance/surface_is_dark
behaviour identical. Skips when the extension is not built.
"""
import pytest

core = pytest.importorskip("castmane._core")

import castmane.theme as theme_mod  # noqa: E402
from castmane.theme import THEMES  # noqa: E402


def test_supported_and_normalize(monkeypatch):
    assert core.theme_supported() == list(theme_mod.SUPPORTED_THEMES)
    for raw, expected in [("Nord", "nord"), (" bogus ", "dark"), ("", "dark"),
                          (None, "dark"), ("LIGHT", "light")]:
        assert theme_mod.normalize_theme(raw) == expected
        monkeypatch.setattr(theme_mod, "_rust_core", None)
        assert theme_mod.normalize_theme(raw) == expected
        monkeypatch.undo()


def test_every_theme_table_matches_python(monkeypatch):
    for name, table in THEMES.items():
        assert core.theme_table(name) == table
        assert theme_mod.get_theme(name) == table
        # returned table is a mutable copy: mutating it must not leak
        leaked = theme_mod.get_theme(name)
        leaked["CANVAS"] = "BROKEN"
        assert theme_mod.get_theme(name)["CANVAS"] == table["CANVAS"]
    monkeypatch.setattr(theme_mod, "_rust_core", None)
    for name, table in THEMES.items():
        assert theme_mod.get_theme(name) == table


def test_unknown_theme_falls_back_to_dark(monkeypatch):
    assert theme_mod.get_theme("nope") == THEMES["dark"]
    monkeypatch.setattr(theme_mod, "_rust_core", None)
    assert theme_mod.get_theme("nope") == THEMES["dark"]


def test_surface_is_dark_parity(monkeypatch):
    for name, table in THEMES.items():
        rust_out = theme_mod.surface_is_dark(table)
        monkeypatch.setattr(theme_mod, "_rust_core", None)
        assert rust_out == theme_mod.surface_is_dark(table)
        monkeypatch.undo()
    for bad in ({}, {"SURFACE": "garbage"}, {"SURFACE": "#FFF"}):
        assert theme_mod.surface_is_dark(bad) is False
        monkeypatch.setattr(theme_mod, "_rust_core", None)
        assert theme_mod.surface_is_dark(bad) is False
        monkeypatch.undo()


def test_luminance_values():
    assert core.theme_luminance("#FFFFFF") == pytest.approx(1.0)
    assert core.theme_luminance("#000000") == pytest.approx(0.0)
    assert core.theme_luminance("#FFF") is None
    assert core.theme_luminance("##F3F1ED") is not None
