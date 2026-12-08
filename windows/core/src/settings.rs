//! The app's settings, in `settings.json` in the support folder. Every field has a default, so a file written by an
//! older version still loads.

use serde::{Deserialize, Serialize};

use crate::autocomplete::AutocompleteSettings;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// "en", "nl", "de", "fr" or "es"; empty follows the system language.
    pub app_language: String,
    pub autocomplete: AutocompleteSettings,
}

impl Settings {
    /// Reads the settings file; defaults when it is missing or unreadable.
    pub fn load(path: &std::path::Path) -> Self {
        std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        crate::paths::write_atomic(path, &bytes)
    }

    /// The language texts are written in: the setting, else the system's when the app speaks it, else English.
    pub fn language(&self, system: Option<&str>) -> &'static str {
        let wanted = if self.app_language.trim().is_empty() { system.unwrap_or("en") } else { self.app_language.as_str() };
        let code = wanted.get(..2).unwrap_or("en").to_lowercase();
        crate::i18n::CODES.iter().find(|c| **c == code).copied().unwrap_or("en")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_old_and_missing_files() {
        let dir = std::env::temp_dir().join(format!("nook-autocomplete-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, br#"{"autocomplete":{"enabled":true}}"#).unwrap();
        let loaded = Settings::load(&path);
        assert!(loaded.autocomplete.enabled);
        assert_eq!(loaded.autocomplete.max_words, 8);
        loaded.save(&path).unwrap();
        assert_eq!(Settings::load(&path), loaded);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn language() {
        let mut s = Settings::default();
        assert_eq!(s.language(Some("de-DE")), "de");
        assert_eq!(s.language(Some("pt-BR")), "en");
        s.app_language = "nl".into();
        assert_eq!(s.language(Some("de-DE")), "nl");
    }
}
