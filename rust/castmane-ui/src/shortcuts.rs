//! Window shortcuts, leaving ordinary text entry untouched.
use gtk4::{gdk, prelude::*, ApplicationWindow, EventControllerKey};
use std::{cell::RefCell, rc::Rc};

pub fn parse(text: &str) -> Option<(gdk::Key, gdk::ModifierType)> {
    let mut parts = text.split('+').map(str::trim).collect::<Vec<_>>();
    let key = parts.pop()?;
    if key.is_empty() {
        return None;
    }
    let mut mods = gdk::ModifierType::empty();
    for part in parts {
        let flag = match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => gdk::ModifierType::CONTROL_MASK,
            "alt" => gdk::ModifierType::ALT_MASK,
            "shift" => gdk::ModifierType::SHIFT_MASK,
            "super" | "meta" => gdk::ModifierType::SUPER_MASK,
            _ => return None,
        };
        if mods.contains(flag) {
            return None;
        }
        mods |= flag;
    }
    let key = if key == " " {
        gdk::Key::space
    } else {
        gdk::Key::from_name(key)?
    };
    Some((key.to_lower(), mods))
}

pub fn attach(window: &ApplicationWindow, studio: Rc<RefCell<crate::Studio>>) {
    let controller = EventControllerKey::new();
    let weak = window.downgrade();
    controller.connect_key_pressed(move |_, key, _, mods| {
        let Some(window) = weak.upgrade() else {
            return gtk4::glib::Propagation::Proceed;
        };
        let mask = gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::SUPER_MASK;
        let mods = mods & mask;
        let editing = gtk4::prelude::RootExt::focus(&window)
            .is_some_and(|w| w.is::<gtk4::Editable>() || w.is::<gtk4::TextView>());
        if editing
            && !mods.intersects(
                gdk::ModifierType::CONTROL_MASK
                    | gdk::ModifierType::ALT_MASK
                    | gdk::ModifierType::SUPER_MASK,
            )
        {
            return gtk4::glib::Propagation::Proceed;
        }
        let settings = crate::load_config().settings();
        let bindings = [
            ("shortcut_record", "R", 0),
            ("shortcut_pause", "P", 1),
            ("shortcut_replay", "T", 2),
            ("shortcut_folder", "F", 3),
        ]
        .map(|(key, fallback, action)| (parse(settings[key].as_str().unwrap_or(fallback)), action));
        for (binding, action) in &bindings {
            if *binding == Some((key.to_lower(), mods)) {
                match action {
                    0 => {
                        let button = studio.borrow().record.widget().clone();
                        button.emit_clicked();
                    }
                    1 => {
                        let button = studio.borrow().pause.clone();
                        if button.is_sensitive() {
                            button.emit_clicked();
                        }
                    }
                    3 => open_folder(),
                    _ => {} // Replay is connected by the replay controls.
                }
                return gtk4::glib::Propagation::Stop;
            }
        }
        gtk4::glib::Propagation::Proceed
    });
    window.add_controller(controller);
}

pub fn open_folder() {
    let folder = crate::load_config().output_dir;
    let _ = std::fs::create_dir_all(&folder);
    let uri = gtk4::gio::File::for_path(folder).uri();
    let _ = gtk4::gio::AppInfo::launch_default_for_uri(&uri, None::<&gtk4::gio::AppLaunchContext>);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_window_shortcuts() {
        assert_eq!(
            parse("Ctrl+R"),
            Some((gdk::Key::r, gdk::ModifierType::CONTROL_MASK))
        );
        assert!(parse("R").is_some());
        assert!(parse("Ctrl+Ctrl+R").is_none());
        assert!(parse("Unknown+R").is_none());
    }
}
