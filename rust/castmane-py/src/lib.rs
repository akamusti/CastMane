//! PyO3 bridge: exposes `castmane-core` to Python as `castmane._core`.
//!
//! Phase 0/1 scope is just the crash-safe `.part` helpers, with signatures
//! matching `src/castmane/recorder.py` exactly (`Path` in/out, `None` for
//! "not promoted"). Rust `io::Error` maps to Python `OSError` so existing
//! UI error handling keeps working. Nothing in `recorder.py` calls this
//! yet — the Python implementation stays authoritative until the wiring
//! PR (see `docs/RUST_MIGRATION_ROADMAP.md`).

mod portal_session;

use std::path::PathBuf;

use pyo3::prelude::*;

/// Fully-resolved gst-launch portal pipeline inputs (see
/// `castmane_core::portal::PortalCmdSpec`). Python resolves devices,
/// overlay rect and audio gains; Rust owns argv assembly.
#[pyclass]
#[derive(Default)]
struct PortalCmdSpec {
    #[pyo3(get, set)]
    node_id: i64,
    #[pyo3(get, set)]
    fd: i32,
    #[pyo3(get, set)]
    tmp_path: String,
    #[pyo3(get, set)]
    replay_dir: String,
    #[pyo3(get, set)]
    replay_files: i64,
    #[pyo3(get, set)]
    segment_ns: i64,
    #[pyo3(get, set)]
    camera_device: String,
    #[pyo3(get, set)]
    cam_x: i64,
    #[pyo3(get, set)]
    cam_y: i64,
    #[pyo3(get, set)]
    cam_w: i64,
    #[pyo3(get, set)]
    cam_h: i64,
    #[pyo3(get, set)]
    audio_enabled: bool,
    #[pyo3(get, set)]
    audio_mode: String,
    #[pyo3(get, set)]
    mic_source: String,
    #[pyo3(get, set)]
    desktop_source: String,
    #[pyo3(get, set)]
    mic_gain: f64,
    #[pyo3(get, set)]
    desk_gain: f64,
    #[pyo3(get, set)]
    audio_bitrate_bps: i64,
    #[pyo3(get, set)]
    video_bitrate_bps: i64,
}

#[pymethods]
impl PortalCmdSpec {
    #[new]
    fn new() -> Self {
        Self::default()
    }
}

impl From<&PortalCmdSpec> for castmane_core::portal::PortalCmdSpec {
    fn from(s: &PortalCmdSpec) -> Self {
        castmane_core::portal::PortalCmdSpec {
            node_id: s.node_id,
            fd: s.fd,
            tmp_path: s.tmp_path.clone(),
            replay_dir: s.replay_dir.clone(),
            replay_files: s.replay_files,
            segment_ns: s.segment_ns,
            camera_device: s.camera_device.clone(),
            cam_x: s.cam_x,
            cam_y: s.cam_y,
            cam_w: s.cam_w,
            cam_h: s.cam_h,
            audio_enabled: s.audio_enabled,
            audio_mode: s.audio_mode.clone(),
            mic_source: s.mic_source.clone(),
            desktop_source: s.desktop_source.clone(),
            mic_gain: s.mic_gain,
            desk_gain: s.desk_gain,
            audio_bitrate_bps: s.audio_bitrate_bps,
            video_bitrate_bps: s.video_bitrate_bps,
        }
    }
}

#[pyfunction]
fn build_portal_cmd(spec: &PortalCmdSpec) -> Vec<String> {
    castmane_core::portal::build_cmd(&castmane_core::portal::PortalCmdSpec::from(spec))
}

#[pyfunction]
fn build_portal_replay_cmd(
    fd: i32,
    node_id: i64,
    video_bitrate_bps: i64,
    segment: String,
) -> Vec<String> {
    castmane_core::portal::build_replay_cmd(fd, node_id, video_bitrate_bps, &segment)
}

#[pyfunction]
fn portal_new_token(prefix: String) -> String {
    castmane_core::portal::new_token(&prefix)
}

#[pyfunction]
fn audio_normalize_mode(mode: String) -> String {
    castmane_core::audio::normalize_audio_mode(&mode)
}

#[pyfunction]
fn audio_detect_monitor(sources: Vec<String>) -> String {
    castmane_core::audio::detect_monitor_source(&sources)
}

#[pyfunction]
fn audio_resolve_mic(value: String) -> String {
    castmane_core::audio::resolve_mic_source(&value)
}

#[pyfunction]
fn audio_resolve_desktop(value: String, detected_monitor: String) -> String {
    castmane_core::audio::resolve_desktop_source(&value, &detected_monitor)
}

#[pyfunction]
fn audio_clamp_gain(value: f64) -> f64 {
    castmane_core::audio::clamp_gain(value)
}

#[pyfunction]
fn audio_effective_gains(legacy: f64, mic: f64, desk: f64) -> (f64, f64) {
    castmane_core::audio::effective_gains(legacy, mic, desk)
}

#[pyfunction]
fn i18n_get(key: String, lang: String) -> String {
    castmane_core::i18n::get(&key, &lang)
}

#[pyfunction]
fn i18n_normalize(lang: String) -> String {
    castmane_core::i18n::normalize(&lang)
}

#[pyfunction]
fn i18n_keys(lang: String) -> Vec<String> {
    castmane_core::i18n::keys(&lang)
}

#[pyfunction]
fn theme_normalize(name: String) -> String {
    castmane_core::theme::normalize_theme(&name)
}

#[pyfunction]
fn theme_table(name: String) -> std::collections::HashMap<String, String> {
    castmane_core::theme::get_theme(&name)
}

#[pyfunction]
fn theme_supported() -> Vec<String> {
    castmane_core::theme::SUPPORTED_THEMES
        .iter()
        .map(|s| s.to_string())
        .collect()
}

#[pyfunction]
fn theme_surface_is_dark(surface_hex: String) -> bool {
    castmane_core::theme::surface_is_dark(&surface_hex)
}

#[pyfunction]
fn theme_luminance(hex_color: String) -> Option<f64> {
    castmane_core::theme::relative_luminance(&hex_color)
}

/// Icon geometry as (op, coords) pairs replayable onto QPainterPath.
/// Ops: move_to, line_to, close, rounded_rect(x,y,w,h,rx,ry),
/// ellipse(x,y,w,h), arc_move(x,y,w,h,start),
/// arc_to(x,y,w,h,start,sweep), quad_to(cx,cy,x,y).
#[pyfunction]
fn icons_geometry(name: String) -> Option<Vec<(String, Vec<f64>)>> {
    use castmane_core::icons::Cmd;
    let cmds = castmane_core::icons::geometry(&name)?;
    Some(
        cmds.into_iter()
            .map(|c| match c {
                Cmd::MoveTo(x, y) => ("move_to".to_string(), vec![x, y]),
                Cmd::LineTo(x, y) => ("line_to".to_string(), vec![x, y]),
                Cmd::Close => ("close".to_string(), vec![]),
                Cmd::RoundedRect { x, y, w, h, rx, ry } => {
                    ("rounded_rect".to_string(), vec![x, y, w, h, rx, ry])
                }
                Cmd::Ellipse { x, y, w, h } => ("ellipse".to_string(), vec![x, y, w, h]),
                Cmd::ArcMove { x, y, w, h, start } => {
                    ("arc_move".to_string(), vec![x, y, w, h, start])
                }
                Cmd::ArcTo {
                    x,
                    y,
                    w,
                    h,
                    start,
                    sweep,
                } => ("arc_to".to_string(), vec![x, y, w, h, start, sweep]),
                Cmd::QuadTo { cx, cy, x, y } => ("quad_to".to_string(), vec![cx, cy, x, y]),
            })
            .collect(),
    )
}

#[pyfunction]
fn icons_kind(name: String) -> String {
    match castmane_core::icons::kind(&name) {
        Some(castmane_core::icons::IconKind::Stroked) => "stroked".to_string(),
        Some(castmane_core::icons::IconKind::Filled) => "filled".to_string(),
        None => String::new(),
    }
}

/// Parse settings JSON into a normalised settings JSON document.
/// Never fails: unusable input yields the full defaults.
#[pyfunction]
fn config_parse_settings(text: String) -> String {
    let value = castmane_core::config::parse_settings(&text);
    serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_string())
}

#[pyfunction]
fn config_sanitize_prefix(value: String) -> String {
    castmane_core::config::sanitize_prefix(&value)
}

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
    m.add_function(wrap_pyfunction!(config_parse_settings, m)?)?;
    m.add_function(wrap_pyfunction!(config_sanitize_prefix, m)?)?;
    m.add_function(wrap_pyfunction!(icons_geometry, m)?)?;
    m.add_function(wrap_pyfunction!(icons_kind, m)?)?;
    m.add_function(wrap_pyfunction!(theme_normalize, m)?)?;
    m.add_function(wrap_pyfunction!(theme_table, m)?)?;
    m.add_function(wrap_pyfunction!(theme_supported, m)?)?;
    m.add_function(wrap_pyfunction!(theme_surface_is_dark, m)?)?;
    m.add_function(wrap_pyfunction!(theme_luminance, m)?)?;
    m.add_function(wrap_pyfunction!(i18n_get, m)?)?;
    m.add_function(wrap_pyfunction!(i18n_normalize, m)?)?;
    m.add_function(wrap_pyfunction!(i18n_keys, m)?)?;
    m.add_function(wrap_pyfunction!(audio_normalize_mode, m)?)?;
    m.add_function(wrap_pyfunction!(audio_detect_monitor, m)?)?;
    m.add_function(wrap_pyfunction!(audio_resolve_mic, m)?)?;
    m.add_function(wrap_pyfunction!(audio_resolve_desktop, m)?)?;
    m.add_function(wrap_pyfunction!(audio_clamp_gain, m)?)?;
    m.add_function(wrap_pyfunction!(audio_effective_gains, m)?)?;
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
    m.add_class::<PortalCmdSpec>()?;
    m.add_class::<portal_session::PortalSession>()?;
    m.add_function(wrap_pyfunction!(build_portal_cmd, m)?)?;
    m.add_function(wrap_pyfunction!(build_portal_replay_cmd, m)?)?;
    m.add_function(wrap_pyfunction!(portal_new_token, m)?)?;
    m.add_function(wrap_pyfunction!(version, m)?)?;
    Ok(())
}
