//! Interrupted-recording recovery dialog (port of the Python
//! `_maybe_offer_recovery` flow in `src/castmane/app.py`).
//!
//! On startup, leftover `.part` files in the output folder are
//! offered for restore/discard/later. Restore promotes each part via
//! the crash-safe `recover_part` (empty files are never promoted and
//! never auto-deleted); discard only happens on an explicit click.

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation, Window};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

pub fn enabled() -> bool {
    // Python checks os.environ.get("CASTMANE_NO_RECOVERY") truthiness.
    std::env::var_os("CASTMANE_NO_RECOVERY").is_none_or(|v| v.is_empty())
}

pub fn restore_parts(parts: &[PathBuf]) -> Vec<String> {
    let mut names = Vec::new();
    for part in parts {
        if let Ok(Some(done)) = castmane_core::recover_part(part) {
            if let Some(name) = done.file_name() {
                names.push(name.to_string_lossy().into_owned());
            }
        }
    }
    names
}

pub fn discard_parts(parts: &[PathBuf]) -> usize {
    let mut count = 0;
    for part in parts {
        match std::fs::remove_file(part) {
            Ok(()) => count += 1,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => count += 1,
            Err(_) => {}
        }
    }
    count
}

pub fn schedule(
    window: &gtk4::ApplicationWindow,
    studio: Rc<RefCell<crate::Studio>>,
    language: String,
    output_dir: PathBuf,
) {
    let window = window.downgrade();
    gtk4::glib::idle_add_local_once(move || {
        let Some(window) = window.upgrade() else {
            return;
        };
        if !enabled() || studio.borrow().has_recording() {
            return;
        }
        let parts = castmane_core::find_stale_parts(&output_dir);
        if !parts.is_empty() {
            show(&window, studio, &language, parts);
        }
    });
}

fn show(
    window: &gtk4::ApplicationWindow,
    studio: Rc<RefCell<crate::Studio>>,
    language: &str,
    parts: Vec<PathBuf>,
) {
    let tr = |key: &str| castmane_core::i18n::get(key, language);
    let dialog = Window::builder()
        .title(tr("recovery_title"))
        .modal(true)
        .transient_for(window)
        .destroy_with_parent(true)
        .default_width(420)
        .build();

    let content = GtkBox::new(Orientation::Vertical, 12);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(20);
    content.set_margin_end(20);

    let text = Label::new(Some(
        &tr("recovery_text").replace("{n}", &parts.len().to_string()),
    ));
    text.set_wrap(true);
    text.set_halign(gtk4::Align::Start);
    content.append(&text);

    let list: Vec<String> = part_names(&parts).into_iter().take(8).collect();
    let names = Label::new(Some(&list.join("\n")));
    names.add_css_class("row-hint");
    names.set_halign(gtk4::Align::Start);
    content.append(&names);

    let actions = GtkBox::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let later = Button::with_label(&tr("recovery_later"));
    let discard = Button::with_label(&tr("recovery_discard"));
    let restore = Button::with_label(&tr("recovery_restore"));
    actions.append(&later);
    actions.append(&discard);
    actions.append(&restore);
    content.append(&actions);

    dialog.set_child(Some(&content));

    let dialog_later = dialog.clone();
    later.connect_clicked(move |_| dialog_later.close());

    let parts_restore = parts.clone();
    let studio_restore = Rc::clone(&studio);
    let dialog_restore = dialog.clone();
    let restored_text = tr("recovery_restored");
    let failed_text = tr("recovery_failed");
    restore.connect_clicked(move |_| {
        let names = restore_parts(&parts_restore);
        let message = if names.is_empty() {
            failed_text.replace(
                "{names}",
                &parts_restore
                    .iter()
                    .filter_map(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        } else {
            restored_text.replace("{names}", &names.join(", "))
        };
        studio_restore.borrow_mut().set_message(message);
        dialog_restore.close();
    });

    let parts_discard = parts.clone();
    let studio_discard = Rc::clone(&studio);
    let dialog_discard = dialog.clone();
    let deleted_text = tr("recovery_deleted");
    discard.connect_clicked(move |_| {
        let count = discard_parts(&parts_discard);
        studio_discard
            .borrow_mut()
            .set_message(deleted_text.replace("{n}", &count.to_string()));
        dialog_discard.close();
    });

    dialog.present();
}

pub fn part_names(parts: &[PathBuf]) -> Vec<String> {
    parts
        .iter()
        .filter_map(|p: &PathBuf| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "castmane-recovery-test-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn restore_promotes_nonempty_and_keeps_empty() {
        let dir = temp_dir("restore");
        let good = dir.join("take.mp4.part");
        std::fs::write(&good, b"data").unwrap();
        let empty = dir.join("empty.mp4.part");
        std::fs::write(&empty, b"").unwrap();
        let restored = restore_parts(&[good.clone(), empty.clone()]);
        assert_eq!(restored, vec!["take.mp4".to_string()]);
        assert!(dir.join("take.mp4").exists());
        assert!(empty.exists()); // residue never auto-deleted
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn discard_removes_parts_and_counts_missing_as_handled() {
        let dir = temp_dir("discard");
        let part = dir.join("take.mp4.part");
        std::fs::write(&part, b"data").unwrap();
        let missing = dir.join("gone.mp4.part");
        assert_eq!(discard_parts(&[part.clone(), missing]), 2);
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
