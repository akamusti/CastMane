//! PyO3 bridge: exposes `castmane-core` to Python as `castmane._core`.
//!
//! Phase 0/1 scope is just the crash-safe `.part` helpers, with signatures
//! matching `src/castmane/recorder.py` exactly (`Path` in/out, `None` for
//! "not promoted"). Rust `io::Error` maps to Python `OSError` so existing
//! UI error handling keeps working. Nothing in `recorder.py` calls this
//! yet — the Python implementation stays authoritative until the wiring
//! PR (see `docs/RUST_MIGRATION_ROADMAP.md`).

use std::path::PathBuf;

use pyo3::prelude::*;

#[pyfunction]
fn finalize_part(tmp: PathBuf, final_path: PathBuf) -> PyResult<Option<PathBuf>> {
    Ok(castmane_core::finalize_part(&tmp, &final_path)?)
}

#[pyfunction]
fn final_name_for_part(tmp: PathBuf) -> PathBuf {
    castmane_core::final_name_for_part(&tmp)
}

#[pyfunction]
fn find_stale_parts(output_dir: PathBuf) -> Vec<PathBuf> {
    castmane_core::find_stale_parts(&output_dir)
}

#[pyfunction]
fn recover_part(tmp: PathBuf) -> PyResult<Option<PathBuf>> {
    Ok(castmane_core::recover_part(&tmp)?)
}

/// Crate version, for `castmane._core.version()` smoke checks.
#[pyfunction]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(finalize_part, m)?)?;
    m.add_function(wrap_pyfunction!(final_name_for_part, m)?)?;
    m.add_function(wrap_pyfunction!(find_stale_parts, m)?)?;
    m.add_function(wrap_pyfunction!(recover_part, m)?)?;
    m.add_function(wrap_pyfunction!(version, m)?)?;
    Ok(())
}
