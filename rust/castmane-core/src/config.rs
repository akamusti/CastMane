//! Settings parsing (port of `AppConfig.from_dict`/`load` in
//! `src/castmane/config.py`).
//!
//! The guarantee is load-bearing and preserved: **never raises**.
//! Invalid JSON, a non-object document, unknown/missing keys, or
//! garbage-typed values all resolve to defaults instead of errors.
//! Semantics mirror Python exactly where Python defined them:
//! - `audio_gain`/`mic_gain`/`desktop_gain` float conversion failure or
//!   `region_*` int conversion failure or a non-string `output_dir`
//!   poisons the whole file → full defaults (Python's
//!   `except (TypeError, ValueError): return cls()`), while the
//!   self-guarding normalisers (fps, countdown, replay seconds, camera
//!   clamps…) fall back per-field.
//! - Missing `mic_gain`/`desktop_gain` inherit the legacy `audio_gain`.
//! - A missing quality preset means "balanced" and overrides stored
//!   fps/bitrate; "custom" keeps them; an unknown preset keeps the
//!   stored values under the "balanced" name.
//! - `bool("false")` is `True` in Python — `py_bool` replicates that.

use serde_json::{Map, Number, Value};
use std::path::{Path, PathBuf};

/// Output settings shared with the Python AppConfig settings.json file.
/// Keep the original document so editing Output cannot discard other tabs'
/// settings (including keys from newer versions).
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub output_dir: PathBuf,
    pub output_format: String,
    pub filename_prefix: String,
    document: Map<String, Value>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let home = std::env::var_os("HOME").filter(|h| !h.is_empty());
        let output_dir = home
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("Videos/CastMane");
        Self {
            output_dir,
            output_format: "mp4".into(),
            filename_prefix: "castmane".into(),
            document: Map::new(),
        }
    }
}

impl AppConfig {
    /// Merge a page's preferences into the latest settings document.
    pub fn update(path: &Path, fields: Map<String, Value>) -> bool {
        let mut document = Self::load(path).document;
        document.extend(fields);
        write_document(path, &document)
    }

    /// The GTK pilot uses light until the user has chosen a theme.
    pub fn ui_theme(&self) -> String {
        self.document
            .get("theme")
            .and_then(Value::as_str)
            .map(crate::theme::normalize_theme)
            .unwrap_or_else(|| "light".into())
    }

    /// Normalised settings for recording backends, including preserved fields.
    pub fn settings(&self) -> Value {
        let mut document = self.document.clone();
        document.insert(
            "output_dir".into(),
            Value::from(self.output_dir.to_string_lossy().as_ref()),
        );
        document.insert(
            "output_format".into(),
            Value::from(self.output_format.as_str()),
        );
        document.insert(
            "filename_prefix".into(),
            Value::from(self.filename_prefix.as_str()),
        );
        parse_settings(&Value::Object(document).to_string())
    }

    /// Match Python's ~/.config/castmane/settings.json location.
    pub fn settings_path() -> Option<PathBuf> {
        std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(|h| PathBuf::from(h).join(".config/castmane/settings.json"))
    }

    /// Missing, unreadable or malformed settings use defaults.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(Value::Object(document)) = serde_json::from_str(&text) else {
            return Self::default();
        };
        let normalized = parse_settings(&text);
        let mut config = Self::default();
        if let Some(dir) = normalized["output_dir"].as_str().filter(|s| !s.is_empty()) {
            config.output_dir = PathBuf::from(dir);
        }
        config.output_format = normalized["output_format"].as_str().unwrap_or("mp4").into();
        config.filename_prefix = normalized["filename_prefix"]
            .as_str()
            .unwrap_or("castmane")
            .into();
        if !poisoned_settings(&document) {
            config.document = document;
        }
        config
    }

    /// Save without panicking. Return false on I/O errors for the UI to report.
    pub fn save(&self, path: &Path) -> bool {
        let mut document = self.document.clone();
        let Some(dir) = self.output_dir.to_str() else {
            return false;
        };
        document.insert("output_dir".into(), Value::from(dir));
        let format = self
            .output_format
            .trim()
            .trim_start_matches('.')
            .to_lowercase();
        document.insert(
            "output_format".into(),
            Value::from(if format == "mkv" { "mkv" } else { "mp4" }),
        );
        document.insert(
            "filename_prefix".into(),
            Value::from(sanitize_prefix(&self.filename_prefix)),
        );
        write_document(path, &document)
    }
}

fn write_document(path: &Path, document: &Map<String, Value>) -> bool {
    let Ok(bytes) = serde_json::to_vec_pretty(document) else {
        return false;
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    std::fs::write(path, bytes).is_ok()
}

/// Audio settings shared with the Python recorder and both GTK backends.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioSettings {
    pub enabled: bool,
    pub mode: String,
    pub mic_source: String,
    pub desktop_source: String,
    pub mic_gain: f64,
    pub desktop_gain: f64,
}

impl AudioSettings {
    pub fn load(path: &Path) -> Self {
        let settings = AppConfig::load(path).settings();
        let gain = |key: &str| settings[key].as_f64().unwrap_or(1.0);
        let (mic_gain, desktop_gain) =
            audio::effective_gains(gain("audio_gain"), gain("mic_gain"), gain("desktop_gain"));
        Self {
            enabled: settings["audio_enabled"].as_bool().unwrap_or(false),
            mode: audio::normalize_audio_mode(settings["audio_mode"].as_str().unwrap_or("mic")),
            mic_source: settings["audio_source"].as_str().unwrap_or("auto").into(),
            desktop_source: settings["audio_desktop_source"]
                .as_str()
                .unwrap_or("auto")
                .into(),
            mic_gain,
            desktop_gain,
        }
    }

    /// Update only audio keys in the latest document, preserving other pages.
    pub fn save(&self, path: &Path) -> bool {
        let mut document = AppConfig::load(path).document;
        let source = |s: &str| {
            if s.trim().is_empty() {
                "auto".to_string()
            } else {
                s.trim().to_string()
            }
        };
        document.insert("audio_enabled".into(), Value::from(self.enabled));
        document.insert(
            "audio_mode".into(),
            Value::from(audio::normalize_audio_mode(&self.mode)),
        );
        document.insert("audio_source".into(), Value::from(source(&self.mic_source)));
        document.insert(
            "audio_desktop_source".into(),
            Value::from(source(&self.desktop_source)),
        );
        // The per-source gains now contain the complete mixer settings.
        document.insert("audio_gain".into(), Value::from(1.0));
        document.insert(
            "mic_gain".into(),
            Value::from(audio::clamp_gain(self.mic_gain)),
        );
        document.insert(
            "desktop_gain".into(),
            Value::from(audio::clamp_gain(self.desktop_gain)),
        );
        write_document(path, &document)
    }
}

/// Capture options shared with the Python UI and recording backends.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureSettings {
    pub mode: String,
    pub window_id: i64,
    pub quality: String,
    pub fps: i64,
    pub bitrate_kbps: i64,
    pub show_cursor: bool,
}

impl CaptureSettings {
    pub fn load(path: &Path) -> Self {
        let s = AppConfig::load(path).settings();
        Self {
            mode: match s["capture_mode"].as_str() {
                Some("window") => "window",
                Some("ask") => "ask",
                _ => "fullscreen",
            }
            .into(),
            window_id: s["window_id"].as_i64().unwrap_or(0),
            quality: s["quality_preset"].as_str().unwrap_or("balanced").into(),
            fps: s["fps"].as_i64().unwrap_or(30),
            bitrate_kbps: s["video_bitrate_kbps"].as_i64().unwrap_or(8000),
            show_cursor: s["show_cursor"].as_bool().unwrap_or(true),
        }
    }

    pub fn save(&self, path: &Path) -> bool {
        let mut document = AppConfig::load(path).document;
        let mode = match self.mode.as_str() {
            "window" => "window",
            "ask" => "ask",
            _ => "fullscreen",
        };
        let (quality, fps, bitrate) = match self.quality.as_str() {
            "draft" => ("draft", 24, 4000),
            "high" => ("high", 60, 16000),
            "custom" => (
                "custom",
                self.fps.clamp(FPS_MIN, FPS_MAX),
                self.bitrate_kbps.clamp(BITRATE_MIN_KBPS, BITRATE_MAX_KBPS),
            ),
            _ => ("balanced", 30, 8000),
        };
        document.insert("capture_mode".into(), Value::from(mode));
        document.insert(
            "window_id".into(),
            Value::from(if mode == "window" {
                self.window_id.max(0)
            } else {
                0
            }),
        );
        document.insert("quality_preset".into(), Value::from(quality));
        document.insert("fps".into(), Value::from(fps));
        document.insert("video_bitrate_kbps".into(), Value::from(bitrate));
        document.insert("show_cursor".into(), Value::from(self.show_cursor));
        write_document(path, &document)
    }
}

/// Fixed X11 capture rectangle. Zero dimensions mean full screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RegionSettings {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl RegionSettings {
    pub fn load(path: &Path) -> Self {
        let settings = AppConfig::load(path).settings();
        let value = |key: &str| settings[key].as_i64().unwrap_or(0);
        Self {
            x: value("region_x"),
            y: value("region_y"),
            width: value("region_w"),
            height: value("region_h"),
        }
    }

    pub fn enabled(self) -> bool {
        self.width != 0 || self.height != 0
    }

    pub fn valid(self) -> bool {
        (0..=10000).contains(&self.x)
            && (0..=10000).contains(&self.y)
            && (1..=10000).contains(&self.width)
            && (1..=10000).contains(&self.height)
    }

    /// An all-zero rectangle restores full-screen capture.
    pub fn save(self, path: &Path) -> bool {
        if self != Self::default() && !self.valid() {
            return false;
        }
        let mut document = AppConfig::load(path).document;
        for (key, value) in [
            ("region_x", self.x),
            ("region_y", self.y),
            ("region_w", self.width),
            ("region_h", self.height),
        ] {
            document.insert(key.into(), Value::from(value));
        }
        write_document(path, &document)
    }
}

use crate::audio;
use crate::i18n;
use crate::theme;

pub const COUNTDOWN_CHOICES: [i64; 4] = [0, 3, 5, 10];
pub const AUTO_STOP_MAX_MIN: i64 = 180;
pub const FPS_MIN: i64 = 1;
pub const FPS_MAX: i64 = 120;
pub const BITRATE_MIN_KBPS: i64 = 500;
pub const BITRATE_MAX_KBPS: i64 = 50000;
pub const REPLAY_MIN_S: i64 = 10;
pub const REPLAY_MAX_S: i64 = 600;
pub const REPLAY_DEFAULT_S: i64 = 60;

/// Clamp a filename prefix to `[A-Za-z0-9_-]`, max 32 chars: each run
/// of disallowed characters becomes one `_`, edges trimmed.
pub fn sanitize_prefix(value: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for ch in value.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
            in_run = false;
        } else if !in_run {
            out.push('_');
            in_run = true;
        }
    }
    let cleaned = out.trim_matches('_');
    let cleaned = if cleaned.is_empty() {
        "castmane"
    } else {
        cleaned
    };
    cleaned.chars().take(32).collect()
}

fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i)
            } else if let Some(u) = n.as_u64() {
                Some(i64::try_from(u).unwrap_or(i64::MAX))
            } else {
                n.as_f64().map(|f| f as i64)
            }
        }
        Value::String(s) => {
            let t = s.trim();
            // Python int() accepts single underscores between digits.
            let cleaned: String = t.chars().filter(|c| *c != '_').collect();
            if cleaned.is_empty()
                || cleaned.starts_with('_')
                || t.ends_with('_')
                || t.contains("__")
            {
                return None;
            }
            cleaned.parse::<i64>().ok()
        }
        _ => None,
    }
}

fn py_float(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn py_bool(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn py_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

fn get<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    obj.get(key)
}

fn str_field(obj: &Map<String, Value>, key: &str, default: &str) -> String {
    get(obj, key)
        .and_then(py_string)
        .unwrap_or_else(|| default.to_string())
}

fn poisoned_settings(obj: &Map<String, Value>) -> bool {
    ["audio_gain", "mic_gain", "desktop_gain"]
        .iter()
        .any(|k| get(obj, k).is_some_and(|v| py_float(v).is_none()))
        || ["region_x", "region_y", "region_w", "region_h"]
            .iter()
            .any(|k| get(obj, k).is_some_and(|v| py_int(v).is_none()))
        || get(obj, "output_dir").is_some_and(|v| py_string(v).is_none())
}

fn clamp_camera_position_str(raw: Option<&Value>, default: f64) -> f64 {
    match raw.and_then(py_float) {
        Some(f) if !f.is_nan() => f.clamp(0.0, 1.0),
        Some(_) => 0.0, // NaN: Python float() succeeds, clamp comparisons... max/min with nan is unspecified; treat as garbage
        None if raw.is_none() => default,
        None => 0.0,
    }
}

fn clamp_camera_scale_str(raw: Option<&Value>) -> f64 {
    match raw.and_then(py_float) {
        Some(f) if !f.is_nan() => f.clamp(0.10, 0.45),
        _ => 0.22,
    }
}

fn normalize_camera_device(raw: Option<&Value>) -> String {
    let text = raw
        .and_then(py_string)
        .unwrap_or_default()
        .trim()
        .to_string();
    if text.is_empty() || ["", "auto", "default", "cam"].contains(&text.to_lowercase().as_str()) {
        return "auto".into();
    }
    let is_video = text.starts_with("/dev/video")
        && text["/dev/video".len()..]
            .chars()
            .all(|c| c.is_ascii_digit())
        && text.len() > "/dev/video".len();
    if is_video {
        text
    } else {
        "auto".into()
    }
}

fn normalize_shortcut(raw: Option<&Value>, fallback: &str) -> String {
    let text = raw
        .and_then(py_string)
        .unwrap_or_default()
        .trim()
        .to_string();
    if text.is_empty() || text.chars().count() > 32 {
        fallback.to_string()
    } else {
        text
    }
}

fn defaults() -> Map<String, Value> {
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };
    put("output_dir", Value::String(String::new())); // "" = platform default (Python substitutes ~/Videos/CastMane)
    put("output_format", Value::String("mp4".into()));
    put("filename_prefix", Value::String("castmane".into()));
    put("show_cursor", Value::Bool(true));
    put("countdown_s", Value::from(0));
    put("auto_stop_min", Value::from(0));
    put("language", Value::String("en".into()));
    put("theme", Value::String("dark".into()));
    put("quality_preset", Value::String("balanced".into()));
    put("fps", Value::from(30));
    put("video_bitrate_kbps", Value::from(8000));
    put("capture_mode", Value::String("fullscreen".into()));
    put("window_id", Value::from(0));
    for k in ["region_x", "region_y", "region_w", "region_h"] {
        put(k, Value::from(0));
    }
    put("audio_enabled", Value::Bool(false));
    put("audio_mode", Value::String("mic".into()));
    put("audio_source", Value::String("auto".into()));
    put("audio_desktop_source", Value::String("auto".into()));
    put("audio_gain", Value::from(1.0));
    put("mic_gain", Value::from(1.0));
    put("desktop_gain", Value::from(1.0));
    put("replay_enabled", Value::Bool(false));
    put("replay_seconds", Value::from(REPLAY_DEFAULT_S));
    put("camera_enabled", Value::Bool(false));
    put("camera_embed", Value::Bool(true));
    put("camera_device", Value::String("auto".into()));
    put("camera_pos_x", Value::from(0.72));
    put("camera_pos_y", Value::from(0.66));
    put("camera_scale", Value::from(0.22));
    put("shortcut_record", Value::String("R".into()));
    put("shortcut_pause", Value::String("P".into()));
    put("shortcut_replay", Value::String("T".into()));
    put("shortcut_folder", Value::String("F".into()));
    m
}

/// Parse a settings JSON document into a normalised settings object.
/// Never fails: any unusable input yields the full defaults.
pub fn parse_settings(text: &str) -> Value {
    let parsed: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return Value::Object(defaults()),
    };
    let Some(obj) = parsed.as_object() else {
        return Value::Object(defaults());
    };

    // Poison fields: Python's from_dict conversions here raise
    // TypeError/ValueError and the whole file falls back to defaults.
    if poisoned_settings(obj) {
        return Value::Object(defaults());
    }

    let mut m = defaults();
    let mut set = |k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };

    if let Some(s) = get(obj, "output_dir").and_then(py_string) {
        set("output_dir", Value::String(s));
    }
    let fmt_raw = str_field(obj, "output_format", "mp4");
    let fmt = fmt_raw
        .trim()
        .to_lowercase()
        .trim_start_matches('.')
        .to_string();
    set(
        "output_format",
        Value::String(if ["mp4", "mkv"].contains(&fmt.as_str()) {
            fmt
        } else {
            "mp4".into()
        }),
    );
    set(
        "filename_prefix",
        Value::String(sanitize_prefix(&str_field(
            obj,
            "filename_prefix",
            "castmane",
        ))),
    );
    if let Some(v) = get(obj, "show_cursor") {
        set("show_cursor", Value::Bool(py_bool(v)));
    }
    let countdown = get(obj, "countdown_s").and_then(py_int).unwrap_or(0);
    set(
        "countdown_s",
        Value::from(if COUNTDOWN_CHOICES.contains(&countdown) {
            countdown
        } else {
            0
        }),
    );
    let autostop = get(obj, "auto_stop_min").and_then(py_int).unwrap_or(0);
    set(
        "auto_stop_min",
        Value::from(autostop.clamp(0, AUTO_STOP_MAX_MIN)),
    );
    set(
        "language",
        Value::String(i18n::normalize(&str_field(obj, "language", "en"))),
    );
    set(
        "theme",
        Value::String(theme::normalize_theme(&str_field(obj, "theme", "dark"))),
    );

    // fps/bitrate first (clamped), preset applied afterwards below.
    let fps = get(obj, "fps")
        .and_then(py_int)
        .map(|i| i.clamp(FPS_MIN, FPS_MAX))
        .unwrap_or(30);
    let bitrate = get(obj, "video_bitrate_kbps")
        .and_then(py_int)
        .map(|i| i.clamp(BITRATE_MIN_KBPS, BITRATE_MAX_KBPS))
        .unwrap_or(8000);
    let (preset_name, fps, bitrate) = match get(obj, "quality_preset").and_then(py_string) {
        Some(p) if p == "draft" => ("draft", 24, 4000),
        Some(p) if p == "balanced" => ("balanced", 30, 8000),
        Some(p) if p == "high" => ("high", 60, 16000),
        Some(p) if p == "custom" => ("custom", fps, bitrate),
        Some(_) => ("balanced", fps, bitrate), // unknown: ValueError in Python, caught; stored values kept
        None => ("balanced", 30, 8000),        // missing: .get default "balanced" applies
    };
    set("quality_preset", Value::String(preset_name.into()));
    set("fps", Value::from(fps));
    set("video_bitrate_kbps", Value::from(bitrate));

    set(
        "capture_mode",
        Value::String(str_field(obj, "capture_mode", "fullscreen")),
    );
    set(
        "window_id",
        Value::from(get(obj, "window_id").and_then(py_int).unwrap_or(0).max(0)),
    );
    for k in ["region_x", "region_y", "region_w", "region_h"] {
        set(k, Value::from(get(obj, k).and_then(py_int).unwrap_or(0)));
    }

    if let Some(v) = get(obj, "audio_enabled") {
        set("audio_enabled", Value::Bool(py_bool(v)));
    }
    set(
        "audio_mode",
        Value::String(audio::normalize_audio_mode(&str_field(
            obj,
            "audio_mode",
            "mic",
        ))),
    );
    set(
        "audio_source",
        Value::String(str_field(obj, "audio_source", "auto")),
    );
    set(
        "audio_desktop_source",
        Value::String(str_field(obj, "audio_desktop_source", "auto")),
    );
    let legacy = get(obj, "audio_gain").and_then(py_float).unwrap_or(1.0);
    let gain_or = |k: &str| get(obj, k).and_then(py_float).unwrap_or(legacy);
    let num = |f: f64| Number::from_f64(f).map_or(Value::from(1.0), Value::Number);
    set("audio_gain", num(audio::clamp_gain(legacy)));
    set("mic_gain", num(audio::clamp_gain(gain_or("mic_gain"))));
    set(
        "desktop_gain",
        num(audio::clamp_gain(gain_or("desktop_gain"))),
    );

    if let Some(v) = get(obj, "replay_enabled") {
        set("replay_enabled", Value::Bool(py_bool(v)));
    }
    let replay_s = get(obj, "replay_seconds")
        .and_then(py_int)
        .map(|i| i.clamp(REPLAY_MIN_S, REPLAY_MAX_S))
        .unwrap_or(REPLAY_DEFAULT_S);
    set("replay_seconds", Value::from(replay_s));

    if let Some(v) = get(obj, "camera_enabled") {
        set("camera_enabled", Value::Bool(py_bool(v)));
    }
    if let Some(v) = get(obj, "camera_embed") {
        set("camera_embed", Value::Bool(py_bool(v)));
    }
    set(
        "camera_device",
        Value::String(normalize_camera_device(get(obj, "camera_device"))),
    );
    set(
        "camera_pos_x",
        num(clamp_camera_position_str(get(obj, "camera_pos_x"), 0.72)),
    );
    set(
        "camera_pos_y",
        num(clamp_camera_position_str(get(obj, "camera_pos_y"), 0.66)),
    );
    set(
        "camera_scale",
        num(clamp_camera_scale_str(get(obj, "camera_scale"))),
    );

    for (k, fb) in [
        ("shortcut_record", "R"),
        ("shortcut_pause", "P"),
        ("shortcut_replay", "T"),
        ("shortcut_folder", "F"),
    ] {
        set(k, Value::String(normalize_shortcut(get(obj, k), fb)));
    }

    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn test_dir() -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        std::env::temp_dir().join(format!(
            "castmane-config-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn audio_and_capture_preserve_each_other_and_output() {
        let dir = test_dir();
        let path = dir.join("settings.json");
        let output = AppConfig {
            filename_prefix: "kept".into(),
            ..Default::default()
        };
        assert!(output.save(&path));
        let mut audio = AudioSettings::load(&path);
        audio.enabled = true;
        audio.mode = "both".into();
        audio.mic_gain = 9.0;
        audio.desktop_gain = 0.5;
        audio.mic_source = " usb-mic ".into();
        assert!(audio.save(&path));
        let mut capture = CaptureSettings::load(&path);
        capture.mode = "window".into();
        capture.window_id = 291;
        capture.quality = "custom".into();
        capture.fps = 90;
        capture.bitrate_kbps = 999999;
        capture.show_cursor = false;
        assert!(capture.save(&path));
        let audio = AudioSettings::load(&path);
        assert_eq!(audio.mode, "both");
        assert_eq!(audio.mic_source, "usb-mic");
        assert_eq!(audio.mic_gain, 5.0);
        assert_eq!(audio.desktop_gain, 0.5);
        let mut capture = CaptureSettings::load(&path);
        assert_eq!(capture.window_id, 291);
        assert_eq!(capture.fps, 90);
        assert_eq!(capture.bitrate_kbps, BITRATE_MAX_KBPS);
        assert!(!capture.show_cursor);
        capture.mode = "ask".into();
        capture.quality = "high".into();
        assert!(capture.save(&path));
        let capture = CaptureSettings::load(&path);
        assert_eq!(capture.window_id, 0);
        assert_eq!((capture.fps, capture.bitrate_kbps), (60, 16000));
        assert_eq!(AppConfig::load(&path).filename_prefix, "kept");
        assert_eq!(AudioSettings::load(&path).mode, "both");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn region_saves_valid_rectangles_and_preserves_other_settings() {
        let dir = test_dir();
        let path = dir.join("settings.json");
        let mut capture = CaptureSettings::load(&path);
        capture.quality = "high".into();
        assert!(capture.save(&path));
        let region = RegionSettings {
            x: 10,
            y: 20,
            width: 1280,
            height: 720,
        };
        assert!(region.valid());
        assert!(region.save(&path));
        assert_eq!(RegionSettings::load(&path), region);
        assert_eq!(CaptureSettings::load(&path).quality, "high");
        assert!(!RegionSettings { width: 0, ..region }.save(&path));
        assert!(!RegionSettings { x: -1, ..region }.save(&path));
        assert_eq!(RegionSettings::load(&path), region);
        assert!(RegionSettings::default().save(&path));
        assert!(!RegionSettings::load(&path).enabled());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn output_settings_survive_reload_without_losing_other_settings() {
        let dir = test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, r#"{"language":"tr","future_option":42}"#).unwrap();
        let mut config = AppConfig::load(&path);
        config.output_dir = dir.join("My recordings");
        config.output_format = "mkv".into();
        config.filename_prefix = "my video!".into();
        assert!(config.save(&path));

        let reloaded = AppConfig::load(&path);
        assert_eq!(reloaded.output_dir, dir.join("My recordings"));
        assert_eq!(reloaded.output_format, "mkv");
        assert_eq!(reloaded.filename_prefix, "my_video");
        let document: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(document["language"], "tr");
        assert_eq!(document["future_option"], 42);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn broken_settings_and_failed_saves_are_safe() {
        let dir = test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        for content in ["{", "[]", r#"{"region_x":"bad","output_format":"mkv"}"#] {
            std::fs::write(&path, content).unwrap();
            let mut config = AppConfig::load(&path);
            assert_eq!(config.output_format, "mp4");
            config.output_format = "mkv".into();
            assert!(config.save(&path));
            assert_eq!(AppConfig::load(&path).output_format, "mkv");
            assert!(!config.save(&dir));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn get_str(v: &Value, k: &str) -> String {
        v[k].as_str().unwrap().to_string()
    }

    #[test]
    fn garbage_is_full_defaults() {
        for text in ["not json", "[]", "42", "\"x\"", ""] {
            let out = parse_settings(text);
            assert_eq!(get_str(&out, "language"), "en", "{text}");
            assert_eq!(out["fps"], 30, "{text}");
        }
    }

    #[test]
    fn legacy_gain_inherited_by_both_channels() {
        let out = parse_settings(r#"{"audio_gain": 2.5}"#);
        assert_eq!(out["audio_gain"], 2.5);
        assert_eq!(out["mic_gain"], 2.5);
        assert_eq!(out["desktop_gain"], 2.5);
        let out = parse_settings(r#"{"audio_gain": 2.5, "mic_gain": 1.5}"#);
        assert_eq!(out["mic_gain"], 1.5);
        assert_eq!(out["desktop_gain"], 2.5);
    }

    #[test]
    fn poison_fields_fall_back_wholly() {
        let out = parse_settings(r#"{"fps": 48, "audio_gain": "junk"}"#);
        assert_eq!(out["fps"], 30); // whole file defaults, like Python
        let out = parse_settings(r#"{"fps": 48, "region_x": "junk"}"#);
        assert_eq!(out["fps"], 30);
        let out = parse_settings(r#"{"fps": "junk"}"#);
        assert_eq!(out["fps"], 30); // clamp_fps is self-guarding
        assert_eq!(get_str(&out, "theme"), "dark");
    }

    #[test]
    fn preset_semantics() {
        // missing preset -> balanced overrides stored fps/bitrate
        let out = parse_settings(r#"{"fps": 48, "video_bitrate_kbps": 12000}"#);
        assert_eq!(out["fps"], 30);
        assert_eq!(out["video_bitrate_kbps"], 8000);
        // custom keeps stored
        let out = parse_settings(r#"{"fps": 48, "quality_preset": "custom"}"#);
        assert_eq!(out["fps"], 48);
        assert_eq!(get_str(&out, "quality_preset"), "custom");
        // unknown keeps stored values, name resets to balanced
        let out = parse_settings(r#"{"fps": 48, "quality_preset": "ultra"}"#);
        assert_eq!(out["fps"], 48);
        assert_eq!(get_str(&out, "quality_preset"), "balanced");
        // named preset overrides
        let out = parse_settings(r#"{"fps": 48, "quality_preset": "high"}"#);
        assert_eq!(out["fps"], 60);
        assert_eq!(out["video_bitrate_kbps"], 16000);
    }

    #[test]
    fn python_bool_and_int_semantics() {
        let out =
            parse_settings(r#"{"show_cursor": "false", "countdown_s": "7", "region_w": 3.9}"#);
        assert_eq!(out["show_cursor"], true); // bool("false") is True
        assert_eq!(out["countdown_s"], 0); // 7 not a choice
        assert_eq!(out["region_w"], 3); // int(3.9) truncates
        let out = parse_settings(r#"{"countdown_s": "5", "auto_stop_min": 999}"#);
        assert_eq!(out["countdown_s"], 5);
        assert_eq!(out["auto_stop_min"], 180);
    }

    #[test]
    fn sanitize_and_camera_device() {
        assert_eq!(sanitize_prefix("my video!!"), "my_video");
        assert_eq!(sanitize_prefix("  "), "castmane");
        assert_eq!(sanitize_prefix("!!!"), "castmane");
        let out = parse_settings(r#"{"camera_device": "/dev/video3"}"#);
        assert_eq!(get_str(&out, "camera_device"), "/dev/video3");
        let out = parse_settings(r#"{"camera_device": "bogus"}"#);
        assert_eq!(get_str(&out, "camera_device"), "auto");
    }
}
