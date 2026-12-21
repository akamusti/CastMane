//! Source, video quality and cursor settings for the next recording.
use crate::widgets::{SegmentedControl, Switch};
use castmane_core::config::{
    AppConfig, CaptureSettings, BITRATE_MAX_KBPS, BITRATE_MIN_KBPS, FPS_MAX, FPS_MIN,
};
use castmane_core::i18n;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Entry, Label, Orientation, SpinButton};

fn parse_window_id(text: &str) -> Option<i64> {
    let text = text.trim();
    let id = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16).ok()?
    } else {
        text.parse().ok()?
    };
    (id > 0 && id <= u32::MAX as i64).then_some(id)
}

fn pick_window(entry: &Entry, feedback: &Label, failed: String) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let id = std::process::Command::new("xwininfo")
            .arg("-int")
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .and_then(|text| {
                text.lines().find_map(|line| {
                    line.split_once("Window id:")
                        .and_then(|(_, rest)| rest.split_whitespace().next())
                        .and_then(parse_window_id)
                })
            });
        let _ = tx.send(id);
    });
    let entry = entry.downgrade();
    let feedback = feedback.downgrade();
    gtk4::glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        match rx.try_recv() {
            Ok(id) => {
                if let Some(entry) = entry.upgrade() {
                    if let Some(id) = id {
                        entry.set_text(&format!("{id:#x}"));
                    } else if let Some(feedback) = feedback.upgrade() {
                        feedback.set_text(&failed);
                    }
                }
                gtk4::glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => gtk4::glib::ControlFlow::Continue,
            Err(_) => gtk4::glib::ControlFlow::Break,
        }
    });
}

fn label(card: &GtkBox, text: &str) {
    let label = Label::new(Some(text));
    label.add_css_class("row-label");
    label.set_halign(gtk4::Align::Start);
    card.append(&label);
}

pub fn build(language: &str) -> GtkBox {
    let tr = |key: &str| i18n::get(key, language);
    let path = AppConfig::settings_path();
    let config = path
        .as_deref()
        .map(CaptureSettings::load)
        .unwrap_or_else(|| CaptureSettings {
            mode: "fullscreen".into(),
            window_id: 0,
            quality: "balanced".into(),
            fps: 30,
            bitrate_kbps: 8000,
            show_cursor: true,
        });
    let page = GtkBox::new(Orientation::Vertical, 14);
    page.set_margin_top(22);
    page.set_margin_bottom(22);
    page.set_margin_start(26);
    page.set_margin_end(26);
    page.set_valign(gtk4::Align::Start);
    let title = Label::new(Some(&tr("tab_capture")));
    title.add_css_class("page-title");
    title.set_halign(gtk4::Align::Start);
    page.append(&title);

    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("card");
    label(&card, &tr("label_source"));
    let modes = [tr("mode_fullscreen"), tr("mode_window"), tr("mode_ask")];
    let mode = SegmentedControl::new(
        &[&modes[0], &modes[1], &modes[2]],
        match config.mode.as_str() {
            "window" => 1,
            "ask" => 2,
            _ => 0,
        },
    );
    mode.widget().set_halign(gtk4::Align::Start);
    card.append(mode.widget());

    let window_row = GtkBox::new(Orientation::Vertical, 6);
    label(&window_row, &tr("capture_window_id"));
    let window_controls = GtkBox::new(Orientation::Horizontal, 8);
    let window_id = Entry::new();
    window_id.set_hexpand(true);
    if config.window_id > 0 {
        window_id.set_text(&format!("{:#x}", config.window_id));
    }
    let pick = Button::with_label(&tr("capture_pick_window"));
    window_controls.append(&window_id);
    window_controls.append(&pick);
    window_row.append(&window_controls);
    let hint = Label::new(Some(&tr("capture_window_hint")));
    hint.add_css_class("row-hint");
    hint.set_wrap(true);
    hint.set_halign(gtk4::Align::Start);
    window_row.append(&hint);
    let x11 = !crate::recording::wayland_session();
    window_row.set_visible(x11 && mode.selected_index() == 1);
    card.append(&window_row);
    let row = window_row.clone();
    mode.connect_changed(move |index| row.set_visible(x11 && index == 1));

    label(&card, &tr("label_quality"));
    let quality_labels = [
        tr("quality_draft"),
        tr("quality_balanced"),
        tr("quality_high"),
        tr("quality_custom"),
    ];
    let quality = SegmentedControl::new(
        &[
            &quality_labels[0],
            &quality_labels[1],
            &quality_labels[2],
            &quality_labels[3],
        ],
        match config.quality.as_str() {
            "draft" => 0,
            "high" => 2,
            "custom" => 3,
            _ => 1,
        },
    );
    quality.widget().set_halign(gtk4::Align::Start);
    card.append(quality.widget());
    label(&card, &tr("label_fps"));
    let fps = SpinButton::with_range(FPS_MIN as f64, FPS_MAX as f64, 1.0);
    fps.set_value(config.fps as f64);
    card.append(&fps);
    label(&card, &tr("label_bitrate"));
    let bitrate = SpinButton::with_range(BITRATE_MIN_KBPS as f64, BITRATE_MAX_KBPS as f64, 100.0);
    bitrate.set_value(config.bitrate_kbps as f64);
    card.append(&bitrate);
    fps.set_sensitive(quality.selected_index() == 3);
    bitrate.set_sensitive(quality.selected_index() == 3);
    let fps_control = fps.clone();
    let bitrate_control = bitrate.clone();
    quality.connect_changed(move |index| {
        if let Some((f, b)) = [(24., 4000.), (30., 8000.), (60., 16000.)].get(index) {
            fps_control.set_value(*f);
            bitrate_control.set_value(*b);
        }
        fps_control.set_sensitive(index == 3);
        bitrate_control.set_sensitive(index == 3);
    });
    let cursor_row = GtkBox::new(Orientation::Horizontal, 8);
    let cursor_label = Label::new(Some(&tr("label_cursor")));
    cursor_label.set_hexpand(true);
    cursor_label.set_halign(gtk4::Align::Start);
    let cursor = Switch::new(config.show_cursor);
    cursor_row.append(&cursor_label);
    cursor_row.append(cursor.widget());
    card.append(&cursor_row);
    page.append(&card);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let save = Button::with_label(&tr("capture_save"));
    let feedback = Label::new(None);
    feedback.add_css_class("page-sub");
    actions.append(&save);
    actions.append(&feedback);
    page.append(&actions);
    let picker_entry = window_id.clone();
    let picker_feedback = feedback.clone();
    let pick_failed = tr("capture_pick_failed");
    pick.connect_clicked(move |_| {
        pick_window(&picker_entry, &picker_feedback, pick_failed.clone())
    });
    let saved = tr("capture_saved");
    let failed = tr("capture_save_failed");
    let window_hint = tr("capture_window_hint");
    let cursor = cursor.widget().clone();
    save.connect_clicked(move |_| {
        let index = mode.selected_index();
        let id = parse_window_id(&window_id.text()).unwrap_or(0);
        if x11 && index == 1 && id == 0 {
            feedback.set_text(&window_hint);
            return;
        }
        let settings = CaptureSettings {
            mode: ["fullscreen", "window", "ask"][index].into(),
            window_id: id,
            quality: ["draft", "balanced", "high", "custom"][quality.selected_index()].into(),
            fps: fps.value_as_int().into(),
            bitrate_kbps: bitrate.value_as_int().into(),
            show_cursor: cursor.is_active(),
        };
        feedback.set_text(if path.as_deref().is_some_and(|p| settings.save(p)) {
            &saved
        } else {
            &failed
        });
    });
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window_ids_accept_hex_and_decimal() {
        assert_eq!(parse_window_id("0x123"), Some(291));
        assert_eq!(parse_window_id("291"), Some(291));
        for invalid in ["", "0", "-1", "0xzz", "4294967296"] {
            assert_eq!(parse_window_id(invalid), None);
        }
    }
}
