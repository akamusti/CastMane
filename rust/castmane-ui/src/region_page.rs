//! Fixed X11 recording regions. Wayland source selection belongs to the portal.
use crate::widgets::Switch;
use castmane_core::config::{AppConfig, CaptureSettings, RegionSettings};
use castmane_core::i18n;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Grid, Label, Orientation, SpinButton};

pub fn build(language: &str) -> GtkBox {
    let tr = |key: &str| i18n::get(key, language);
    let path = AppConfig::settings_path();
    let region = path
        .as_deref()
        .map(RegionSettings::load)
        .unwrap_or_default();
    let wayland = crate::recording::wayland_session();
    let page = GtkBox::new(Orientation::Vertical, 14);
    page.set_margin_top(22);
    page.set_margin_bottom(22);
    page.set_margin_start(26);
    page.set_margin_end(26);
    page.set_valign(gtk4::Align::Start);
    let title = Label::new(Some(&tr("tab_region")));
    title.add_css_class("page-title");
    title.set_halign(gtk4::Align::Start);
    page.append(&title);

    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("card");
    let row = GtkBox::new(Orientation::Horizontal, 10);
    let label = Label::new(Some(&tr("region_enable")));
    label.add_css_class("row-label");
    label.set_hexpand(true);
    label.set_halign(gtk4::Align::Start);
    let enabled = Switch::new(region.enabled());
    row.append(&label);
    row.append(enabled.widget());
    card.append(&row);

    let controls = GtkBox::new(Orientation::Vertical, 12);
    let grid = Grid::new();
    grid.set_column_spacing(12);
    grid.set_row_spacing(8);
    let spins: [SpinButton; 4] = std::array::from_fn(|index| {
        let label = Label::new(Some(["X", "Y", "W", "H"][index]));
        label.add_css_class("row-label");
        let spin = SpinButton::with_range(0.0, 10000.0, 1.0);
        spin.set_hexpand(true);
        spin.set_value([region.x, region.y, region.width, region.height][index] as f64);
        let col = (index % 2) as i32 * 2;
        let line = (index / 2) as i32;
        grid.attach(&label, col, line, 1, 1);
        grid.attach(&spin, col + 1, line, 1, 1);
        spin
    });
    controls.append(&grid);
    let presets = GtkBox::new(Orientation::Horizontal, 8);
    for (key, dimensions) in [
        ("region_preset_1080", (1920, 1080)),
        ("region_preset_720", (1280, 720)),
        ("region_preset_full", (0, 0)),
    ] {
        let button = Button::with_label(&tr(key));
        let spins = spins.clone();
        let switch = enabled.widget().clone();
        button.connect_clicked(move |_| {
            let (width, height) = dimensions;
            for (spin, value) in spins.iter().zip([0, 0, width, height]) {
                spin.set_value(value as f64);
            }
            switch.set_active(width > 0);
        });
        presets.append(&button);
    }
    controls.append(&presets);
    card.append(&controls);
    controls.set_sensitive(!wayland && region.enabled());
    let controls_for_switch = controls.clone();
    enabled.widget().connect_active_notify(move |switch| {
        controls_for_switch.set_sensitive(!wayland && switch.is_active());
    });
    enabled.widget().set_sensitive(!wayland);

    let hint = Label::new(Some(&tr(if wayland {
        "region_wayland_hint"
    } else {
        "region_hint"
    })));
    hint.add_css_class("row-hint");
    hint.set_wrap(true);
    hint.set_halign(gtk4::Align::Start);
    card.append(&hint);
    if !wayland {
        let hint = Label::new(Some(&tr("region_mode_hint")));
        hint.add_css_class("row-hint");
        hint.set_wrap(true);
        hint.set_halign(gtk4::Align::Start);
        card.append(&hint);
    }
    page.append(&card);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let save = Button::with_label(&tr("region_save"));
    save.set_sensitive(!wayland);
    let feedback = Label::new(None);
    feedback.add_css_class("page-sub");
    feedback.set_wrap(true);
    actions.append(&save);
    actions.append(&feedback);
    page.append(&actions);
    let enabled = enabled.widget().clone();
    let invalid = tr("region_invalid");
    let mode_hint = tr("region_mode_hint");
    let saved = tr("region_saved");
    let failed = tr("region_save_failed");
    save.connect_clicked(move |_| {
        let region = if enabled.is_active() {
            RegionSettings {
                x: spins[0].value_as_int().into(),
                y: spins[1].value_as_int().into(),
                width: spins[2].value_as_int().into(),
                height: spins[3].value_as_int().into(),
            }
        } else {
            RegionSettings::default()
        };
        if enabled.is_active() && !region.valid() {
            feedback.set_text(&invalid);
            return;
        }
        if enabled.is_active()
            && path
                .as_deref()
                .is_some_and(|p| CaptureSettings::load(p).mode != "fullscreen")
        {
            feedback.set_text(&mode_hint);
            return;
        }
        feedback.set_text(if path.as_deref().is_some_and(|p| region.save(p)) {
            &saved
        } else {
            &failed
        });
    });
    page
}
