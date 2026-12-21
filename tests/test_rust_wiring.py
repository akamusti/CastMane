"""Phase 1 wiring: `recorder.py` delegates the `.part` helpers to the
Rust `castmane._core` extension when it is importable, and falls back
to the pure-Python implementations when it is not.

These tests run in both worlds: the fallback path is exercised by
monkeypatching `recorder._rust_core` to None, the delegation path by a
fake core object — no compiled extension required.
"""
from pathlib import Path

import castmane.recorder as recorder


class FakeCore:
    """Stand-in for the compiled extension: records calls, returns strs
    exactly like PyO3's PathBuf conversion does."""

    def __init__(self):
        self.calls: list[str] = []

    def finalize_part(self, tmp, final):
        self.calls.append("finalize_part")
        return str(final) if Path(tmp).stat().st_size > 0 else None

    def final_name_for_part(self, tmp):
        self.calls.append("final_name_for_part")
        return str(tmp)[: -len(".part")]

    def find_stale_parts(self, output_dir):
        self.calls.append("find_stale_parts")
        return ["fake.mp4.part"]

    def recover_part(self, tmp):
        self.calls.append("recover_part")
        return None


def test_rust_delegation_when_core_present(tmp_path, monkeypatch):
    fake = FakeCore()
    monkeypatch.setattr(recorder, "_rust_core", fake)

    tmp = tmp_path / "take.mp4.part"
    tmp.write_bytes(b"data")
    done = recorder.finalize_part(tmp, tmp_path / "take.mp4")
    assert done == tmp_path / "take.mp4" and isinstance(done, Path)

    assert recorder.final_name_for_part(Path("a.mp4.part")) == Path("a.mp4")
    assert recorder.find_stale_parts(tmp_path) == [Path("fake.mp4.part")]
    assert recorder.recover_part(tmp) is None
    assert fake.calls == [
        "finalize_part", "final_name_for_part", "find_stale_parts", "recover_part",
    ]


def test_python_fallback_when_core_absent(tmp_path, monkeypatch):
    monkeypatch.setattr(recorder, "_rust_core", None)

    tmp = tmp_path / "take.mp4.part"
    tmp.write_bytes(b"data" * 10)
    done = recorder.recover_part(tmp)
    assert done == tmp_path / "take.mp4" and done.exists() and not tmp.exists()

    empty = tmp_path / "empty.mp4.part"
    empty.write_bytes(b"")
    assert recorder.recover_part(empty) is None and empty.exists()

    (tmp_path / "s.mkv.part").write_bytes(b"x")
    assert recorder.find_stale_parts(tmp_path) == [
        tmp_path / "empty.mp4.part", tmp_path / "s.mkv.part",
    ]
    assert recorder.final_name_for_part(Path("b.mkv.part")) == Path("b.mkv")
    assert recorder.find_stale_parts(tmp_path / "missing") == []


def test_real_extension_matches_fallback(tmp_path):
    """When the extension is built on this machine, the wired recorder
    must behave exactly like the fallback (golden parity lives in
    tests/test_rust_core.py; this just proves the wiring is live)."""
    import pytest

    pytest.importorskip("castmane._core")
    assert recorder._rust_core is not None
    tmp = tmp_path / "take.mp4.part"
    tmp.write_bytes(b"data" * 10)
    done = recorder.recover_part(tmp)
    assert done == tmp_path / "take.mp4" and done.exists()
