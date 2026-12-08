//! Updates from GitHub Releases (`tauri-plugin-updater`). A release build checks the `latest.json` the release
//! workflow publishes, half a minute after start and then every six hours. A newer version shows in the tray menu as
//! "Update to …"; clicking it downloads the installer, checks its signature against the key in `tauri.conf.json`, and
//! runs it, which closes Tabwise and starts the new version. Nothing installs without that click.
//!
//! Only builds from the release workflow check (`TABWISE_RELEASE` at compile time), so a build from source never
//! replaces itself with a release.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::tray;

const FIRST_CHECK: Duration = Duration::from_secs(30);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Default)]
pub struct Updates {
    waiting: Mutex<Option<Update>>,
    installing: AtomicBool,
}

impl Updates {
    /// The newer version the tray offers, if any.
    pub fn waiting_version(&self) -> Option<String> {
        self.waiting.lock().ok()?.as_ref().map(|u| u.version.clone())
    }
}

pub fn setup(app: &AppHandle) {
    app.manage(Updates::default());
    if option_env!("TABWISE_RELEASE").is_none() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            check(&app).await;
            tokio::time::sleep(EVERY).await;
        }
    });
}

async fn check(app: &AppHandle) {
    let updates = app.state::<Updates>();
    if updates.installing.load(Ordering::Relaxed) {
        return;
    }
    let found = match app.updater() {
        Ok(updater) => updater.check().await,
        Err(e) => Err(e),
    };
    match found {
        Ok(update) => {
            if let Ok(mut waiting) = updates.waiting.lock() {
                *waiting = update;
            }
            tray::refresh(app);
        }
        Err(e) => log::warn!("Update check failed: {e}"),
    }
}

/// Downloads and runs the waiting update (the tray's "Update to …").
pub fn install(app: &AppHandle) {
    let updates = app.state::<Updates>();
    let Some(update) = updates.waiting.lock().ok().and_then(|w| w.clone()) else { return };
    if updates.installing.swap(true, Ordering::Relaxed) {
        return;
    }
    tray::refresh(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // On Windows the installer takes over and closes the app; elsewhere start the new version.
        match update.download_and_install(|_, _| {}, || {}).await {
            Ok(()) => app.restart(),
            Err(e) => {
                log::warn!("Update failed: {e}");
                app.state::<Updates>().installing.store(false, Ordering::Relaxed);
                tray::refresh(&app);
            }
        }
    });
}

/// Whether an update is downloading or installing.
pub fn installing(app: &AppHandle) -> bool {
    app.try_state::<Updates>().is_some_and(|u| u.installing.load(Ordering::Relaxed))
}
