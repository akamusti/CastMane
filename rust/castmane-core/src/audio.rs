//! Audio source resolution (port of `src/castmane/audio.py` pure parts)
//! and gain clamping (port of `config.clamp_gain`).
//!
//! `pactl` itself stays on the Python side: `list_pulse_sources` shells
//! out and returns [] on any failure; the deterministic decisions on
//! top of that list (alias mapping, `.monitor` pick, gain fallback)
//! live here.

pub const MIC_ALIASES: [&str; 4] = ["", "auto", "default", "mic"];
pub const DESKTOP_ALIASES: [&str; 2] = ["", "auto"];

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Clamp any input to "mic", "desktop" or "both" (fallback: "mic").
pub fn normalize_audio_mode(mode: &str) -> String {
    let m = norm(mode);
    if ["mic", "desktop", "both"].contains(&m.as_str()) {
        m
    } else {
        "mic".into()
    }
}

/// Pick the desktop-audio (`.monitor`) source, or "" when there is none.
pub fn detect_monitor_source(sources: &[String]) -> String {
    sources
        .iter()
        .find(|s| s.ends_with(".monitor"))
        .cloned()
        .unwrap_or_default()
}

/// Map mic aliases to the PulseAudio "default" device.
pub fn resolve_mic_source(value: &str) -> String {
    if MIC_ALIASES.contains(&norm(value).as_str()) {
        "default".into()
    } else {
        value.trim().to_string()
    }
}

/// Map "auto" to the already-detected `.monitor` device ("" when none).
/// Detection (pactl) stays Python-side; the caller passes the result.
pub fn resolve_desktop_source(value: &str, detected_monitor: &str) -> String {
    if DESKTOP_ALIASES.contains(&norm(value).as_str()) {
        detected_monitor.to_string()
    } else {
        value.trim().to_string()
    }
}

/// Software gain multiplier, clamped to 0.0..=5.0 (clipping risk).
/// NaN (Python-side garbage float) maps to 1.0 like the Python clamp.
pub fn clamp_gain(value: f64) -> f64 {
    if value.is_nan() {
        1.0
    } else {
        value.clamp(0.0, 5.0)
    }
}

/// Per-source (mic, desktop) gains with legacy `audio_gain` fallback:
/// when both new gains are at default (1.0) but the legacy master is
/// not, the master applies to both.
pub fn effective_gains(legacy: f64, mic: f64, desk: f64) -> (f64, f64) {
    let legacy = clamp_gain(legacy);
    let mic = clamp_gain(mic);
    let desk = clamp_gain(desk);
    if mic == 1.0 && desk == 1.0 && legacy != 1.0 {
        (legacy, legacy)
    } else {
        (mic, desk)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_normalization() {
        assert_eq!(normalize_audio_mode("both"), "both");
        assert_eq!(normalize_audio_mode(" Desktop "), "desktop");
        assert_eq!(normalize_audio_mode("bogus"), "mic");
        assert_eq!(normalize_audio_mode(""), "mic");
    }

    #[test]
    fn mic_aliases() {
        for a in ["", "auto", "Default", " mic "] {
            assert_eq!(resolve_mic_source(a), "default");
        }
        assert_eq!(resolve_mic_source(" usb-mic "), "usb-mic");
    }

    #[test]
    fn desktop_auto_uses_detected() {
        assert_eq!(
            resolve_desktop_source("auto", "sink.monitor"),
            "sink.monitor"
        );
        assert_eq!(resolve_desktop_source("", "sink.monitor"), "sink.monitor");
        assert_eq!(resolve_desktop_source(" my.monitor ", "x"), "my.monitor");
    }

    #[test]
    fn monitor_pick_first() {
        let srcs: Vec<String> = ["a".into(), "sink.monitor".into(), "b.monitor".into()]
            .iter()
            .cloned()
            .collect();
        assert_eq!(detect_monitor_source(&srcs), "sink.monitor");
        assert_eq!(detect_monitor_source(&[]), "");
    }

    #[test]
    fn gains_clamp_and_legacy_fallback() {
        assert_eq!(clamp_gain(9.0), 5.0);
        assert_eq!(clamp_gain(-1.0), 0.0);
        assert_eq!(clamp_gain(f64::NAN), 1.0);
        assert_eq!(effective_gains(2.0, 1.0, 1.0), (2.0, 2.0));
        assert_eq!(effective_gains(2.0, 1.5, 1.0), (1.5, 1.0));
        assert_eq!(effective_gains(9.0, 1.0, 1.0), (5.0, 5.0));
    }
}
