//! Appearance settings backed by the shared Rust theme and translation tables.
use castmane_core::{config::AppConfig, i18n, theme};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, DropDown, Entry, Label, Orientation};

pub fn build(
    language: &str,
    current_theme: &str,
    on_saved: impl Fn(String, String) + 'static,
) -> GtkBox {
    let tr = |key: &str| i18n::get(key, language);
    let page = GtkBox::new(Orientation::Vertical, 14);
    page.set_margin_top(22);
    page.set_margin_bottom(22);
    page.set_margin_start(26);
    page.set_margin_end(26);
    page.set_valign(gtk4::Align::Start);
    let title = Label::new(Some(&tr("tab_settings")));
    title.add_css_class("page-title");
    title.set_halign(gtk4::Align::Start);
    page.append(&title);
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("card");
    let label = Label::new(Some(&tr("label_language")));
    label.add_css_class("row-label");
    label.set_halign(gtk4::Align::Start);
    card.append(&label);
    let languages = DropDown::from_strings(&["English", "Türkçe"]);
    languages.set_selected(u32::from(language == "tr"));
    card.append(&languages);
    let label = Label::new(Some(&tr("label_theme")));
    label.add_css_class("row-label");
    label.set_halign(gtk4::Align::Start);
    card.append(&label);
    let labels: Vec<String> = theme::SUPPORTED_THEMES
        .iter()
        .map(|name| tr(&format!("theme_{name}")))
        .collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let themes = DropDown::from_strings(&refs);
    themes.set_selected(
        theme::SUPPORTED_THEMES
            .iter()
            .position(|name| *name == current_theme)
            .unwrap_or(0) as u32,
    );
    card.append(&themes);
    page.append(&card);
    let keyboard = GtkBox::new(Orientation::Vertical, 12);
    keyboard.add_css_class("card");
    let title = Label::new(Some(&tr("card_shortcuts")));
    title.add_css_class("row-label");
    title.set_halign(gtk4::Align::Start);
    keyboard.append(&title);
    let current = crate::load_config().settings();
    let shortcuts: [Entry; 4] = std::array::from_fn(|index| {
        let (key, fallback) = [
            ("shortcut_record", "R"),
            ("shortcut_pause", "P"),
            ("shortcut_replay", "T"),
            ("shortcut_folder", "F"),
        ][index];
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let label = Label::new(Some(&tr(key)));
        label.set_hexpand(true);
        label.set_halign(gtk4::Align::Start);
        let entry = Entry::new();
        entry.set_text(current[key].as_str().unwrap_or(fallback));
        row.append(&label);
        row.append(&entry);
        keyboard.append(&row);
        entry
    });
    let hint = Label::new(Some(&tr("shortcuts_hint")));
    hint.add_css_class("row-hint");
    hint.set_wrap(true);
    keyboard.append(&hint);
    page.append(&keyboard);
    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let save = Button::with_label(&tr("settings_save"));
    let feedback = Label::new(None);
    feedback.add_css_class("page-sub");
    actions.append(&save);
    actions.append(&feedback);
    page.append(&actions);
    let saved = tr("settings_saved");
    let failed = tr("settings_save_failed");
    let invalid = tr("shortcuts_invalid");
    save.connect_clicked(move |_| {
        let language = if languages.selected() == 1 {
            "tr"
        } else {
            "en"
        };
        let theme = theme::SUPPORTED_THEMES
            .get(themes.selected() as usize)
            .copied()
            .unwrap_or("light");
        let values: Vec<String> = shortcuts
            .iter()
            .map(|e| e.text().trim().to_owned())
            .collect();
        let mut parsed = Vec::new();
        for value in &values {
            let Some(binding) = crate::shortcuts::parse(value) else {
                feedback.set_text(&invalid);
                return;
            };
            if value.chars().count() > 32 || parsed.contains(&binding) {
                feedback.set_text(&invalid);
                return;
            }
            parsed.push(binding);
        }
        let fields = serde_json::json!({"language": language, "theme": theme,
            "shortcut_record": values[0], "shortcut_pause": values[1],
            "shortcut_replay": values[2], "shortcut_folder": values[3]})
        .as_object()
        .unwrap()
        .clone();
        if AppConfig::settings_path()
            .as_deref()
            .is_some_and(|p| AppConfig::update(p, fields))
        {
            feedback.set_text(&saved);
            on_saved(language.into(), theme.into());
        } else {
            feedback.set_text(&failed);
        }
    });
    page
}
