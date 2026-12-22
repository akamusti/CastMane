use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation, Switch as GtkSwitch, ToggleButton};
use std::rc::Rc;

pub struct Switch {
    widget: GtkSwitch,
}

impl Switch {
    pub fn new(active: bool) -> Self {
        let widget = GtkSwitch::new();
        widget.add_css_class("cm-switch");
        widget.set_active(active);
        Self { widget }
    }

    pub fn widget(&self) -> &GtkSwitch {
        &self.widget
    }
}

pub struct SegmentedControl {
    widget: GtkBox,
    buttons: Vec<ToggleButton>,
}

impl SegmentedControl {
    pub fn new(options: &[&str], selected: usize) -> Self {
        assert!(!options.is_empty(), "a segmented control needs an option");
        assert!(
            selected < options.len(),
            "selected option index must be in range"
        );

        let widget = GtkBox::new(Orientation::Horizontal, 0);
        widget.add_css_class("cm-segmented");

        let mut buttons = Vec::with_capacity(options.len());
        for (index, option) in options.iter().enumerate() {
            let button = ToggleButton::with_label(option);
            button.add_css_class("cm-segmented-item");
            if let Some(first) = buttons.first() {
                button.set_group(Some(first));
            }
            button.set_active(index == selected);
            widget.append(&button);
            buttons.push(button);
        }

        Self { widget, buttons }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.widget
    }

    pub fn selected_index(&self) -> usize {
        self.buttons
            .iter()
            .position(ToggleButton::is_active)
            .expect("grouped segmented control always has one selected option")
    }

    pub fn connect_changed<F: Fn(usize) + 'static>(&self, callback: F) {
        let callback = Rc::new(callback);
        for (index, button) in self.buttons.iter().enumerate() {
            let callback = Rc::clone(&callback);
            button.connect_toggled(move |button| {
                if button.is_active() {
                    callback(index);
                }
            });
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordButtonState {
    Idle,
    Recording,
    Paused,
}

impl RecordButtonState {
    fn css_class(self) -> &'static str {
        match self {
            Self::Idle => "cm-record-button-idle",
            Self::Recording => "cm-record-button-recording",
            Self::Paused => "cm-record-button-paused",
        }
    }
}

pub struct RecordButton {
    widget: Button,
    state: RecordButtonState,
}

impl RecordButton {
    pub fn new(state: RecordButtonState, label: &str) -> Self {
        let widget = Button::with_label(label);
        widget.add_css_class("cm-record-button");
        widget.add_css_class(state.css_class());
        Self { widget, state }
    }

    pub fn widget(&self) -> &Button {
        &self.widget
    }

    pub fn set_state(&mut self, state: RecordButtonState, label: &str) {
        self.widget.remove_css_class(self.state.css_class());
        self.widget.add_css_class(state.css_class());
        self.widget.set_label(label);
        self.state = state;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatusDotState {
    Idle,
    Recording,
    Paused,
    Countdown,
    Error,
}

impl StatusDotState {
    fn css_class(self) -> &'static str {
        match self {
            Self::Idle => "cm-status-idle",
            Self::Recording => "cm-status-recording",
            Self::Paused => "cm-status-paused",
            Self::Countdown => "cm-status-countdown",
            Self::Error => "cm-status-error",
        }
    }
}

pub struct StatusDot {
    widget: GtkBox,
    dot: Label,
    label: Label,
    state: StatusDotState,
}

impl StatusDot {
    pub fn new(state: StatusDotState, text: &str) -> Self {
        let widget = GtkBox::new(Orientation::Horizontal, 7);
        widget.add_css_class("cm-status");

        let dot = Label::new(None);
        dot.set_size_request(8, 8);
        dot.add_css_class("cm-status-dot");
        dot.add_css_class(state.css_class());
        dot.set_tooltip_text(Some(text));

        let label = Label::new(Some(text));
        label.add_css_class("cm-status-label");

        widget.append(&dot);
        widget.append(&label);
        Self {
            widget,
            dot,
            label,
            state,
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.widget
    }

    pub fn set_state(&mut self, state: StatusDotState, text: &str) {
        self.dot.remove_css_class(self.state.css_class());
        self.dot.add_css_class(state.css_class());
        self.dot.set_tooltip_text(Some(text));
        self.label.set_text(text);
        self.state = state;
    }
}

pub struct MarkTile {
    widget: Button,
    timestamp: Label,
}

impl MarkTile {
    pub fn new(mark_label: &str, timestamp: &str) -> Self {
        let widget = Button::new();
        widget.add_css_class("cm-mark-tile");

        let content = GtkBox::new(Orientation::Vertical, 3);
        let index = Label::new(Some(mark_label));
        index.add_css_class("cm-mark-index");
        index.set_halign(gtk4::Align::Start);

        let timestamp_label = Label::new(Some(timestamp));
        timestamp_label.add_css_class("cm-mark-time");
        timestamp_label.set_halign(gtk4::Align::Start);

        content.append(&index);
        content.append(&timestamp_label);
        widget.set_child(Some(&content));
        Self {
            widget,
            timestamp: timestamp_label,
        }
    }

    pub fn widget(&self) -> &Button {
        &self.widget
    }

    pub fn set_timestamp(&self, timestamp: &str) {
        self.timestamp.set_text(timestamp);
    }

    pub fn set_selected(&self, selected: bool) {
        if selected {
            self.widget.add_css_class("selected");
        } else {
            self.widget.remove_css_class("selected");
        }
    }
}
