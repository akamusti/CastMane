//! Appearance settings backed by the shared Rust theme and translation tables.
use castmane_core::{config::AppConfig, i18n, theme};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, DropDown, Label, Orientation};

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
    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let save = Button::with_label(&tr("settings_save"));
    let feedback = Label::new(None);
    feedback.add_css_class("page-sub");
    actions.append(&save);
    actions.append(&feedback);
    page.append(&actions);
    let saved = tr("settings_saved");
    let failed = tr("settings_save_failed");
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
        let fields = serde_json::json!({"language": language, "theme": theme})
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
