//! The app's state shared by commands and the controller: the settings (kept on disk) and the credential store.

use std::sync::{Arc, Mutex};

use autocomplete_core::paths;
use autocomplete_core::secrets::SecretStore;
use autocomplete_core::settings::Settings;
use tauri::{AppHandle, Emitter};

pub struct AppState {
    settings: Mutex<Settings>,
    pub secrets: Arc<dyn SecretStore>,
    /// No settings file existed at launch: the Settings window opens by itself.
    pub first_launch: bool,
}

impl AppState {
    pub fn load() -> Self {
        let path = paths::settings_file();
        let first_launch = !path.exists();
        let settings = Settings::load(&path);
        apply_language(&settings);
        Self { settings: Mutex::new(settings), secrets: crate::platform::secrets::store(), first_launch }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Stores new settings and tells the controller, the tray and every window.
    pub fn save(&self, app: &AppHandle, settings: Settings) -> Result<(), String> {
        settings.save(&paths::settings_file()).map_err(|e| e.to_string())?;
        apply_language(&settings);
        *self.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings.clone();
        let _ = app.emit("settings-changed", &settings);
        crate::tray::refresh(app);
        Ok(())
    }
}

/// The language of the texts the Rust side writes (tray, status lines).
fn apply_language(settings: &Settings) {
    let system = sys_locale::get_locale();
    autocomplete_core::i18n::set_language(settings.language(system.as_deref()));
}
