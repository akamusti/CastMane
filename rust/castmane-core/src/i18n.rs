//! UI translations (port of `src/castmane/i18n.py`): English is the
//! default and the fallback; Turkish is opt-in. Tables live in
//! `i18n_data.rs`, generated from the Python `STRINGS` dict.

use crate::i18n_data::{EN, TR};

pub const DEFAULT_LANGUAGE: &str = "en";
pub const SUPPORTED_LANGUAGES: [&str; 2] = ["en", "tr"];

fn table(lang: &str) -> &'static [(&'static str, &'static str)] {
    match lang {
        "tr" => TR,
        _ => EN,
    }
}

fn lookup<'a>(table: &'a [(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    table
        .binary_search_by(|(k, _)| (*k).cmp(key))
        .ok()
        .map(|i| table[i].1)
}

/// Return the translated string, falling back to English, then to the
/// key itself (same chain as Python `get`).
pub fn get(key: &str, lang: &str) -> String {
    let table = table(lang);
    lookup(table, key)
        .or_else(|| lookup(EN, key))
        .unwrap_or(key)
        .to_string()
}

/// Clamp any input to a supported language code. Accepts common
/// variants like "tr-TR" / "en_US".
pub fn normalize(lang: &str) -> String {
    let lowered = lang.trim().to_lowercase();
    if SUPPORTED_LANGUAGES.contains(&lowered.as_str()) {
        return lowered;
    }
    let short: String = lowered
        .replace('_', "-")
        .split('-')
        .next()
        .unwrap_or("")
        .to_string();
    if SUPPORTED_LANGUAGES.contains(&short.as_str()) {
        short
    } else {
        DEFAULT_LANGUAGE.to_string()
    }
}

pub fn keys(lang: &str) -> Vec<String> {
    table(lang).iter().map(|(k, _)| k.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_tr_key_parity_exact() {
        let en: Vec<&str> = EN.iter().map(|(k, _)| *k).collect();
        let tr: Vec<&str> = TR.iter().map(|(k, _)| *k).collect();
        assert_eq!(en, tr);
        assert_eq!(en.len(), 193);
    }

    #[test]
    fn get_fallback_chain() {
        assert_eq!(get("rec_start", "tr"), "Kayda Başla");
        assert_eq!(get("rec_start", "en"), "Start Recording");
        assert_eq!(get("rec_start", "de"), "Start Recording"); // unknown lang -> en table
        assert_eq!(get("no_such_key", "tr"), "no_such_key"); // unknown key -> key
    }

    #[test]
    fn normalize_variants() {
        assert_eq!(normalize("tr-TR"), "tr");
        assert_eq!(normalize("en_US"), "en");
        assert_eq!(normalize(" TR "), "tr");
        assert_eq!(normalize("de"), "en");
        assert_eq!(normalize(""), "en");
    }
}
