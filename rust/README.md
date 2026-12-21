# CastMane Rust workspace (Phase 0/1)

Plan: [`../docs/RUST_MIGRATION_ROADMAP.md`](../docs/RUST_MIGRATION_ROADMAP.md).

- `castmane-core/` — pure Rust crash-safe core (`.part` finalize/recovery
  helpers ported from `src/castmane/recorder.py`, zero dependencies).
- `castmane-py/` — PyO3 bridge exposing the core as `castmane._core`
  (abi3, Python ≥ 3.10). `recorder.py` delegates the `.part` helpers to
  it when importable and falls back to pure Python otherwise.

## Build & test

```sh
cargo test --manifest-path rust/Cargo.toml

# build the extension and drop it next to the Python package
# (src layout: a plain `maturin develop` would land in site-packages
# and not merge with the editable src/castmane package)
cargo build --manifest-path rust/Cargo.toml -p castmane-py
cp rust/target/debug/lib_core.so src/castmane/_core.abi3.so

# parity tests against the Python reference behaviour
python3 -m pytest tests/test_rust_core.py -q
```

For a distributable wheel instead of the copy above:

```sh
pip install maturin
maturin build --release --manifest-path rust/castmane-py/Cargo.toml \
  --interpreter python3.10   # module-name castmane._core is set in Cargo.toml
```

The copied `.so` is git-ignored (`*.so`); CI without a Rust build simply
skips `tests/test_rust_core.py`.

## GTK4 UI crate (`castmane-ui`, Phase 3)

```sh
# Fedora: system GTK4 development files (headers + pkg-config)
sudo dnf install gtk4-devel
cargo build --manifest-path rust/Cargo.toml -p castmane-ui
./rust/target/debug/castmane-ui --version
```

The workspace build of `castmane-core`/`castmane-py` does not need GTK;
only the `castmane-ui` binary does.
