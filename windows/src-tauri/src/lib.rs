//! Tabwise for Windows: a tray app that suggests how your sentence goes on, in any app, with a model on a
//! local server (Ollama or LM Studio). A Settings window, the ghost-text window and the tray icon; no other UI.

mod autocomplete;
mod commands;
mod platform;
mod state;
mod tray;
mod updates;

use tauri::{Manager, RunEvent};

pub fn run() {
    let _ = env_logger_init();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_settings(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state::AppState::load())
        .invoke_handler(tauri::generate_handler![
            commands::settings_get,
            commands::settings_save,
            commands::app_info,
            commands::autocomplete_view,
            commands::autocomplete_pause,
            commands::autocomplete_resume,
            commands::autocomplete_reset_stats,
            commands::autocomplete_forget_sample,
            commands::autocomplete_forget_samples,
            commands::autocomplete_models,
            commands::autocomplete_playground,
            commands::autocomplete_playground_cancel,
            commands::autocomplete_emoji,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            autocomplete::setup(&handle, platform::text_input());
            updates::setup(&handle);
            tray::setup(&handle)?;
            if handle.state::<state::AppState>().first_launch {
                tray::show_settings(&handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Tabwise could not start");
    // Settings is destroyed on close to release its WebView2 memory; keep the tray app alive unless exit was requested.
    app.run(|_app, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}

/// Warnings and errors go to stderr in a debug build; a release build on Windows has no console.
fn env_logger_init() -> Result<(), log::SetLoggerError> {
    struct Stderr;
    impl log::Log for Stderr {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Warn
        }
        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                eprintln!("[{}] {}", record.level(), record.args());
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: Stderr = Stderr;
    log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Warn))
}
