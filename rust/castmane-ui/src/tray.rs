//! StatusNotifierItem and its D-Bus menu for Linux tray hosts.
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use zbus::blocking::{connection::Builder, Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, Value};

pub enum Event {
    Ready(Connection),
    Show,
    ToggleVisibility,
    Record,
    Stop,
    Folder,
    Quit,
}

struct Item {
    events: Sender<Event>,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        "castmane"
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        "CastMane"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        "media-record"
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from("/MenuBar").unwrap()
    }
    fn activate(&self, _x: i32, _y: i32) {
        let _ = self.events.send(Event::ToggleVisibility);
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {
        let _ = self.events.send(Event::Record);
    }
    fn context_menu(&self, _x: i32, _y: i32) {
        let _ = self.events.send(Event::Show);
    }
}

type Properties = HashMap<String, Value<'static>>;
type Layout = (i32, Properties, Vec<Value<'static>>);

struct Menu {
    events: Sender<Event>,
    labels: Vec<String>,
}

impl Menu {
    fn properties(&self, id: i32, names: &[String]) -> Properties {
        let mut props = HashMap::new();
        let wanted = |name: &str| names.is_empty() || names.iter().any(|n| n == name);
        if id == 0 && wanted("children-display") {
            props.insert("children-display".into(), Value::from("submenu"));
        }
        if let Some(label) = id.checked_sub(1).and_then(|i| self.labels.get(i as usize)) {
            if wanted("label") {
                props.insert("label".into(), Value::from(label.clone()));
            }
            if wanted("enabled") {
                props.insert("enabled".into(), Value::from(true));
            }
            if wanted("visible") {
                props.insert("visible".into(), Value::from(true));
            }
        }
        props
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }
    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        vec![]
    }

    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        property_names: Vec<String>,
    ) -> (u32, Layout) {
        let children = if parent_id == 0 && recursion_depth != 0 {
            (1..=self.labels.len() as i32)
                .map(|id| {
                    Value::new((
                        id,
                        self.properties(id, &property_names),
                        Vec::<Value<'static>>::new(),
                    ))
                })
                .collect()
        } else {
            Vec::new()
        };
        (
            1,
            (
                parent_id,
                self.properties(parent_id, &property_names),
                children,
            ),
        )
    }

    fn get_group_properties(&self, ids: Vec<i32>, names: Vec<String>) -> Vec<(i32, Properties)> {
        ids.into_iter()
            .map(|id| (id, self.properties(id, &names)))
            .collect()
    }

    fn get_property(&self, id: i32, name: String) -> Value<'static> {
        self.properties(id, std::slice::from_ref(&name))
            .remove(&name)
            .unwrap_or(Value::from(""))
    }

    fn event(&self, id: i32, event_id: String, _data: Value<'_>, _timestamp: u32) {
        if event_id != "clicked" {
            return;
        }
        let event = match id {
            1 => Event::Show,
            2 => Event::Record,
            3 => Event::Stop,
            4 => Event::Folder,
            5 => Event::Quit,
            _ => return,
        };
        let _ = self.events.send(event);
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
}

pub struct Tray {
    pub events: Receiver<Event>,
    pub connection: Option<Connection>,
}

impl Tray {
    pub fn start(language: &str) -> Self {
        let labels = [
            "tray_show",
            "tray_record",
            "tray_stop",
            "tray_open_folder",
            "tray_quit",
        ]
        .map(|key| castmane_core::i18n::get(key, language))
        .to_vec();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let item = Item { events: tx.clone() };
            let menu = Menu {
                events: tx.clone(),
                labels,
            };
            let connection = (|| -> zbus::Result<Connection> {
                let conn = Builder::session()?
                    .serve_at("/StatusNotifierItem", item)?
                    .serve_at("/MenuBar", menu)?
                    .build()?;
                let watcher = Proxy::new(
                    &conn,
                    "org.kde.StatusNotifierWatcher",
                    "/StatusNotifierWatcher",
                    "org.kde.StatusNotifierWatcher",
                )?;
                let name = conn
                    .unique_name()
                    .ok_or(zbus::Error::Failure("No D-Bus name".into()))?;
                watcher.call_method("RegisterStatusNotifierItem", &(name.as_str(),))?;
                Ok(conn)
            })();
            if let Ok(conn) = connection {
                let _ = tx.send(Event::Ready(conn));
            }
        });
        Self {
            events: rx,
            connection: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_exposes_actions_and_filters_properties() {
        let (tx, rx) = mpsc::channel();
        let menu = Menu {
            events: tx,
            labels: vec!["Show".into(), "Record".into()],
        };
        let (_, (id, _, children)) = menu.get_layout(0, -1, vec![]);
        assert_eq!(id, 0);
        assert_eq!(children.len(), 2);
        assert_eq!(menu.properties(1, &["label".into()]).len(), 1);
        menu.event(2, "clicked".into(), Value::from(0u32), 0);
        assert!(matches!(rx.recv().unwrap(), Event::Record));
    }
}
