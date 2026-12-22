# Contributing to CastMane

Issues and pull requests are welcome. Please keep recordings-related test
evidence (`ffprobe` output, steps to reproduce) in bug reports about lost or
corrupt footage — crash-safety is the point of this app.

## Development setup

The shipped interface is the Rust/GTK4 binary:

```bash
sudo dnf install gtk4-devel   # Fedora; other distros: your GTK4 dev package
cargo build --release --manifest-path rust/Cargo.toml -p castmane-ui
./rust/target/release/castmane-ui
```

The legacy Python (Qt) interface still runs from source:

```bash
python3 -m venv .venv && source .venv/bin/activate
pip install -e ".[dev]"
python3 -m castmane
```

To build the PyO3 bridge (`castmane._core`) used by the Python side, see
[rust/README.md](rust/README.md).

## Tests

```bash
python3 -m pytest -q            # Python suite (QT_QPA_PLATFORM=offscreen for GUI tests)
python3 -m ruff check src tests # lint
cargo test --manifest-path rust/Cargo.toml -p castmane-core
```

Notes:

- The Wayland portal needs real hardware for an end-to-end run; in headless
  environments, mock subprocesses instead of waiting for a real portal.
- Recording changes should include `ffprobe` evidence in the PR description.
- UI changes should include a screenshot of the affected page.

## Making changes

- **One issue, one branch, one PR.** Branch from `main` as
  `feat/<short-topic>` or `fix/<short-topic>`; fixes land through PRs, never
  directly on `main`.
- Commit and PR messages are in English, conventional format (`feat:`,
  `fix:`, `docs:`, `test:`, `refactor:`).
- PR description: what was broken, how to reproduce it, expected vs. actual
  behaviour — and `Closes #<n>` as the **last** line.
- `pytest -q` and `ruff check` must be clean before pushing.
- If you change `README.md`, update `README.tr.md` in the same PR.
- Never commit recordings or build output: `*.part`, `*.AppImage`,
  `AppDir/`, `build/`, `dist/`, `Videos/`, `.venv*/`, `__pycache__/`, `.env`.
- Version bumps stay in the PR that needs them (`pyproject.toml` and
  `src/castmane/__init__.py` in sync); minor/major bumps need maintainer
  approval first.

## Crash-safety rules worth knowing

These invariants are load-bearing — please keep them intact:

- Recordings write to a `.part` file and are promoted with an atomic rename
  only on a clean stop. An empty/zero-byte `.part` is never promoted, and
  crash leftovers are never auto-deleted without asking.
- Shutdown order is `SIGINT → SIGTERM → SIGKILL`; pause is `SIGSTOP`,
  resume is `SIGCONT`, and a paused recorder resumes first when stopping.
- No `shell=True` anywhere: subprocess arguments are always lists.
- Portal D-Bus signatures are discovered at runtime — never hardcoded.
- `AppConfig.save()/load()/from_dict()` must never raise: a broken or old
  settings file means defaults.

Deeper background lives in [AGENTS.md](AGENTS.md) and the
[migration roadmap](docs/RUST_MIGRATION_ROADMAP.md).
