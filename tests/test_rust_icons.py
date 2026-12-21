"""Phase 2 icons port parity: paths replayed from the Rust command
tables must match the hand-written QPainterPath geometry (element
count + bounding rect) for every icon. Qt rendering itself stays
Python-side. Skips when the extension is not built.
"""
import os

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

core = pytest.importorskip("castmane._core")

import castmane.icons as icons_mod  # noqa: E402

ALL_NAMES = list(icons_mod._STROKED) + list(icons_mod._FILLED)


def test_kind_classification():
    for name in icons_mod._STROKED:
        assert core.icons_kind(name) == "stroked"
    for name in icons_mod._FILLED:
        assert core.icons_kind(name) == "filled"
    assert core.icons_kind("nope") == ""


def test_geometry_paths_match_fallback(monkeypatch):
    from PySide6.QtWidgets import QApplication

    _app = QApplication.instance() or QApplication([])
    for name in ALL_NAMES:
        rust_path = icons_mod._geometry(name)
        monkeypatch.setattr(icons_mod, "_rust_core", None)
        try:
            py_path = icons_mod._geometry(name)
        finally:
            monkeypatch.undo()
        assert rust_path.elementCount() == py_path.elementCount(), name
        rb, pb = rust_path.boundingRect(), py_path.boundingRect()
        assert rb.x() == pytest.approx(pb.x(), abs=1e-4), name
        assert rb.y() == pytest.approx(pb.y(), abs=1e-4), name
        assert rb.width() == pytest.approx(pb.width(), abs=1e-4), name
        assert rb.height() == pytest.approx(pb.height(), abs=1e-4), name


def test_unknown_icon_empty_path(monkeypatch):
    assert core.icons_geometry("nope") is None
    monkeypatch.setattr(icons_mod, "_rust_core", None)
    try:
        assert icons_mod._geometry("nope").elementCount() == 0
    finally:
        monkeypatch.undo()
    assert icons_mod._geometry("nope").elementCount() == 0
