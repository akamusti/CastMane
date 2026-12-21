//! CastMane GTK4 UI — Phase 3.
//!
//! Item 1 (toolkit skeleton) landed the binary; this revision adds
//! item 2: the pilot page, plus item 3's reusable controls. Design
//! direction (user decision recorded
//! in `docs/RUST_MIGRATION_ROADMAP.md`): a brand-new interface, not a
//! replica of the old Qt UI — behaviour parity matters, the old look
//! does not. The layout here is a dark navigation rail plus a light
//! content card: fresh ground, deliberately unlike the old window.
//!
//! The Output page persists its settings to the shared AppConfig file.
//! The remaining nav entries are placeholders for their own items.

use castmane_core::config::AppConfig;
use gtk4::gio;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Entry, FileDialog, Label, Orientation,
    ScrolledWindow,
};
use widgets::SegmentedControl;

pub mod widgets;

const APP_ID: &str = "com.github.akamusti.CastMane";

const CSS: &str = r"
.sidebar { background: #1c1a17; color: #e8e2d9; }
.sidebar .brand { font-size: 15px; font-weight: 700; color: #f5f1ea; }
.sidebar .tag { font-size: 10px; color: #8f887d; }
.nav-item {
  background: transparent; border: none; box-shadow: none;
  color: #b7b0a4; font-size: 12.5px; padding: 7px 10px; border-radius: 7px;
}
.nav-item:hover { background: #2a2723; color: #e8e2d9; }
.nav-item.active { background: #33302b; color: #ffffff; font-weight: 600; }
.nav-item:disabled { color: #6d675e; }
.content { background: #f6f4f0; }
.page-title { font-size: 21px; font-weight: 700; color: #211d19; }
.page-sub { font-size: 12px; color: #7a746a; }
.card {
  background: #ffffff; border: 1px solid #e3ded5; border-radius: 12px;
  padding: 18px 20px;
}
.row-label { font-size: 12.5px; font-weight: 600; color: #2b2723; }
.row-hint { font-size: 11px; color: #8d867c; }
.cm-segmented {
  background: #ebe7e0; border-radius: 8px; padding: 3px;
}
.cm-segmented button {
  background: transparent; border: none; box-shadow: none;
  color: #5f574d; font-size: 12px; padding: 6px 16px; border-radius: 6px;
}
.cm-segmented button:hover { background: #ded9d1; }
.cm-segmented button:checked { background: #211d19; color: #ffffff; }
.cm-segmented button:focus { outline: 2px solid #875a42; outline-offset: 2px; }
.cm-segmented button:disabled { color: #8d867c; }
.cm-switch slider {
  background: #d4cec5; border-radius: 999px; min-width: 36px; min-height: 20px;
}
.cm-switch:checked slider { background: #806048; }
.cm-switch:disabled { opacity: 0.55; }
.cm-record-button {
  background: #a53f2b; color: #ffffff; border: none; border-radius: 999px;
  padding: 9px 16px; font-weight: 600;
}
.cm-record-button:hover { background: #8f3425; }
.cm-record-button:focus { outline: 2px solid #875a42; outline-offset: 2px; }
.cm-record-button:disabled { opacity: 0.55; }
.cm-record-button-recording { background: #302b26; color: #ffffff; }
.cm-record-button-recording:hover { background: #211d19; }
.cm-record-button-paused { background: #9a672b; color: #ffffff; }
.cm-record-button-paused:hover { background: #805321; }
label.cm-status-dot {
  min-width: 8px; min-height: 8px; border-radius: 999px;
  background: #89837b;
}
label.cm-status-recording { background: #b4402d; }
label.cm-status-paused { background: #9a672b; }
label.cm-status-error { background: #b42318; }
.cm-status-label { color: #514a42; font-size: 11px; }
.cm-mark-tile {
  background: #ffffff; border: 1px solid #e3ded5; border-radius: 10px;
  padding: 8px 12px;
}
.cm-mark-tile:hover { background: #f6f4f0; }
.cm-mark-tile:focus { outline: 2px solid #875a42; outline-offset: 2px; }
.cm-mark-tile.selected { background: #eee8df; border-color: #b5a28e; }
.cm-mark-index { color: #716a60; font-size: 10px; font-weight: 600; }
.cm-mark-time { color: #211d19; font-variant-numeric: tabular-nums; }
";

fn load_css() {
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn nav_item(label: &str, active: bool, enabled: bool) -> Button {
    let b = Button::with_label(label);
    b.add_css_class("nav-item");
    b.set_halign(gtk4::Align::Start);
    if active {
        b.add_css_class("active");
    }
    b.set_sensitive(enabled);
    b
}

fn build_sidebar() -> GtkBox {
    let sidebar = GtkBox::new(Orientation::Vertical, 2);
    sidebar.add_css_class("sidebar");
    sidebar.set_width_request(168);
    sidebar.set_margin_top(16);
    sidebar.set_margin_bottom(16);
    sidebar.set_margin_start(10);
    sidebar.set_margin_end(10);
    sidebar.set_spacing(2);

    let brand = Label::new(Some("CastMane"));
    brand.add_css_class("brand");
    brand.set_halign(gtk4::Align::Start);
    brand.set_margin_start(10);
    brand.set_margin_bottom(2);
    sidebar.append(&brand);

    let tag = Label::new(Some("screen recorder"));
    tag.add_css_class("tag");
    tag.set_halign(gtk4::Align::Start);
    tag.set_margin_start(10);
    tag.set_margin_bottom(14);
    sidebar.append(&tag);

    for (label, active, enabled) in [
        ("Studio", false, false),
        ("Capture", false, false),
        ("Audio", false, false),
        ("Region", false, false),
        ("Output", true, true),
        ("Settings", false, false),
    ] {
        sidebar.append(&nav_item(label, active, enabled));
    }
    sidebar
}

fn build_output_page(window: &ApplicationWindow, config: AppConfig) -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 14);
    page.set_margin_top(22);
    page.set_margin_bottom(22);
    page.set_margin_start(26);
    page.set_margin_end(26);
    page.set_valign(gtk4::Align::Start);

    let title = Label::new(Some("Output"));
    title.add_css_class("page-title");
    title.set_halign(gtk4::Align::Start);
    page.append(&title);

    let sub = Label::new(Some(
        "Where finished recordings land, and how they are named.",
    ));
    sub.add_css_class("page-sub");
    sub.set_halign(gtk4::Align::Start);
    page.append(&sub);

    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("card");

    // Output folder row: entry + browse button.
    let folder_label = Label::new(Some("Output folder"));
    folder_label.add_css_class("row-label");
    folder_label.set_halign(gtk4::Align::Start);
    card.append(&folder_label);

    let folder_row = GtkBox::new(Orientation::Horizontal, 8);
    let folder_entry = Entry::new();
    folder_entry.set_text(&config.output_dir.to_string_lossy());
    folder_entry.set_hexpand(true);
    folder_row.append(&folder_entry);

    let browse = Button::with_label("Browse…");
    let entry_for_dialog = folder_entry.clone();
    let window_for_dialog = window.clone();
    browse.connect_clicked(move |_| {
        let dialog = FileDialog::new();
        dialog.set_title("Choose output folder");
        let entry = entry_for_dialog.clone();
        dialog.select_folder(
            Some(&window_for_dialog),
            Option::<&gio::Cancellable>::None,
            move |result| {
                if let Ok(file) = result {
                    if let Some(path) = file.path() {
                        entry.set_text(&path.display().to_string());
                    }
                }
            },
        );
    });
    folder_row.append(&browse);
    card.append(&folder_row);

    let folder_hint = Label::new(Some("Finished files land here. Needs ~100 MB free."));
    folder_hint.add_css_class("row-hint");
    folder_hint.set_halign(gtk4::Align::Start);
    card.append(&folder_hint);

    // Format row: MP4 | MKV segmented control.
    let format_label = Label::new(Some("Format"));
    format_label.add_css_class("row-label");
    format_label.set_halign(gtk4::Align::Start);
    format_label.set_margin_top(6);
    card.append(&format_label);

    let format = SegmentedControl::new(&["MP4", "MKV"], usize::from(config.output_format == "mkv"));
    format.widget().set_halign(gtk4::Align::Start);
    card.append(format.widget());

    let format_hint = Label::new(Some("MP4 plays everywhere. MKV skips the remux on stop."));
    format_hint.add_css_class("row-hint");
    format_hint.set_halign(gtk4::Align::Start);
    card.append(&format_hint);

    // Filename prefix row.
    let prefix_label = Label::new(Some("Filename prefix"));
    prefix_label.add_css_class("row-label");
    prefix_label.set_halign(gtk4::Align::Start);
    prefix_label.set_margin_top(6);
    card.append(&prefix_label);

    let prefix_entry = Entry::new();
    prefix_entry.set_text(&config.filename_prefix);
    prefix_entry.set_hexpand(true);
    card.append(&prefix_entry);

    let prefix_hint = Label::new(Some(
        "Letters, digits, - and _ only. A timestamp is appended automatically.",
    ));
    prefix_hint.add_css_class("row-hint");
    prefix_hint.set_halign(gtk4::Align::Start);
    card.append(&prefix_hint);

    page.append(&card);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let save = Button::with_label("Save output settings");
    save.set_halign(gtk4::Align::Start);
    let feedback = Label::new(None);
    feedback.add_css_class("page-sub");
    actions.append(&save);
    actions.append(&feedback);
    page.append(&actions);
    save.connect_clicked(move |_| {
        let dir = folder_entry.text();
        if dir.trim().is_empty() {
            feedback.set_text("Choose an output folder.");
            return;
        }
        let mut updated = config.clone();
        updated.output_dir = std::path::PathBuf::from(dir.as_str());
        updated.output_format = if format.selected_index() == 1 {
            "mkv"
        } else {
            "mp4"
        }
        .into();
        updated.filename_prefix = castmane_core::config::sanitize_prefix(&prefix_entry.text());
        match AppConfig::settings_path() {
            Some(path) if updated.save(&path) => {
                prefix_entry.set_text(&updated.filename_prefix);
                feedback.set_text("Output settings saved.");
            }
            _ => feedback.set_text("Could not save output settings."),
        }
    });

    page
}

fn build_ui(app: &Application) {
    load_css();
    let window = ApplicationWindow::builder()
        .application(app)
        .title("CastMane")
        .default_width(820)
        .default_height(540)
        .build();

    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("content");
    root.append(&build_sidebar());

    let scrolled = ScrolledWindow::new();
    scrolled.set_hexpand(true);
    let config = AppConfig::settings_path()
        .map(|path| AppConfig::load(&path))
        .unwrap_or_default();
    scrolled.set_child(Some(&build_output_page(&window, config)));
    root.append(&scrolled);

    window.set_child(Some(&root));
    window.present();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("castmane-ui {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("CastMane UI (Phase 3 pilot)\n\nUsage: castmane-ui [--version]\n");
        return;
    }

    let app = Application::new(Some(APP_ID), Default::default());
    app.connect_activate(build_ui);
    app.run_with_args(&[] as &[&str]);
}
