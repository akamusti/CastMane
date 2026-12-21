"""Golden parity: the Rust `castmane._core` bridge must behave exactly
like the Python `.part` helpers in `castmane.recorder`.

Phase 0/1 of docs/RUST_MIGRATION_ROADMAP.md: the Rust versions exist and
are pinned to the Python reference behaviour here, but `recorder.py`
still uses the Python implementation. The whole test module skips when
the extension is not built (see rust/README.md for the build command).
"""
from pathlib import Path

import pytest

core = pytest.importorskip("castmane._core")

import json  # noqa: E402
import shutil  # noqa: E402
import subprocess  # noqa: E402

from castmane.recorder import (  # noqa: E402
    final_name_for_part,
    finalize_part,
    find_stale_parts,
    recover_part,
)


def test_version_is_reported():
    assert core.version() and core.version()[0].isdigit()


def test_finalize_part_parity(tmp_path):
    py_tmp = tmp_path / "py.mp4.part"
    rs_tmp = tmp_path / "rs.mp4.part"
    py_tmp.write_bytes(b"data" * 10)
    rs_tmp.write_bytes(b"data" * 10)
    assert finalize_part(py_tmp, tmp_path / "py.mp4") == tmp_path / "py.mp4"
    assert core.finalize_part(rs_tmp, tmp_path / "rs.mp4") == tmp_path / "rs.mp4"
    assert (tmp_path / "py.mp4").exists() and (tmp_path / "rs.mp4").exists()


def test_finalize_part_empty_and_missing_parity(tmp_path):
    empty = tmp_path / "empty.mp4.part"
    empty.write_bytes(b"")
    assert finalize_part(empty, tmp_path / "empty.mp4") is None
    assert core.finalize_part(empty, tmp_path / "empty.mp4") is None
    assert empty.exists()  # crash residue kept
    assert core.finalize_part(tmp_path / "gone.mp4.part", tmp_path / "g.mp4") is None


def test_final_name_for_part_parity():
    for name in ("a.mp4.part", "b.mkv.part", "take.mp4", "take"):
        assert core.final_name_for_part(Path(name)) == final_name_for_part(Path(name))


def test_find_stale_parts_parity(tmp_path):
    (tmp_path / "keep.mp4").write_bytes(b"x")
    (tmp_path / "z_last.mp4.part").write_bytes(b"data")
    (tmp_path / "a_first.mkv.part").write_bytes(b"")
    assert core.find_stale_parts(tmp_path) == find_stale_parts(tmp_path)
    assert core.find_stale_parts(tmp_path / "missing-dir") == []


def test_recover_part_parity(tmp_path):
    rs_tmp = tmp_path / "take.mp4.part"
    rs_tmp.write_bytes(b"data" * 10)
    done = core.recover_part(rs_tmp)
    assert done == tmp_path / "take.mp4" and done.exists() and not rs_tmp.exists()

    empty = tmp_path / "empty.mp4.part"
    empty.write_bytes(b"")
    assert core.recover_part(empty) is None
    assert empty.exists()
    assert recover_part(empty) is None  # same rule on the Python side


def test_ffprobe_reference_fixture(tmp_path):
    """Phase 0 golden evidence: a fresh encode must probe exactly like
    tests/fixtures/ffprobe_reference.json (codec/container/pix_fmt).
    Duration is not pinned — encoders differ between machines."""
    if not shutil.which("ffmpeg") or not shutil.which("ffprobe"):
        pytest.skip("ffmpeg/ffprobe not installed")
    encoders = subprocess.run(
        ["ffmpeg", "-hide_banner", "-encoders"], capture_output=True, text=True
    ).stdout
    encoder = next(
        (e for e in ("libx264", "libopenh264") if e in encoders), None
    )
    if encoder is None:
        pytest.skip("no H.264 encoder available")

    ref = json.loads(
        (Path(__file__).parent / "fixtures" / "ffprobe_reference.json").read_text()
    )
    staging = tmp_path / "ref.mp4.part"
    subprocess.run(
        [
            "ffmpeg", "-y", "-v", "error",
            "-f", "lavfi", "-i", "testsrc=duration=1:size=320x240:rate=15",
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
            "-c:v", encoder, "-pix_fmt", "yuv420p", "-c:a", "aac",
            "-movflags", "frag_keyframe+empty_moov", "-f", "mp4", str(staging),
        ],
        check=True, timeout=60,
    )
    # The fragmented .part must promote through the Rust core unchanged.
    assert core.finalize_part(staging, tmp_path / "ref.mp4") == tmp_path / "ref.mp4"

    probe = json.loads(subprocess.run(
        [
            "ffprobe", "-v", "error",
            "-show_entries", "stream=codec_name,codec_type,width,height,pix_fmt"
            ":format=format_name,duration",
            "-of", "json", str(tmp_path / "ref.mp4"),
        ],
        check=True, capture_output=True, text=True, timeout=30,
    ).stdout)
    for got, want in zip(probe["streams"], ref["streams"], strict=True):
        for key, value in want.items():
            assert got[key] == value
    assert probe["format"]["format_name"] == ref["format"]["format_name"]
