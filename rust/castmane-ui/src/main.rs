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
    Application, ApplicationWindow, Box as GtkBox, Button, DropDown, Entry, FileDialog, Label,
    Orientation, Picture, Scale, ScrolledWindow, SpinButton,
};
use preview::{CameraPreview, PreviewState};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use widgets::{
    MarkTile, RecordButton, RecordButtonState, SegmentedControl, StatusDot, StatusDotState, Switch,
};

mod audio_page;
mod capture_page;
mod preview;
mod recording;
mod recovery;
mod region_page;
mod settings_page;
mod shortcuts;
mod tray;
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
.cm-segmented button:checked label { color: #ffffff; }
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
label.cm-status-countdown { background: #b07d2b; }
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
.preview-stage { background: #101012; border-radius: 10px; }
.camera-pip {
  background: #141519; border: 1px solid rgba(255,255,255,0.4);
  border-radius: 8px; padding: 2px;
}
.corner-btn { padding: 2px 8px; font-size: 10.5px; }
";

thread_local! {
    static CSS_PROVIDERS: RefCell<Vec<gtk4::CssProvider>> = const { RefCell::new(Vec::new()) };
}

fn load_css(theme: &str) {
    let Some(display) = gtk4::gdk::Display::default() else {
        return;
    };
    CSS_PROVIDERS.with(|providers| {
        let mut providers = providers.borrow_mut();
        for provider in providers.drain(..) {
            gtk4::style_context_remove_provider_for_display(&display, &provider);
        }
        let tokens = castmane_core::theme::get_theme(theme);
        let colors = format!(
            ".content {{ background: {canvas}; color: {text}; }}
             .content .card {{ background: {surface}; border-color: {border}; }}
             .content .page-title, .content .row-label, .content .cm-mark-time {{ color: {text}; }}
             .content .page-sub, .content .row-hint, .content .cm-status-label {{ color: {muted}; }}
             .content .cm-segmented {{ background: {sunken}; }}
             .content .cm-segmented button {{ color: {soft}; }}
             .content .cm-segmented button:checked {{ background: {ink}; color: {primary}; }}
             .content .cm-segmented button:checked label {{ color: {primary}; }}
             .content .cm-switch:checked slider {{ background: {ink}; }}
             .content .cm-record-button {{ background: {rec}; color: {primary}; }}
             .content .cm-record-button-recording {{ background: {ink}; }}
             .content .cm-record-button-paused {{ background: {paused}; }}
             .content entry, .content spinbutton, .content dropdown button {{
                background: {surface}; color: {text}; border-color: {border};
             }}",
            canvas = tokens["CANVAS"],
            text = tokens["TEXT_MAIN"],
            surface = tokens["SURFACE"],
            border = tokens["HAIRLINE"],
            muted = tokens["TEXT_MUTED"],
            sunken = tokens["SURFACE_SUNKEN"],
            soft = tokens["TEXT_SOFT"],
            ink = tokens["INK"],
            primary = tokens["PRIMARY_TEXT"],
            rec = tokens["REC"],
            paused = tokens["PAUSED"]
        );
        for (index, css) in [CSS.to_string(), colors].iter().enumerate() {
            let provider = gtk4::CssProvider::new();
            provider.load_from_string(css);
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + index as u32,
            );
            providers.push(provider);
        }
    });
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

fn build_sidebar(language: &str) -> (GtkBox, Vec<(&'static str, Button)>) {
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

    let mut navigation = Vec::new();
    for (name, key, enabled) in [
        ("studio", "tab_studio", true),
        ("capture", "tab_capture", true),
        ("audio", "tab_audio", true),
        ("region", "tab_region", true),
        ("output", "tab_output", true),
        ("settings", "tab_settings", true),
    ] {
        let item = nav_item(
            &castmane_core::i18n::get(key, language),
            name == "studio",
            enabled,
        );
        sidebar.append(&item);
        if enabled {
            navigation.push((name, item));
        }
    }
    (sidebar, navigation)
}

fn build_output_page(window: &ApplicationWindow, config: AppConfig) -> GtkBox {
    let language = config.settings()["language"]
        .as_str()
        .unwrap_or("en")
        .to_owned();
    let tr = |key: &str| castmane_core::i18n::get(key, &language);
    let page = GtkBox::new(Orientation::Vertical, 14);
    page.set_margin_top(22);
    page.set_margin_bottom(22);
    page.set_margin_start(26);
    page.set_margin_end(26);
    page.set_valign(gtk4::Align::Start);

    let title = Label::new(Some(&tr("tab_output")));
    title.add_css_class("page-title");
    title.set_halign(gtk4::Align::Start);
    page.append(&title);

    let sub = Label::new(Some(&tr("output_hint")));
    sub.add_css_class("page-sub");
    sub.set_halign(gtk4::Align::Start);
    page.append(&sub);

    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("card");

    // Output folder row: entry + browse button.
    let folder_label = Label::new(Some(&tr("label_output_folder")));
    folder_label.add_css_class("row-label");
    folder_label.set_halign(gtk4::Align::Start);
    card.append(&folder_label);

    let folder_row = GtkBox::new(Orientation::Horizontal, 8);
    let folder_entry = Entry::new();
    folder_entry.set_text(&config.output_dir.to_string_lossy());
    folder_entry.set_hexpand(true);
    folder_row.append(&folder_entry);

    let browse = Button::with_label(&tr("output_browse"));
    let dialog_title = tr("label_output_folder");
    let entry_for_dialog = folder_entry.clone();
    let window_for_dialog = window.clone();
    browse.connect_clicked(move |_| {
        let dialog = FileDialog::new();
        dialog.set_title(&dialog_title);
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

    let folder_hint = Label::new(Some(&tr("output_hint")));
    folder_hint.add_css_class("row-hint");
    folder_hint.set_halign(gtk4::Align::Start);
    card.append(&folder_hint);

    // Format row: MP4 | MKV segmented control.
    let format_label = Label::new(Some(&tr("label_format")));
    format_label.add_css_class("row-label");
    format_label.set_halign(gtk4::Align::Start);
    format_label.set_margin_top(6);
    card.append(&format_label);

    let format = SegmentedControl::new(&["MP4", "MKV"], usize::from(config.output_format == "mkv"));
    format.widget().set_halign(gtk4::Align::Start);
    card.append(format.widget());

    let format_hint = Label::new(Some(&tr("format_hint")));
    format_hint.add_css_class("row-hint");
    format_hint.set_halign(gtk4::Align::Start);
    card.append(&format_hint);

    // Filename prefix row.
    let prefix_label = Label::new(Some(&tr("label_prefix")));
    prefix_label.add_css_class("row-label");
    prefix_label.set_halign(gtk4::Align::Start);
    prefix_label.set_margin_top(6);
    card.append(&prefix_label);

    let prefix_entry = Entry::new();
    prefix_entry.set_text(&config.filename_prefix);
    prefix_entry.set_hexpand(true);
    card.append(&prefix_entry);

    let prefix_hint = Label::new(Some(&tr("prefix_hint")));
    prefix_hint.add_css_class("row-hint");
    prefix_hint.set_halign(gtk4::Align::Start);
    card.append(&prefix_hint);

    let countdown_label = Label::new(Some(&tr("label_countdown")));
    countdown_label.add_css_class("row-label");
    countdown_label.set_halign(gtk4::Align::Start);
    countdown_label.set_margin_top(6);
    card.append(&countdown_label);
    let countdown_choices = ["0", "3", "5", "10"];
    let countdown_current = config.settings()["countdown_s"].to_string();
    let countdown_idx = countdown_choices
        .iter()
        .position(|c| *c == countdown_current.as_str())
        .unwrap_or(0);
    let mut countdown_labels: Vec<String> = countdown_choices
        .iter()
        .map(|c| {
            if *c == "0" {
                tr("countdown_off")
            } else {
                c.to_string()
            }
        })
        .collect();
    let countdown = DropDown::from_strings(
        &countdown_labels
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    );
    countdown.set_selected(countdown_idx as u32);
    countdown.set_halign(gtk4::Align::Start);
    card.append(&countdown);
    let _ = &mut countdown_labels;

    let autostop_label = Label::new(Some(&tr("label_autostop")));
    autostop_label.add_css_class("row-label");
    autostop_label.set_halign(gtk4::Align::Start);
    autostop_label.set_margin_top(6);
    card.append(&autostop_label);
    let autostop = SpinButton::with_range(0.0, 180.0, 1.0);
    autostop.set_value(config.settings()["auto_stop_min"].as_f64().unwrap_or(0.0));
    autostop.set_halign(gtk4::Align::Start);
    card.append(&autostop);
    let autostop_hint = Label::new(Some(&tr("autostop_hint")));
    autostop_hint.add_css_class("row-hint");
    autostop_hint.set_halign(gtk4::Align::Start);
    card.append(&autostop_hint);

    page.append(&card);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let save = Button::with_label(&tr("settings_save"));
    let saved = tr("settings_saved");
    let failed = tr("settings_save_failed");
    let invalid = tr("label_output_folder");
    save.set_halign(gtk4::Align::Start);
    let feedback = Label::new(None);
    feedback.add_css_class("page-sub");
    actions.append(&save);
    actions.append(&feedback);
    page.append(&actions);
    let countdown_control = countdown.clone();
    let autostop_control = autostop.clone();
    save.connect_clicked(move |_| {
        let dir = folder_entry.text();
        if dir.trim().is_empty() {
            feedback.set_text(&invalid);
            return;
        }
        // Read the latest document so saving Output retains changes from other tabs.
        let mut updated = load_config();
        updated.output_dir = std::path::PathBuf::from(dir.as_str());
        updated.output_format = if format.selected_index() == 1 {
            "mkv"
        } else {
            "mp4"
        }
        .into();
        updated.filename_prefix = castmane_core::config::sanitize_prefix(&prefix_entry.text());
        let countdown_value = [0, 3, 5, 10][countdown_control.selected() as usize];
        let timing = serde_json::json!({
            "countdown_s": countdown_value,
            "auto_stop_min": autostop_control.value_as_int(),
        })
        .as_object()
        .unwrap()
        .clone();
        match AppConfig::settings_path() {
            Some(path) if updated.save(&path) && AppConfig::update(&path, timing) => {
                prefix_entry.set_text(&updated.filename_prefix);
                feedback.set_text(&saved);
            }
            _ => feedback.set_text(&failed),
        }
    });

    page
}

#[derive(Clone, Copy, PartialEq)]
enum StudioState {
    Idle,
    Countdown,
    Starting,
    Recording,
    Paused,
    Stopping,
}

#[derive(Default)]
struct Elapsed {
    total: Duration,
    since: Option<Instant>,
}

impl Elapsed {
    fn resume(&mut self) {
        if self.since.is_none() {
            self.since = Some(Instant::now());
        }
    }

    fn pause(&mut self) {
        if let Some(since) = self.since.take() {
            self.total += since.elapsed();
        }
    }

    fn seconds(&self) -> u64 {
        (self.total + self.since.map(|s| s.elapsed()).unwrap_or_default()).as_secs()
    }
}

fn format_elapsed(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

type DragStart = Rc<RefCell<Option<(f64, f64, i32, i32)>>>;

struct Studio {
    language: String,
    state: StudioState,
    recording: Option<recording::Recording>,
    screen_video: gtk4::Video,
    preview_placeholder: Label,
    preview_pending: Option<(std::path::PathBuf, Instant)>,
    preview_active: bool,
    preview_overlay: gtk4::Overlay,
    camera_box: GtkBox,
    camera_picture: Picture,
    camera_status: Label,
    camera_enabled: bool,
    camera_embed: bool,
    camera_device: String,
    preview_state: Rc<RefCell<PreviewState>>,
    camera_handle: Option<CameraPreview>,
    camera_last_frame: Option<std::path::PathBuf>,
    camera_started: Option<Instant>,
    screen_width: i64,
    screen_height: i64,
    replay_button: Button,
    replay_receiver: Option<std::sync::mpsc::Receiver<Result<std::path::PathBuf, String>>>,
    replay_tile_slot: GtkBox,
    countdown_remaining: i64,
    countdown_next: Option<Instant>,
    autostop_deadline: Option<Instant>,
    autostop_remaining: Duration,
    elapsed: Elapsed,
    record: RecordButton,
    pause: Button,
    status: StatusDot,
    timer: Label,
    message: Label,
    closing: bool,
}

impl Studio {
    fn render(&mut self) {
        let (button, label, dot, status) = match self.state {
            StudioState::Idle => (
                RecordButtonState::Idle,
                "rec_start",
                StatusDotState::Idle,
                "studio_idle",
            ),
            StudioState::Countdown => (
                RecordButtonState::Idle,
                "studio_cancel",
                StatusDotState::Countdown,
                "countdown_status",
            ),
            StudioState::Starting => (
                RecordButtonState::Idle,
                "studio_cancel",
                StatusDotState::Idle,
                "studio_starting",
            ),
            StudioState::Recording => (
                RecordButtonState::Recording,
                "rec_stop",
                StatusDotState::Recording,
                "pill_recording",
            ),
            StudioState::Paused => (
                RecordButtonState::Paused,
                "rec_stop",
                StatusDotState::Paused,
                "pill_paused",
            ),
            StudioState::Stopping => (
                RecordButtonState::Recording,
                "studio_stopping",
                StatusDotState::Idle,
                "studio_stopping",
            ),
        };
        self.record
            .set_state(button, &castmane_core::i18n::get(label, &self.language));
        self.record
            .widget()
            .set_sensitive(self.state != StudioState::Stopping);
        self.pause.set_sensitive(matches!(
            self.state,
            StudioState::Recording | StudioState::Paused
        ));
        self.pause.set_label(&castmane_core::i18n::get(
            if self.state == StudioState::Paused {
                "resume"
            } else {
                "pause"
            },
            &self.language,
        ));
        self.status
            .set_state(dot, &castmane_core::i18n::get(status, &self.language));
        if self.state == StudioState::Countdown {
            let text = castmane_core::i18n::get("countdown_status", &self.language)
                .replace("{n}", &self.countdown_remaining.to_string());
            self.status.set_state(StatusDotState::Countdown, &text);
            self.message.set_text(&text);
            self.timer
                .set_text(&format_elapsed(self.countdown_remaining.max(0) as u64));
        } else {
            self.timer.set_text(&format_elapsed(self.elapsed.seconds()));
        }
        self.preview_placeholder.set_visible(!self.preview_active);
        self.camera_box.set_visible(self.camera_enabled);
        self.replay_button
            .set_sensitive(self.replay_receiver.is_none());
    }

    pub(crate) fn save_replay(&mut self) {
        if self.replay_receiver.is_some() {
            return;
        }
        let config = load_config();
        let settings = config.settings();
        let tr = |key: &str| castmane_core::i18n::get(key, &self.language);
        if !settings["replay_enabled"].as_bool().unwrap_or(false) {
            self.message.set_text(&tr("replay_off"));
            return;
        }
        let seconds = settings["replay_seconds"].as_i64().unwrap_or(60);
        let segments = castmane_core::replay::select_segments_for_save(
            &castmane_core::replay::list_segments(&config.output_dir),
            seconds,
        );
        if segments.is_empty() {
            self.message.set_text(&tr("replay_empty"));
            return;
        }
        let dest = config.output_dir.join(format!(
            "{}_{}.{}",
            castmane_core::config::sanitize_prefix(&config.filename_prefix),
            recording::timestamp().unwrap_or_default(),
            config.output_format
        ));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(if castmane_core::replay::save_replay(&segments, &dest) {
                Ok(dest)
            } else {
                Err("concat failed".to_string())
            });
        });
        self.replay_receiver = Some(rx);
        self.message.set_text(&tr("finalizing"));
        self.render();
    }

    pub(crate) fn has_recording(&self) -> bool {
        self.recording.is_some()
    }

    pub(crate) fn set_message(&self, text: String) {
        self.message.set_text(&text);
    }

    fn stop_camera_preview(&mut self) {
        self.camera_handle = None;
        self.camera_picture
            .set_paintable(None::<&gtk4::gdk::Texture>);
        if let Some(prev) = self.camera_last_frame.take() {
            let _ = std::fs::remove_file(prev);
        }
        self.camera_started = None;
    }

    fn cancel_countdown(&mut self) {
        self.state = StudioState::Idle;
        self.countdown_remaining = 0;
        self.countdown_next = None;
        self.elapsed = Elapsed::default();
        self.message.set_text("");
        self.render();
    }

    fn begin_start(&mut self) {
        let settings = load_config().settings();
        let countdown = settings["countdown_s"].as_i64().unwrap_or(0);
        if countdown > 0 {
            self.elapsed = Elapsed::default();
            self.message.set_text("");
            self.countdown_remaining = countdown;
            self.countdown_next = Some(Instant::now() + Duration::from_secs(1));
            self.state = StudioState::Countdown;
            self.render();
        } else {
            self.start_recording_now();
        }
    }

    fn start_recording_now(&mut self) {
        if self.camera_enabled {
            if let Some(path) = AppConfig::settings_path() {
                let aspect = self.preview_state.borrow().aspect;
                let fields = serde_json::json!({"camera_aspect": aspect})
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                let _ = AppConfig::update(&path, fields);
            }
        }
        let config = load_config();
        if let Some(mb) = free_mb(&config.output_dir) {
            if mb < 100.0 {
                self.state = StudioState::Idle;
                self.message.set_text(
                    &castmane_core::i18n::get("disk_low", &self.language)
                        .replace("{mb:.0f}", &format!("{mb:.0}")),
                );
                self.render();
                return;
            }
        }
        let minutes = config.settings()["auto_stop_min"].as_i64().unwrap_or(0);
        self.autostop_remaining = if minutes > 0 {
            Duration::from_secs(minutes as u64 * 60)
        } else {
            Duration::ZERO
        };
        self.autostop_deadline = None;
        self.countdown_next = None;
        self.elapsed = Elapsed::default();
        self.message.set_text("");
        self.recording = Some(recording::Recording::start(
            config,
            self.screen_width,
            self.screen_height,
        ));
        self.state = StudioState::Starting;
        self.render();
    }

    fn stop(&mut self) {
        self.countdown_next = None;
        self.countdown_remaining = 0;
        self.autostop_deadline = None;
        self.autostop_remaining = Duration::ZERO;
        if let Some(recording) = &self.recording {
            let _ = recording.commands.send(recording::CommandMessage::Stop);
            self.elapsed.pause();
            self.state = StudioState::Stopping;
            self.render();
        }
    }
}

fn free_mb(path: &std::path::Path) -> Option<f64> {
    std::fs::create_dir_all(path).ok()?;
    let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let bytes = st.f_bavail.saturating_mul(st.f_frsize);
    Some(bytes as f64 / (1024.0 * 1024.0))
}

fn countdown_step(remaining: i64) -> i64 {
    remaining - 1
}

fn load_config() -> AppConfig {
    AppConfig::settings_path()
        .map(|path| AppConfig::load(&path))
        .unwrap_or_default()
}

fn layout_camera(state: &PreviewState, overlay: &gtk4::Overlay, cam: &GtkBox) {
    let w = overlay.width() as f64;
    let h = overlay.height() as f64;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let (x, y, cw, ch) = preview::rect_for(state, w, h);
    cam.set_size_request(cw as i32, ch as i32);
    cam.set_margin_start(x as i32);
    cam.set_margin_top(y as i32);
}

fn schedule_preview_persist(
    state: Rc<RefCell<PreviewState>>,
    slot: Rc<RefCell<Option<gtk4::glib::SourceId>>>,
) {
    if let Some(id) = slot.borrow_mut().take() {
        id.remove();
    }
    let slot2 = Rc::clone(&slot);
    let id = gtk4::glib::timeout_add_local(Duration::from_millis(400), move || {
        let snapshot = *state.borrow();
        preview::persist(&snapshot);
        *slot2.borrow_mut() = None;
        gtk4::glib::ControlFlow::Break
    });
    *slot.borrow_mut() = Some(id);
}

fn build_studio(
    window: &ApplicationWindow,
    language: &str,
    tray_available: Rc<std::cell::Cell<bool>>,
    quitting: Rc<std::cell::Cell<bool>>,
) -> (GtkBox, Rc<RefCell<Studio>>) {
    let page = GtkBox::new(Orientation::Vertical, 14);
    page.set_margin_top(22);
    page.set_margin_bottom(22);
    page.set_margin_start(26);
    page.set_margin_end(26);
    page.set_valign(gtk4::Align::Start);
    let title = Label::new(Some(&castmane_core::i18n::get("tab_studio", language)));
    title.add_css_class("page-title");
    title.set_halign(gtk4::Align::Start);
    page.append(&title);
    let init_settings = load_config().settings();
    let (screen_width, screen_height) = {
        let display = gtk4::prelude::WidgetExt::display(window);
        display
            .monitors()
            .item(0)
            .and_then(|o| o.downcast::<gtk4::gdk::Monitor>().ok())
            .map(|m| {
                let g = m.geometry();
                (i64::from(g.width()), i64::from(g.height()))
            })
            .unwrap_or((1920, 1080))
    };
    let preview_state = Rc::new(RefCell::new(PreviewState::from_settings(&init_settings)));
    let persist_slot: Rc<RefCell<Option<gtk4::glib::SourceId>>> = Rc::new(RefCell::new(None));

    // --- Preview card: growing recording file + draggable camera PiP ---
    let preview_card = GtkBox::new(Orientation::Vertical, 10);
    preview_card.add_css_class("card");
    let overlay = gtk4::Overlay::new();
    overlay.add_css_class("preview-stage");
    overlay.set_size_request(-1, 220);
    let screen_video = gtk4::Video::new();
    screen_video.set_hexpand(true);
    screen_video.set_vexpand(true);
    overlay.set_child(Some(&screen_video));
    let preview_placeholder = Label::new(Some(&castmane_core::i18n::get("stage_empty", language)));
    preview_placeholder.set_halign(gtk4::Align::Center);
    preview_placeholder.set_valign(gtk4::Align::Center);
    overlay.add_overlay(&preview_placeholder);

    let camera_picture = Picture::new();
    camera_picture.set_hexpand(true);
    camera_picture.set_vexpand(true);
    let camera_box = GtkBox::new(Orientation::Vertical, 0);
    camera_box.add_css_class("camera-pip");
    camera_box.append(&camera_picture);
    overlay.add_overlay(&camera_box);
    overlay.set_measure_overlay(&camera_box, true);
    overlay.set_clip_overlay(&camera_box, true);
    preview_card.append(&overlay);

    {
        let drag_state = Rc::clone(&preview_state);
        let drag_slot = Rc::clone(&persist_slot);
        let drag_cam = camera_box.clone();
        let drag_overlay = overlay.clone();
        let drag_start: DragStart = Rc::new(RefCell::new(None));
        let drag = gtk4::GestureDrag::new();
        let begin_data = Rc::clone(&drag_start);
        let begin_cam = drag_cam.clone();
        drag.connect_drag_begin(move |_, x, y| {
            *begin_data.borrow_mut() =
                Some((x, y, begin_cam.margin_start(), begin_cam.margin_top()));
        });
        let update_data = Rc::clone(&drag_start);
        let update_state = Rc::clone(&drag_state);
        let update_cam = drag_cam.clone();
        let update_overlay = drag_overlay.clone();
        drag.connect_drag_update(move |_, offset_x, offset_y| {
            let Some((_, _, margin_start, margin_top)) = *update_data.borrow() else {
                return;
            };
            let ow = update_overlay.width() as f64;
            let oh = update_overlay.height() as f64;
            let mut state = update_state.borrow_mut();
            let (_, _, cw, ch) = preview::rect_for(&state, ow, oh);
            let tx = (f64::from(margin_start) + offset_x).clamp(0.0, (ow - cw).max(0.0));
            let ty = (f64::from(margin_top) + offset_y).clamp(0.0, (oh - ch).max(0.0));
            let (px, py) = castmane_core::camera::position_from_rect(ow, oh, tx, ty, cw, ch);
            state.pos_x = px;
            state.pos_y = py;
            layout_camera(&state, &update_overlay, &update_cam);
        });
        let end_state = Rc::clone(&drag_state);
        drag.connect_drag_end(move |_, _, _| {
            let snapshot = *end_state.borrow();
            preview::persist(&snapshot);
        });
        let _ = drag_slot;
        camera_box.add_controller(drag);
    }
    {
        let click_state = Rc::clone(&preview_state);
        let click_cam = camera_box.clone();
        let click_overlay = overlay.clone();
        let click = gtk4::GestureClick::new();
        click.set_button(1);
        click.connect_released(move |_, n_press, _, _| {
            if n_press == 2 {
                let mut state = click_state.borrow_mut();
                state.reset();
                layout_camera(&state, &click_overlay, &click_cam);
                preview::persist(&state);
            }
        });
        camera_box.add_controller(click);
    }
    {
        let scroll_state = Rc::clone(&preview_state);
        let scroll_slot = Rc::clone(&persist_slot);
        let scroll_cam = camera_box.clone();
        let scroll_overlay = overlay.clone();
        let scroll = gtk4::EventControllerScroll::new(
            gtk4::EventControllerScrollFlags::VERTICAL
                | gtk4::EventControllerScrollFlags::HORIZONTAL,
        );
        scroll.connect_scroll(move |_, _, delta_y| {
            if delta_y != 0.0 {
                let mut state = scroll_state.borrow_mut();
                preview::zoom_around_center(
                    &mut state,
                    scroll_overlay.width() as f64,
                    scroll_overlay.height() as f64,
                    -delta_y.signum(),
                );
                layout_camera(&state, &scroll_overlay, &scroll_cam);
            }
            schedule_preview_persist(Rc::clone(&scroll_state), Rc::clone(&scroll_slot));
            gtk4::glib::Propagation::Stop
        });
        camera_box.add_controller(scroll);
    }

    let preview_controls = GtkBox::new(Orientation::Horizontal, 8);
    let size_label = Label::new(Some(&castmane_core::i18n::get(
        "label_camera_size",
        language,
    )));
    size_label.add_css_class("row-label");
    preview_controls.append(&size_label);
    let init_scale = preview_state.borrow().scale;
    let size_scale = Scale::with_range(
        Orientation::Horizontal,
        castmane_core::camera::CAMERA_SCALE_MIN * 100.0,
        castmane_core::camera::CAMERA_SCALE_MAX * 100.0,
        1.0,
    );
    size_scale.set_draw_value(false);
    size_scale.set_value(init_scale * 100.0);
    size_scale.set_width_request(108);
    let size_value = Label::new(Some(&format!("{}%", (init_scale * 100.0).round() as i64)));
    size_value.add_css_class("row-hint");
    preview_controls.append(&size_scale);
    preview_controls.append(&size_value);
    for (key, corner_x, corner_y) in [
        ("camera_pos_tl", 0.0, 0.0),
        ("camera_pos_tr", 1.0, 0.0),
        ("camera_pos_bl", 0.0, 1.0),
        ("camera_pos_br", 1.0, 1.0),
    ] {
        let b = Button::with_label(&castmane_core::i18n::get(key, language));
        b.add_css_class("corner-btn");
        let st = Rc::clone(&preview_state);
        let cam = camera_box.clone();
        let ov = overlay.clone();
        b.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            state.pos_x = corner_x;
            state.pos_y = corner_y;
            layout_camera(&state, &ov, &cam);
            preview::persist(&state);
        });
        preview_controls.append(&b);
    }
    preview_card.append(&preview_controls);
    {
        let st = Rc::clone(&preview_state);
        let slot = Rc::clone(&persist_slot);
        let cam = camera_box.clone();
        let ov = overlay.clone();
        let value_label = size_value.clone();
        size_scale.connect_value_changed(move |scale| {
            let mut state = st.borrow_mut();
            state.scale = castmane_core::camera::clamp_camera_scale(scale.value() / 100.0);
            value_label.set_text(&format!("{}%", scale.value().round() as i64));
            layout_camera(&state, &ov, &cam);
            schedule_preview_persist(Rc::clone(&st), Rc::clone(&slot));
        });
    }
    let drag_hint = Label::new(Some(&castmane_core::i18n::get(
        "preview_drag_hint",
        language,
    )));
    drag_hint.add_css_class("row-hint");
    drag_hint.set_wrap(true);
    drag_hint.set_halign(gtk4::Align::Start);
    preview_card.append(&drag_hint);
    page.append(&preview_card);

    let card = GtkBox::new(Orientation::Vertical, 14);
    card.add_css_class("card");
    let record = RecordButton::new(RecordButtonState::Idle, "Record");
    let pause = Button::with_label("Pause");
    let status = StatusDot::new(StatusDotState::Idle, "Idle");
    let timer = Label::new(Some("00:00:00"));
    timer.add_css_class("page-title");
    timer.set_halign(gtk4::Align::Start);
    card.append(&timer);
    card.append(status.widget());
    let controls = GtkBox::new(Orientation::Horizontal, 8);
    controls.append(record.widget());
    controls.append(&pause);
    card.append(&controls);
    let message = Label::new(None);
    message.add_css_class("row-hint");
    message.set_halign(gtk4::Align::Start);
    message.set_wrap(true);
    card.append(&message);
    page.append(&card);

    // --- Camera card ---
    let cam_card = GtkBox::new(Orientation::Vertical, 12);
    cam_card.add_css_class("card");
    let cam_enabled0 = init_settings["camera_enabled"].as_bool().unwrap_or(false);
    let cam_embed0 = init_settings["camera_embed"].as_bool().unwrap_or(true);
    let cam_device0 = init_settings["camera_device"]
        .as_str()
        .unwrap_or("auto")
        .to_string();
    let cam_heading = Label::new(Some(&castmane_core::i18n::get("card_camera", language)));
    cam_heading.add_css_class("row-label");
    cam_heading.set_halign(gtk4::Align::Start);
    cam_card.append(&cam_heading);

    let cam_row = GtkBox::new(Orientation::Horizontal, 8);
    let cam_on = Label::new(Some(&castmane_core::i18n::get("label_camera_on", language)));
    cam_on.set_hexpand(true);
    cam_on.set_halign(gtk4::Align::Start);
    cam_on.add_css_class("row-label");
    let camera_switch = Switch::new(cam_enabled0);
    cam_row.append(&cam_on);
    cam_row.append(camera_switch.widget());
    cam_card.append(&cam_row);

    let dev_row = GtkBox::new(Orientation::Horizontal, 8);
    let dev_label = Label::new(Some(&castmane_core::i18n::get(
        "label_camera_device",
        language,
    )));
    dev_label.set_hexpand(true);
    dev_label.set_halign(gtk4::Align::Start);
    dev_label.add_css_class("row-label");
    let mut device_items: Vec<String> = vec!["auto".to_string()];
    device_items.extend(castmane_core::camera::list_devices());
    let device_selected = device_items
        .iter()
        .position(|d| *d == cam_device0)
        .unwrap_or(0) as u32;
    let device_dropdown =
        DropDown::from_strings(&device_items.iter().map(String::as_str).collect::<Vec<_>>());
    device_dropdown.set_selected(device_selected);
    dev_row.append(&dev_label);
    dev_row.append(&device_dropdown);
    cam_card.append(&dev_row);

    let embed_row = GtkBox::new(Orientation::Horizontal, 8);
    let embed_label = Label::new(Some(&castmane_core::i18n::get(
        "label_camera_embed",
        language,
    )));
    embed_label.set_hexpand(true);
    embed_label.set_halign(gtk4::Align::Start);
    embed_label.add_css_class("row-label");
    let embed_switch = Switch::new(cam_embed0);
    embed_row.append(&embed_label);
    embed_row.append(embed_switch.widget());
    cam_card.append(&embed_row);

    let camera_status = Label::new(Some(&if cam_enabled0 {
        match castmane_core::camera::resolve_camera_device(&cam_device0).is_empty() {
            true => castmane_core::i18n::get("camera_none", language),
            false => castmane_core::camera::resolve_camera_device(&cam_device0),
        }
    } else {
        castmane_core::i18n::get("camera_preview_off", language)
    }));
    camera_status.add_css_class("row-hint");
    camera_status.set_halign(gtk4::Align::Start);
    cam_card.append(&camera_status);
    let cam_hint = Label::new(Some(&castmane_core::i18n::get("camera_hint", language)));
    cam_hint.add_css_class("row-hint");
    cam_hint.set_wrap(true);
    cam_hint.set_halign(gtk4::Align::Start);
    cam_card.append(&cam_hint);
    page.append(&cam_card);

    // --- Replay card ---
    let replay_card = GtkBox::new(Orientation::Vertical, 12);
    replay_card.add_css_class("card");
    let replay_heading = Label::new(Some(&castmane_core::i18n::get("label_replay", language)));
    replay_heading.add_css_class("row-label");
    replay_heading.set_halign(gtk4::Align::Start);
    replay_card.append(&replay_heading);
    let replay_row = GtkBox::new(Orientation::Horizontal, 8);
    let replay_on_label = Label::new(Some(&castmane_core::i18n::get("label_replay", language)));
    replay_on_label.set_hexpand(true);
    replay_on_label.set_halign(gtk4::Align::Start);
    replay_on_label.add_css_class("row-label");
    let replay_switch = Switch::new(init_settings["replay_enabled"].as_bool().unwrap_or(false));
    replay_row.append(&replay_on_label);
    replay_row.append(replay_switch.widget());
    replay_card.append(&replay_row);
    let seconds_row = GtkBox::new(Orientation::Horizontal, 8);
    let seconds_label = Label::new(Some(&castmane_core::i18n::get("replay_seconds", language)));
    seconds_label.set_hexpand(true);
    seconds_label.set_halign(gtk4::Align::Start);
    seconds_label.add_css_class("row-label");
    let replay_seconds_spin = SpinButton::with_range(10.0, 600.0, 10.0);
    replay_seconds_spin.set_value(init_settings["replay_seconds"].as_f64().unwrap_or(60.0));
    seconds_row.append(&seconds_label);
    seconds_row.append(&replay_seconds_spin);
    replay_card.append(&seconds_row);
    let replay_button = Button::with_label(&castmane_core::i18n::get("replay_save", language));
    replay_button.set_halign(gtk4::Align::Start);
    replay_card.append(&replay_button);
    let replay_tile_slot = GtkBox::new(Orientation::Horizontal, 8);
    replay_card.append(&replay_tile_slot);
    let replay_hint = Label::new(Some(&castmane_core::i18n::get("replay_hint", language)));
    replay_hint.add_css_class("row-hint");
    replay_hint.set_wrap(true);
    replay_hint.set_halign(gtk4::Align::Start);
    replay_card.append(&replay_hint);
    page.append(&replay_card);

    let studio = Rc::new(RefCell::new(Studio {
        language: language.into(),
        state: StudioState::Idle,
        recording: None,
        countdown_remaining: 0,
        countdown_next: None,
        autostop_deadline: None,
        autostop_remaining: Duration::ZERO,
        elapsed: Elapsed::default(),
        record,
        pause: pause.clone(),
        status,
        timer,
        message,
        closing: false,
        screen_video,
        preview_placeholder,
        preview_pending: None,
        preview_active: false,
        preview_overlay: overlay.clone(),
        camera_box,
        camera_picture,
        camera_status,
        camera_enabled: cam_enabled0,
        camera_embed: cam_embed0,
        camera_device: cam_device0,
        preview_state,
        camera_handle: None,
        camera_last_frame: None,
        camera_started: None,
        screen_width,
        screen_height,
        replay_button: replay_button.clone(),
        replay_receiver: None,
        replay_tile_slot,
    }));
    studio.borrow_mut().render();
    let record_widget = studio.borrow().record.widget().clone();
    let record_studio = Rc::clone(&studio);
    record_widget.connect_clicked(move |_| {
        let mut studio = record_studio.borrow_mut();
        match studio.state {
            StudioState::Idle => studio.begin_start(),
            StudioState::Countdown => studio.cancel_countdown(),
            StudioState::Starting | StudioState::Recording | StudioState::Paused => studio.stop(),
            StudioState::Stopping => {}
        }
    });
    let pause_studio = Rc::clone(&studio);
    pause.connect_clicked(move |_| {
        let studio = pause_studio.borrow();
        if let Some(recording) = &studio.recording {
            let command = match studio.state {
                StudioState::Recording => Some(recording::CommandMessage::Pause),
                StudioState::Paused => Some(recording::CommandMessage::Resume),
                _ => None,
            };
            if let Some(command) = command {
                let _ = recording.commands.send(command);
            }
        }
    });
    {
        let cam_studio = Rc::clone(&studio);
        camera_switch.widget().connect_state_set(move |_, active| {
            if let Some(path) = AppConfig::settings_path() {
                let fields = serde_json::json!({"camera_enabled": active})
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                let _ = AppConfig::update(&path, fields);
            }
            let mut studio = cam_studio.borrow_mut();
            studio.camera_enabled = active;
            studio.stop_camera_preview();
            gtk4::glib::Propagation::Proceed
        });
    }
    {
        let embed_studio = Rc::clone(&studio);
        embed_switch.widget().connect_state_set(move |_, active| {
            if let Some(path) = AppConfig::settings_path() {
                let fields = serde_json::json!({"camera_embed": active})
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                let _ = AppConfig::update(&path, fields);
            }
            embed_studio.borrow_mut().camera_embed = active;
            gtk4::glib::Propagation::Proceed
        });
    }
    {
        let dev_studio = Rc::clone(&studio);
        let items = device_items.clone();
        device_dropdown.connect_selected_notify(move |dropdown| {
            let value = items
                .get(dropdown.selected() as usize)
                .cloned()
                .unwrap_or_else(|| "auto".to_string());
            if let Some(path) = AppConfig::settings_path() {
                let fields = serde_json::json!({"camera_device": value})
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                let _ = AppConfig::update(&path, fields);
            }
            let mut studio = dev_studio.borrow_mut();
            studio.camera_device = value;
            studio.stop_camera_preview();
        });
    }
    {
        let replay_studio = Rc::clone(&studio);
        replay_switch.widget().connect_state_set(move |_, active| {
            if let Some(path) = AppConfig::settings_path() {
                let fields = serde_json::json!({"replay_enabled": active})
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                let _ = AppConfig::update(&path, fields);
            }
            let _ = &replay_studio;
            gtk4::glib::Propagation::Proceed
        });
        replay_seconds_spin.connect_value_changed(move |spin| {
            if let Some(path) = AppConfig::settings_path() {
                let fields = serde_json::json!({"replay_seconds": spin.value_as_int()})
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                let _ = AppConfig::update(&path, fields);
            }
        });
        let save_studio = Rc::clone(&studio);
        replay_button.connect_clicked(move |_| {
            save_studio.borrow_mut().save_replay();
        });
    }
    let close_studio = Rc::clone(&studio);
    window.connect_close_request(move |window| {
        let mut studio = close_studio.borrow_mut();
        if studio.recording.is_some() && tray_available.get() && !quitting.get() {
            window.set_visible(false);
            return gtk4::glib::Propagation::Stop;
        }
        if studio.recording.is_some() {
            studio.closing = true;
            if studio.state != StudioState::Stopping {
                studio.stop();
            }
            gtk4::glib::Propagation::Stop
        } else {
            gtk4::glib::Propagation::Proceed
        }
    });
    let studio_handle = Rc::clone(&studio);
    let window = window.downgrade();
    gtk4::glib::timeout_add_local(Duration::from_millis(100), move || {
        let Some(window) = window.upgrade() else {
            return gtk4::glib::ControlFlow::Break;
        };
        let mut studio = studio.borrow_mut();
        if studio.state == StudioState::Countdown {
            let now = Instant::now();
            while studio.state == StudioState::Countdown
                && studio.countdown_next.is_some_and(|next| now >= next)
            {
                studio.countdown_remaining = countdown_step(studio.countdown_remaining);
                if studio.countdown_remaining <= 0 {
                    studio.countdown_remaining = 0;
                    studio.countdown_next = None;
                    studio.start_recording_now();
                } else if let Some(next) = studio.countdown_next {
                    studio.countdown_next = Some(next + Duration::from_secs(1));
                }
            }
        }
        if studio.state == StudioState::Recording {
            if studio.autostop_deadline.is_none() && studio.autostop_remaining > Duration::ZERO {
                studio.autostop_deadline = Some(Instant::now() + studio.autostop_remaining);
            }
            if studio
                .autostop_deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                studio.stop();
            }
        }
        {
            let state = studio.preview_state.borrow();
            layout_camera(
                &state,
                &studio.preview_overlay.clone(),
                &studio.camera_box.clone(),
            );
        }
        if let Some((path, due)) = studio.preview_pending.clone() {
            if Instant::now() >= due {
                studio.screen_video.set_filename(Some(&path));
                if let Some(stream) = studio.screen_video.media_stream() {
                    stream.set_muted(true);
                }
                studio.screen_video.set_loop(true);
                studio.screen_video.set_autoplay(true);
                studio.preview_active = true;
                studio.preview_pending = None;
            }
        }
        {
            let want_camera = studio.camera_enabled
                && !(studio.camera_embed
                    && matches!(
                        studio.state,
                        StudioState::Starting
                            | StudioState::Recording
                            | StudioState::Paused
                            | StudioState::Stopping
                    ));
            if want_camera && studio.camera_handle.is_none() {
                let dev =
                    castmane_core::camera::resolve_camera_device(&studio.camera_device.clone());
                if dev.is_empty() {
                    studio.camera_status.set_text(&castmane_core::i18n::get(
                        "camera_none",
                        &studio.language.clone(),
                    ));
                } else {
                    studio.camera_handle = CameraPreview::start(&dev);
                    studio.camera_started = Some(Instant::now());
                    studio.camera_status.set_text(&dev);
                }
            }
            if !want_camera && studio.camera_handle.is_some() {
                studio.stop_camera_preview();
                if !studio.camera_enabled {
                    studio.camera_status.set_text(&castmane_core::i18n::get(
                        "camera_preview_off",
                        &studio.language.clone(),
                    ));
                }
            }
            let frame = studio.camera_handle.as_ref().and_then(|h| h.latest_frame());
            if let Some(frame) = frame {
                if studio.camera_last_frame.as_deref() != Some(frame.as_path()) {
                    if let Ok(texture) = gtk4::gdk::Texture::from_filename(&frame) {
                        if let Some((fw, fh)) = std::fs::read(&frame)
                            .ok()
                            .and_then(|b| preview::jpeg_size(&b))
                        {
                            if fh > 0 {
                                studio.preview_state.borrow_mut().aspect = fw as f64 / fh as f64;
                            }
                        }
                        studio.camera_picture.set_paintable(Some(&texture));
                        if let Some(prev) = studio.camera_last_frame.take() {
                            let _ = std::fs::remove_file(prev);
                        }
                        studio.camera_last_frame = Some(frame);
                    }
                }
            } else if studio.camera_handle.is_some()
                && studio.camera_last_frame.is_none()
                && studio
                    .camera_started
                    .is_some_and(|t| t.elapsed() > Duration::from_secs(3))
            {
                studio.camera_status.set_text(&castmane_core::i18n::get(
                    "camera_unavailable",
                    &studio.language.clone(),
                ));
            }
        }
        let events: Vec<_> = studio
            .recording
            .as_ref()
            .map(|r| r.events.try_iter().collect())
            .unwrap_or_default();
        for event in events {
            match event {
                recording::Event::Started(path) if studio.state == StudioState::Starting => {
                    studio.state = StudioState::Recording;
                    studio.elapsed.resume();
                    studio.preview_pending =
                        Some((path, Instant::now() + Duration::from_millis(1500)));
                }
                recording::Event::Paused if studio.state == StudioState::Recording => {
                    studio.elapsed.pause();
                    if let Some(deadline) = studio.autostop_deadline.take() {
                        studio.autostop_remaining =
                            deadline.saturating_duration_since(Instant::now());
                    }
                    studio.state = StudioState::Paused;
                }
                recording::Event::Resumed if studio.state == StudioState::Paused => {
                    studio.elapsed.resume();
                    if studio.autostop_remaining > Duration::ZERO {
                        studio.autostop_deadline = Some(Instant::now() + studio.autostop_remaining);
                    }
                    studio.state = StudioState::Recording;
                }
                recording::Event::Finished(result) => {
                    studio.preview_pending = None;
                    studio.preview_active = false;
                    studio.screen_video.set_filename(None::<&std::path::Path>);
                    studio.elapsed.pause();
                    studio.autostop_deadline = None;
                    studio.autostop_remaining = Duration::ZERO;
                    studio.recording = None;
                    studio.state = StudioState::Idle;
                    studio.message.set_text(&match result {
                        Ok(path) => format!("Saved: {}", path.display()),
                        Err(error) => error,
                    });
                }
                _ => {}
            }
        }
        if let Some(rx) = studio.replay_receiver.take() {
            match rx.try_recv() {
                Ok(Ok(path)) => {
                    let slot = studio.replay_tile_slot.clone();
                    while let Some(child) = slot.first_child() {
                        slot.remove(&child);
                    }
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let stamp = recording::timestamp().unwrap_or_default();
                    let tile = MarkTile::new(&name, stamp.get(11..19).unwrap_or(""));
                    tile.set_selected(true);
                    slot.append(tile.widget());
                    studio.message.set_text(
                        &castmane_core::i18n::get("replay_saved", &studio.language.clone())
                            .replace("{out}", &name),
                    );
                }
                Ok(Err(error)) => {
                    studio.message.set_text(
                        &castmane_core::i18n::get("error_prefix", &studio.language.clone())
                            .replace("{err}", &error),
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    studio.replay_receiver = Some(rx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        studio.render();
        let close = studio.closing && studio.recording.is_none();
        drop(studio);
        if close {
            window.close();
            gtk4::glib::ControlFlow::Break
        } else {
            gtk4::glib::ControlFlow::Continue
        }
    });
    (page, studio_handle)
}

fn build_ui(app: &Application) {
    let config = load_config();
    let theme = config.ui_theme();
    load_css(&theme);
    let window = ApplicationWindow::builder()
        .application(app)
        .title("CastMane")
        .default_width(820)
        .default_height(540)
        .build();

    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("content");
    let language = config.settings()["language"]
        .as_str()
        .unwrap_or("en")
        .to_owned();
    let (sidebar, navigation) = build_sidebar(&language);
    root.append(&sidebar);

    let scrolled = ScrolledWindow::new();
    scrolled.set_hexpand(true);
    let stack = gtk4::Stack::new();
    let tray_available = Rc::new(std::cell::Cell::new(false));
    let quitting = Rc::new(std::cell::Cell::new(false));
    let (studio_page, studio) = build_studio(
        &window,
        &language,
        Rc::clone(&tray_available),
        Rc::clone(&quitting),
    );
    shortcuts::attach(&window, Rc::clone(&studio));
    recovery::schedule(
        &window,
        Rc::clone(&studio),
        language.clone(),
        config.output_dir.clone(),
    );
    let mut tray = tray::Tray::start(&language);
    let tray_window = window.downgrade();
    let tray_studio = Rc::clone(&studio);
    gtk4::glib::timeout_add_local(Duration::from_millis(100), move || {
        let Some(window) = tray_window.upgrade() else {
            return gtk4::glib::ControlFlow::Break;
        };
        let _connection_is_alive = tray.connection.is_some();
        for event in tray.events.try_iter() {
            match event {
                tray::Event::Ready(connection) => {
                    tray.connection = Some(connection);
                    tray_available.set(true);
                }
                tray::Event::Show => window.present(),
                tray::Event::ToggleVisibility => {
                    if window.is_visible() {
                        window.set_visible(false);
                    } else {
                        window.present();
                    }
                }
                tray::Event::Record => {
                    if tray_studio.borrow().state == StudioState::Idle {
                        let button = tray_studio.borrow().record.widget().clone();
                        button.emit_clicked();
                    }
                }
                tray::Event::Stop => {
                    if matches!(
                        tray_studio.borrow().state,
                        StudioState::Recording | StudioState::Paused | StudioState::Starting
                    ) {
                        let button = tray_studio.borrow().record.widget().clone();
                        button.emit_clicked();
                    }
                }
                tray::Event::Folder => shortcuts::open_folder(),
                tray::Event::Quit => {
                    quitting.set(true);
                    window.close();
                }
            }
        }
        gtk4::glib::ControlFlow::Continue
    });
    stack.add_named(&studio_page, Some("studio"));
    stack.add_named(&capture_page::build(&language), Some("capture"));
    stack.add_named(&audio_page::build(&language), Some("audio"));
    stack.add_named(&region_page::build(&language), Some("region"));
    stack.add_named(&build_output_page(&window, config), Some("output"));
    let settings_window = window.downgrade();
    let old_language = language.clone();
    let settings = settings_page::build(&language, &theme, move |new_language, theme| {
        load_css(&theme);
        if new_language == old_language {
            return;
        }
        let window = settings_window.clone();
        let studio = Rc::clone(&studio);
        gtk4::glib::timeout_add_local(Duration::from_millis(200), move || {
            let Some(window) = window.upgrade() else {
                return gtk4::glib::ControlFlow::Break;
            };
            if studio.borrow().recording.is_some() {
                return gtk4::glib::ControlFlow::Continue;
            }
            if let Some(app) = window.application() {
                build_ui(&app);
                window.close();
            }
            gtk4::glib::ControlFlow::Break
        });
    });
    stack.add_named(&settings, Some("settings"));
    let initial_page = INITIAL_PAGE.get().copied().unwrap_or("studio");
    stack.set_visible_child_name(initial_page);
    scrolled.set_child(Some(&stack));
    for (name, button) in &navigation {
        let name = *name;
        let stack = stack.clone();
        let buttons: Vec<_> = navigation.iter().map(|(_, b)| b.clone()).collect();
        button.connect_clicked(move |active| {
            stack.set_visible_child_name(name);
            for button in &buttons {
                button.remove_css_class("active");
            }
            active.add_css_class("active");
        });
    }
    for (name, button) in &navigation {
        if *name == initial_page {
            button.add_css_class("active");
        } else {
            button.remove_css_class("active");
        }
    }
    root.append(&scrolled);

    window.set_child(Some(&root));
    window.present();
}

static INITIAL_PAGE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

const PAGES: [&str; 6] = ["studio", "capture", "audio", "region", "output", "settings"];

/// Parse `--page <name>` / `--page=<name>`; unknown pages are ignored.
fn initial_page_from(args: &[String]) -> Option<&'static str> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let value = if arg == "--page" {
            iter.next()?
        } else if let Some(v) = arg.strip_prefix("--page=") {
            v
        } else {
            continue;
        };
        if let Some(page) = PAGES.iter().find(|p| **p == value) {
            return Some(page);
        }
    }
    None
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("castmane-ui {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "CastMane UI (Phase 3 pilot)\n\nUsage: castmane-ui [--version] [--page <{}>]\n",
            PAGES.join("|")
        );
        return;
    }

    if let Some(page) = initial_page_from(&args) {
        let _ = INITIAL_PAGE.set(page);
    }
    let app = Application::new(Some(APP_ID), Default::default());
    app.connect_activate(build_ui);
    app.run_with_args(&[] as &[&str]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_page_parses_both_spellings() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            initial_page_from(&args(&["castmane-ui", "--page", "audio"])),
            Some("audio")
        );
        assert_eq!(
            initial_page_from(&args(&["castmane-ui", "--page=settings"])),
            Some("settings")
        );
        assert_eq!(
            initial_page_from(&args(&["castmane-ui", "--page", "bogus"])),
            None
        );
        assert_eq!(initial_page_from(&args(&["castmane-ui"])), None);
    }

    #[test]
    fn elapsed_freezes_while_paused() {
        let mut elapsed = Elapsed::default();
        elapsed.resume();
        std::thread::sleep(Duration::from_millis(20));
        elapsed.pause();
        let frozen = elapsed.total;
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(elapsed.total, frozen);
        assert!(elapsed.since.is_none());
        elapsed.resume();
        assert!(elapsed.since.is_some());
    }

    #[test]
    fn countdown_step_decrements_to_zero() {
        assert_eq!(countdown_step(3), 2);
        assert_eq!(countdown_step(1), 0);
        assert!(countdown_step(0) <= 0);
    }

    #[test]
    fn elapsed_formats_hours_without_wrapping() {
        assert_eq!(format_elapsed(0), "00:00:00");
        assert_eq!(format_elapsed(3661), "01:01:01");
        assert_eq!(format_elapsed(360000), "100:00:00");
    }
}
