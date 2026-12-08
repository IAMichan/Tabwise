//! The platform layer. Windows has autocomplete in every app (`windows`); on other systems the app builds and its
//! Settings and Playground work, but `Unsupported` says why suggestions do not appear in other apps.

use std::sync::Arc;

#[cfg(not(windows))]
use autocomplete_core::i18n::tr;
use autocomplete_core::platform::TextInput;
#[cfg(not(windows))]
use autocomplete_core::platform::{FieldSkip, FocusedField, InputEvent};

pub mod secrets;
#[cfg(windows)]
pub mod windows;

/// The keyboard hook, field reader and typist for this system.
pub fn text_input() -> Arc<dyn TextInput> {
    #[cfg(windows)]
    {
        Arc::new(self::windows::autocomplete::WindowsTextInput::new())
    }
    #[cfg(not(windows))]
    {
        Arc::new(Unsupported)
    }
}

/// Whether autocomplete in other apps works here, and why not when it does not.
pub fn text_input_status() -> (bool, String) {
    let input = text_input();
    (input.available(), input.status())
}

/// The clipboard's text for the prompt; never what a password manager marked as secret.
pub fn clipboard_text() -> Option<String> {
    #[cfg(windows)]
    {
        self::windows::clipboard::clipboard_text()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Autocomplete in other apps is Windows only: everything here says so and does nothing.
#[cfg(not(windows))]
pub struct Unsupported;

#[cfg(not(windows))]
impl TextInput for Unsupported {
    fn available(&self) -> bool {
        false
    }

    fn status(&self) -> String {
        tr("Aanvullen in elke app werkt alleen op Windows.", "Autocomplete in every app only works on Windows.").into()
    }

    fn start(&self, _on_event: Arc<dyn Fn(InputEvent) + Send + Sync>) -> Result<(), String> {
        Err(self.status())
    }

    fn stop(&self) {}

    fn set_keys(
        &self,
        _word: Option<autocomplete_core::autocomplete::prefs::KeyChord>,
        _all: Option<autocomplete_core::autocomplete::prefs::KeyChord>,
    ) {
    }

    fn arm(&self, _armed: bool) {}

    fn focused_field(&self) -> Result<FocusedField, FieldSkip> {
        Err(FieldSkip::NoField)
    }

    fn type_text(&self, _text: &str) -> Result<(), String> {
        Err(self.status())
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn unsupported_does_nothing() {
        let input = text_input();
        assert!(!input.available());
        assert!(!input.status().is_empty());
        assert_eq!(input.focused_field(), Err(FieldSkip::NoField));
        assert!(input.type_text("x").is_err());
    }
}
