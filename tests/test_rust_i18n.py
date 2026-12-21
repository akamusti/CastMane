"""Phase 2 i18n port parity: Rust lookups must reproduce the Python
STRINGS behaviour exactly — every key in both languages, English
fallback for unknown language, key-as-fallback for unknown keys, and
the exact en/tr key parity. Skips when the extension is not built.
"""
import pytest

core = pytest.importorskip("castmane._core")

import castmane.i18n as i18n  # noqa: E402
from castmane.i18n import STRINGS  # noqa: E402


def test_key_parity_exact():
    assert set(STRINGS["en"]) == set(STRINGS["tr"])
    assert sorted(core.i18n_keys("en")) == sorted(STRINGS["en"])
    assert sorted(core.i18n_keys("tr")) == sorted(STRINGS["tr"])


def test_every_string_matches_python(monkeypatch):
    for lang in ("en", "tr"):
        for key, expected in STRINGS[lang].items():
            assert core.i18n_get(key, lang) == expected
            assert i18n.get(key, lang) == expected
    monkeypatch.setattr(i18n, "_rust_core", None)
    for lang in ("en", "tr"):
        for key, expected in STRINGS[lang].items():
            assert i18n.get(key, lang) == expected


def test_fallback_chain(monkeypatch):
    assert i18n.get("rec_start", "de") == STRINGS["en"]["rec_start"]
    assert i18n.get("no_such_key", "tr") == "no_such_key"
    monkeypatch.setattr(i18n, "_rust_core", None)
    assert i18n.get("rec_start", "de") == STRINGS["en"]["rec_start"]
    assert i18n.get("no_such_key", "en") == "no_such_key"


@pytest.mark.parametrize("lang,expected", [
    ("tr-TR", "tr"), ("en_US", "en"), (" TR ", "tr"),
    ("de", "en"), ("", "en"), (None, "en"),
])
def test_normalize_parity(monkeypatch, lang, expected):
    assert i18n.normalize(lang) == expected
    monkeypatch.setattr(i18n, "_rust_core", None)
    assert i18n.normalize(lang) == expected
