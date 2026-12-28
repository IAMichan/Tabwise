//! The types the platform layer shares with the autocomplete controller: the focused field, what the keyboard hook
//! reports, and the `TextInput` trait. Windows implements it (`src-tauri/src/platform/windows`); elsewhere a stub says
//! why autocomplete does not work there.

use serde::{Deserialize, Serialize};

/// A rectangle on screen in physical pixels (as UI Automation reports it).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The text field that has the keyboard focus, for autocomplete. Read on demand, never stored or logged.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FocusedField {
    /// Stable app id (exe name on Windows), for the per-app rules.
    pub app_id: String,
    /// The name the user knows ("Outlook").
    pub app_name: String,
    pub window_title: String,
    /// The website host when typing in a browser (e.g. "mail.google.com"), without "www.".
    pub site: Option<String>,
    /// Text before the cursor (the end of it, a few thousand characters at most).
    pub before: String,
    /// The rest of the line after the cursor.
    pub after: String,
    pub has_selection: bool,
    /// The cursor, when the app reports where it is.
    pub caret: Option<ScreenRect>,
    /// The whole field.
    pub field: Option<ScreenRect>,
}

/// Why there is no field to complete in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldSkip {
    /// Nothing editable has the focus (or the app does not expose it).
    NoField,
    /// A password field: never read.
    Password,
    /// The app runs with more rights than this app (Windows refuses reading it and typing into it).
    Elevated,
    /// A secure desktop (UAC prompt, lock screen).
    SecureDesktop,
    /// This app's own windows.
    OwnApp,
}

/// The newest of the requests waiting in `queue`, `first` being the oldest; the others are dropped. Reading a field can
/// take longer than the time between two keys: only the last read still matters, and waiting for the ones before it would
/// put every suggestion further behind.
pub fn newest<T>(first: T, queue: &std::sync::mpsc::Receiver<T>) -> T {
    queue.try_iter().last().unwrap_or(first)
}

/// What the keyboard hook reports. Never which character was typed: only what autocomplete needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    /// The accept-word key, swallowed because a suggestion was on screen.
    AcceptWord,
    /// The accept-all key, swallowed because a suggestion was on screen.
    AcceptAll,
    /// Escape while a suggestion was on screen (swallowed).
    Escape,
    /// Any other key: the field changed or the cursor moved. Passed on to the app untouched.
    Key,
    /// A mouse click: the cursor may have moved.
    Click,
    /// While the emoji picker is open: a letter typed on in the name (it still goes to the app), so the picker filters
    /// without reading the field. Only reported while the picker is open.
    PickerLetter(char),
    /// While the emoji picker is open: Backspace (goes to the app).
    PickerBackspace,
    /// While the emoji picker is open: an arrow key (swallowed).
    PickerMove { dx: i8, dy: i8 },
    /// While the emoji picker is open: 1–9 (swallowed).
    PickerNumber(u8),
    /// While the emoji picker is open and two letters are typed: Return (swallowed).
    PickerReturn,
    /// A click on the picker card (swallowed), in physical pixels from its top left.
    PickerClick { x: f64, y: f64 },
}

/// Autocomplete's platform layer: a keyboard hook, reading the focused field, typing accepted text and the ghost-text
/// window's style. Windows has it; elsewhere [`available`](Self::available) is false and every call says why.
pub trait TextInput: Send + Sync {
    fn available(&self) -> bool;
    /// Why autocomplete does not work here, in a sentence for the user; empty when it does.
    fn status(&self) -> String;
    /// Starts watching keys; `on_event` is called on the hook's thread and must return at once.
    fn start(&self, on_event: std::sync::Arc<dyn Fn(InputEvent) + Send + Sync>) -> Result<(), String>;
    fn stop(&self);
    /// The keys that accept, swallowed only while armed. `None` turns one off (or leaves Tab to the app).
    fn set_keys(&self, word: Option<crate::autocomplete::prefs::KeyChord>, all: Option<crate::autocomplete::prefs::KeyChord>);
    /// Armed while a suggestion is on screen: only then are the accept keys and Escape swallowed.
    fn arm(&self, armed: bool);
    fn focused_field(&self) -> Result<FocusedField, FieldSkip>;
    /// Types `text` where the cursor is, as key events (never through the clipboard).
    fn type_text(&self, text: &str) -> Result<(), String>;
    /// Deletes `delete` characters before the cursor (Backspace) and types `text`: the emoji picker's `:name`.
    fn replace_text(&self, _delete: usize, _text: &str) -> Result<(), String> {
        Err(crate::i18n::tr("Tekst vervangen kan op dit platform niet.", "Replacing text is not possible on this platform.").into())
    }
    /// The emoji picker's card (physical pixels) while it is open: clicks on it are taken, and the picker's keys are
    /// reported. `return_takes`: Return picks (two letters typed).
    fn set_picker(&self, _card: Option<ScreenRect>, _return_takes: bool) {}
    /// Makes a window a click-through, never-focused overlay (the ghost text). `handle` is the native window handle.
    fn prepare_overlay(&self, _handle: isize) {}
    /// Shows the overlay at a place in physical pixels without taking the focus, or hides it.
    fn place_overlay(&self, _handle: isize, _rect: Option<ScreenRect>) {}
    /// Optional predicate checked before expensive UI Automation calls: when it returns `false` for an app id
    /// (e.g. a disabled app, IDE, or terminal), `focused_field` skips UIA immediately.
    fn set_app_filter(&self, _allowed: std::sync::Arc<dyn Fn(&str) -> bool + Send + Sync>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_request_is_left() {
        let (tx, rx) = std::sync::mpsc::channel::<std::sync::mpsc::Sender<u8>>();
        let replies: Vec<_> = (0..3)
            .map(|_| {
                let (reply, answer) = std::sync::mpsc::channel();
                tx.send(reply).unwrap();
                answer
            })
            .collect();
        let first = rx.recv().unwrap();
        newest(first, &rx).send(7).unwrap();
        // Those who asked earlier hear at once that nothing comes.
        assert!(replies[0].recv().is_err());
        assert!(replies[1].recv().is_err());
        assert_eq!(replies[2].recv(), Ok(7));
        assert_eq!(newest(1, &std::sync::mpsc::channel().1), 1);
    }
}
