//! Theme token tables (port of `src/castmane/theme.py`): every theme
//! exposes the same 31 keys; tables live in `theme_data.rs` generated
//! from the Python registry. Module-level constants in Python stay
//! the light values for backwards compatibility.

use crate::theme_data::{_DARK, _DRACULA, _FOREST, _LIGHT, _MIDNIGHT, _NORD, _OCEAN};
use std::collections::HashMap;

pub const SUPPORTED_THEMES: [&str; 7] = [
    "light", "dark", "ocean", "midnight", "forest", "dracula", "nord",
];
pub const DEFAULT_THEME: &str = "dark";

fn table(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        "dark" => _DARK,
        "ocean" => _OCEAN,
        "midnight" => _MIDNIGHT,
        "forest" => _FOREST,
        "dracula" => _DRACULA,
        "nord" => _NORD,
        _ => _LIGHT,
    }
}

/// Clamp any input to a supported theme name (unknown -> dark default).
pub fn normalize_theme(name: &str) -> String {
    let short = name.trim().to_lowercase();
    if SUPPORTED_THEMES.contains(&short.as_str()) {
        short
    } else {
        DEFAULT_THEME.to_string()
    }
}

/// The colour table for a theme name (normalised first).
pub fn get_theme(name: &str) -> HashMap<String, String> {
    table(&normalize_theme(name))
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// WCAG relative luminance of a `#RRGGBB` colour, `None` when the
/// string does not parse the way Python's slicer would.
pub fn relative_luminance(hex_color: &str) -> Option<f64> {
    let cleaned = hex_color.trim().trim_start_matches('#');
    if cleaned.len() < 6 {
        return None;
    }
    let pair = |i: usize| u8::from_str_radix(&cleaned[i..i + 2], 16).ok();
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * lin(pair(0)?) + 0.7152 * lin(pair(2)?) + 0.0722 * lin(pair(4)?))
}

/// True when the surface colour is dark (ink artwork needs a tile).
/// Unparseable input is False, matching Python's except branch.
pub fn surface_is_dark(surface_hex: &str) -> bool {
    relative_luminance(surface_hex).is_some_and(|l| l < 0.4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_same_keys() {
        let light: Vec<&str> = _LIGHT.iter().map(|(k, _)| *k).collect();
        assert_eq!(light.len(), 31);
        for name in SUPPORTED_THEMES {
            let keys: Vec<String> = get_theme(name).keys().cloned().collect();
            assert_eq!(keys.len(), 31, "{name}");
        }
    }

    #[test]
    fn normalize_fallbacks_to_dark() {
        assert_eq!(normalize_theme("Nord"), "nord");
        assert_eq!(normalize_theme(" bogus "), "dark");
        assert_eq!(normalize_theme(""), "dark");
    }

    #[test]
    fn luminance_known_values() {
        assert!((relative_luminance("#FFFFFF").unwrap() - 1.0).abs() < 1e-9);
        assert!((relative_luminance("#000000").unwrap()).abs() < 1e-9);
        assert!(relative_luminance("#FFF").is_none());
        assert!(relative_luminance("nothex!!").is_none());
        assert!(surface_is_dark("#141924")); // midnight canvas-adjacent surface
        assert!(!surface_is_dark("#FFFFFF"));
        assert!(!surface_is_dark("garbage"));
    }
}
