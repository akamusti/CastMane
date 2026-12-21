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

/// Fully-resolved X11 argv inputs (see `castmane_core::x11::X11CmdSpec`).
/// Python resolves devices/sources/gains (Phase 2 helpers) and fills
/// this in; Rust owns the argv assembly.
#[pyclass]
#[derive(Default)]
struct X11CmdSpec {
    #[pyo3(get, set)]
    window_id: i64,
    #[pyo3(get, set)]
    show_cursor: bool,
    #[pyo3(get, set)]
    region_x: i64,
    #[pyo3(get, set)]
    region_y: i64,
    #[pyo3(get, set)]
    region_w: i64,
    #[pyo3(get, set)]
    region_h: i64,
    #[pyo3(get, set)]
    capture_mode: String,
    #[pyo3(get, set)]
    display: String,
    #[pyo3(get, set)]
    fps: i64,
    #[pyo3(get, set)]
    interactive: bool,
    #[pyo3(get, set)]
    camera_device: String,
    #[pyo3(get, set)]
    camera_scale: f64,
    #[pyo3(get, set)]
    camera_pos_x: f64,
    #[pyo3(get, set)]
    camera_pos_y: f64,
    #[pyo3(get, set)]
    audio_enabled: bool,
    #[pyo3(get, set)]
    audio_mode: String,
    #[pyo3(get, set)]
    mic_source: String,
    #[pyo3(get, set)]
    desktop_source: String,
    #[pyo3(get, set)]
    audio_bitrate_kbps: i64,
    #[pyo3(get, set)]
    mic_gain: f64,
    #[pyo3(get, set)]
    desk_gain: f64,
    #[pyo3(get, set)]
    video_codec: String,
    #[pyo3(get, set)]
    movflags: String,
    #[pyo3(get, set)]
    output_format: String,
    #[pyo3(get, set)]
    tmp_path: String,
}

#[pymethods]
impl X11CmdSpec {
    #[new]
    fn new() -> Self {
        Self::default()
    }
}

impl From<&X11CmdSpec> for castmane_core::x11::X11CmdSpec {
    fn from(s: &X11CmdSpec) -> Self {
        castmane_core::x11::X11CmdSpec {
            window_id: s.window_id,
            show_cursor: s.show_cursor,
            region_x: s.region_x,
            region_y: s.region_y,
            region_w: s.region_w,
            region_h: s.region_h,
            capture_mode: s.capture_mode.clone(),
            display: s.display.clone(),
            fps: s.fps,
            interactive: s.interactive,
            camera_device: s.camera_device.clone(),
            camera_scale: s.camera_scale,
            camera_pos_x: s.camera_pos_x,
            camera_pos_y: s.camera_pos_y,
            audio_enabled: s.audio_enabled,
            audio_mode: s.audio_mode.clone(),
            mic_source: s.mic_source.clone(),
            desktop_source: s.desktop_source.clone(),
            audio_bitrate_kbps: s.audio_bitrate_kbps,
            mic_gain: s.mic_gain,
            desk_gain: s.desk_gain,
            video_codec: s.video_codec.clone(),
            movflags: s.movflags.clone(),
            output_format: s.output_format.clone(),
            tmp_path: s.tmp_path.clone(),
        }
    }
}

#[pyfunction]
fn build_x11_cmd(spec: &X11CmdSpec) -> Vec<String> {
    castmane_core::x11::build_cmd(&castmane_core::x11::X11CmdSpec::from(spec))
}

#[pyfunction]
fn build_capture_args(spec: &X11CmdSpec) -> Vec<String> {
    castmane_core::x11::capture_input_args(&castmane_core::x11::X11CmdSpec::from(spec))
}

/// SIGSTOP the encoder child (pause).
#[pyfunction]
fn pause_process(pid: i32) -> PyResult<()> {
    Ok(castmane_core::proc::pause_process(pid)?)
}

/// SIGCONT the encoder child (resume).
#[pyfunction]
fn resume_process(pid: i32) -> PyResult<()> {
    Ok(castmane_core::proc::resume_process(pid)?)
}

/// Graceful stop with SIGINT → SIGTERM → SIGKILL escalation.
#[pyfunction]
fn stop_process(pid: i32) -> PyResult<()> {
    Ok(castmane_core::proc::stop_process(pid)?)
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
    m.add_function(wrap_pyfunction!(build_x11_cmd, m)?)?;
    m.add_function(wrap_pyfunction!(build_capture_args, m)?)?;
    m.add_function(wrap_pyfunction!(pause_process, m)?)?;
    m.add_function(wrap_pyfunction!(resume_process, m)?)?;
    m.add_function(wrap_pyfunction!(stop_process, m)?)?;
    m.add_class::<X11CmdSpec>()?;
    m.add_function(wrap_pyfunction!(version, m)?)?;
    Ok(())
}
