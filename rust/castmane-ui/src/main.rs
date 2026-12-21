//! CastMane GTK4 UI — Phase 3, item 1: toolkit skeleton only.
//!
//! GTK4-rs was chosen for the UI port (see
//! `docs/RUST_MIGRATION_ROADMAP.md`): native Wayland support and a
//! natural fit alongside the existing GStreamer/FFmpeg subprocesses.
//! This binary proves the toolkit builds and opens a window; tabs and
//! widgets arrive per the roadmap's itemised Phase 3 plan (pilot tab
//! first, Python UI untouched until parity).

use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Label};

const APP_ID: &str = "com.github.akamusti.CastMane";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("castmane-ui {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("CastMane UI (Phase 3 pilot skeleton)\n\nUsage: castmane-ui [--version]\n");
        return;
    }

    let app = Application::new(Some(APP_ID), Default::default());
    app.connect_activate(|app| {
        let window = ApplicationWindow::builder()
            .application(app)
            .title("CastMane")
            .default_width(720)
            .default_height(480)
            .build();
        let label = Label::new(Some(
            "CastMane — Rust UI pilot yakında burada.\n(Phase 3, madde 1: toolkit iskeleti)",
        ));
        window.set_child(Some(&label));
        window.present();
    });
    app.run_with_args(&[] as &[&str]);
}
