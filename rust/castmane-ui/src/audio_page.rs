//! Audio source and per-channel gain controls.
use crate::widgets::{SegmentedControl, Switch};
use castmane_core::config::{AppConfig, AudioSettings};
use castmane_core::i18n;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Entry, Label, Orientation, Scale};

pub fn build(language: &str) -> GtkBox {
    let tr = |key: &str| i18n::get(key, language);
    let path = AppConfig::settings_path();
    let config = path
        .as_deref()
        .map(AudioSettings::load)
        .unwrap_or_else(|| AudioSettings {
            enabled: false,
            mode: "mic".into(),
            mic_source: "auto".into(),
            desktop_source: "auto".into(),
            mic_gain: 1.0,
            desktop_gain: 1.0,
        });
    let page = GtkBox::new(Orientation::Vertical, 14);
    page.set_margin_top(22);
    page.set_margin_bottom(22);
    page.set_margin_start(26);
    page.set_margin_end(26);
    page.set_valign(gtk4::Align::Start);
    let title = Label::new(Some(&tr("tab_audio")));
    title.add_css_class("page-title");
    title.set_halign(gtk4::Align::Start);
    page.append(&title);

    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("card");
    let enabled_row = GtkBox::new(Orientation::Horizontal, 10);
    let enabled_label = Label::new(Some(&tr("audio_check")));
    enabled_label.add_css_class("row-label");
    enabled_label.set_hexpand(true);
    enabled_label.set_halign(gtk4::Align::Start);
    let enabled = Switch::new(config.enabled);
    enabled_row.append(&enabled_label);
    enabled_row.append(enabled.widget());
    card.append(&enabled_row);

    let label = Label::new(Some(&tr("audio_mode")));
    label.add_css_class("row-label");
    label.set_halign(gtk4::Align::Start);
    card.append(&label);
    let options = [
        tr("audio_mode_mic"),
        tr("audio_mode_desktop"),
        tr("audio_mode_both"),
    ];
    let mode = SegmentedControl::new(
        &[&options[0], &options[1], &options[2]],
        match config.mode.as_str() {
            "desktop" => 1,
            "both" => 2,
            _ => 0,
        },
    );
    mode.widget().set_halign(gtk4::Align::Start);
    card.append(mode.widget());

    let mic_source = source_entry(&card, &tr("label_source_name"), &config.mic_source);
    let desktop_source = source_entry(&card, &tr("label_desktop_source"), &config.desktop_source);
    let hint = Label::new(Some(&tr("audio_hint")));
    hint.add_css_class("row-hint");
    hint.set_wrap(true);
    hint.set_halign(gtk4::Align::Start);
    card.append(&hint);
    page.append(&card);

    let mixer = GtkBox::new(Orientation::Vertical, 12);
    mixer.add_css_class("card");
    let heading = Label::new(Some(&tr("card_mixer")));
    heading.add_css_class("row-label");
    heading.set_halign(gtk4::Align::Start);
    mixer.append(&heading);
    let mic_gain = gain_control(&mixer, &tr("label_mic_gain"), config.mic_gain);
    let desktop_gain = gain_control(&mixer, &tr("label_desktop_gain"), config.desktop_gain);
    let hint = Label::new(Some(&tr("mixer_hint")));
    hint.add_css_class("row-hint");
    hint.set_wrap(true);
    hint.set_halign(gtk4::Align::Start);
    mixer.append(&hint);
    page.append(&mixer);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let save = Button::with_label(&tr("audio_save"));
    let feedback = Label::new(None);
    feedback.add_css_class("page-sub");
    actions.append(&save);
    actions.append(&feedback);
    page.append(&actions);
    let enabled_widget = enabled.widget().clone();
    let saved = tr("audio_saved");
    let failed = tr("audio_save_failed");
    save.connect_clicked(move |_| {
        let settings = AudioSettings {
            enabled: enabled_widget.is_active(),
            mode: ["mic", "desktop", "both"][mode.selected_index()].into(),
            mic_source: mic_source.text().to_string(),
            desktop_source: desktop_source.text().to_string(),
            mic_gain: mic_gain.value(),
            desktop_gain: desktop_gain.value(),
        };
        feedback.set_text(if path.as_deref().is_some_and(|p| settings.save(p)) {
            &saved
        } else {
            &failed
        });
    });
    page
}

fn source_entry(card: &GtkBox, title: &str, value: &str) -> Entry {
    let label = Label::new(Some(title));
    label.add_css_class("row-label");
    label.set_halign(gtk4::Align::Start);
    card.append(&label);
    let entry = Entry::new();
    entry.set_text(value);
    entry.set_placeholder_text(Some("auto"));
    card.append(&entry);
    entry
}

fn gain_control(card: &GtkBox, title: &str, value: f64) -> Scale {
    let row = GtkBox::new(Orientation::Horizontal, 10);
    let label = Label::new(Some(title));
    label.add_css_class("row-label");
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    let percent = Label::new(Some(&format!("{:.0}%", value * 100.0)));
    row.append(&label);
    row.append(&percent);
    card.append(&row);
    let scale = Scale::with_range(Orientation::Horizontal, 0.0, 5.0, 0.1);
    scale.set_draw_value(false);
    scale.set_value(value);
    scale.connect_value_changed(move |scale| {
        percent.set_text(&format!("{:.0}%", scale.value() * 100.0))
    });
    card.append(&scale);
    scale
}
