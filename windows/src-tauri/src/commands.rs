//! The commands of the Settings window: the settings themselves, what the app can do here, and autocomplete's status,
//! statistics, seen apps, pausing, the local models and the Playground.

use autocomplete_core::autocomplete::learning::Sample;
use autocomplete_core::settings::Settings;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::autocomplete::{self, Autocomplete, PlaygroundResult, View};
use crate::state::AppState;

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Settings {
    state.settings()
}

#[tauri::command]
pub fn settings_save(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> Result<Settings, String> {
    state.save(&app, settings)?;
    Ok(state.settings())
}

/// What the interface needs to know about this computer.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    /// Autocomplete in other apps works here (Windows).
    pub autocomplete: bool,
    /// Why it does not, for the user; empty when it does.
    pub autocomplete_note: String,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    let input = crate::platform::text_input_status();
    AppInfo { version: app.package_info().version.to_string(), autocomplete: input.0, autocomplete_note: input.1 }
}

#[tauri::command]
pub fn autocomplete_view(state: State<'_, Autocomplete>) -> View {
    state.view()
}

#[tauri::command]
pub fn autocomplete_pause(app: AppHandle, state: State<'_, Autocomplete>, minutes: Option<u64>) -> View {
    state.pause(minutes);
    crate::tray::refresh(&app);
    state.view()
}

#[tauri::command]
pub fn autocomplete_resume(app: AppHandle, state: State<'_, Autocomplete>) -> View {
    state.resume();
    crate::tray::refresh(&app);
    state.view()
}

#[tauri::command]
pub fn autocomplete_reset_stats(app: AppHandle, state: State<'_, Autocomplete>) -> View {
    state.reset_stats();
    crate::tray::refresh(&app);
    state.view()
}

#[tauri::command]
pub fn autocomplete_forget_sample(app: AppHandle, state: State<'_, Autocomplete>, sample: Sample) -> View {
    let learn = app.state::<AppState>().settings().autocomplete.learn;
    state.forget_sample(&sample, learn);
    state.view()
}

#[tauri::command]
pub fn autocomplete_forget_samples(app: AppHandle, state: State<'_, Autocomplete>) -> View {
    let learn = app.state::<AppState>().settings().autocomplete.learn;
    state.forget_samples(learn);
    state.view()
}

#[tauri::command]
pub async fn autocomplete_models(app: AppHandle) -> Result<Vec<String>, String> {
    autocomplete::local_models(&app).await
}

#[tauri::command]
pub async fn autocomplete_playground(app: AppHandle, before: String, continuing: bool) -> Result<Option<PlaygroundResult>, String> {
    autocomplete::playground(&app, before, continuing).await
}

#[tauri::command]
pub fn autocomplete_playground_cancel(app: AppHandle) {
    autocomplete::cancel_playground(&app);
}

#[tauri::command]
pub fn autocomplete_emoji(app: AppHandle, text: String) -> Option<autocomplete::EmojiChoices> {
    autocomplete::playground_emoji(&app, &text)
}
