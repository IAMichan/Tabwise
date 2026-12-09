//! Updates from GitHub Releases (`tauri-plugin-updater`). A release build checks the `latest.json` the release
//! workflow publishes, half a minute after start and then every six hours. A newer version shows in the tray menu as
//! "Update to …". With "Install updates automatically" on (the default) it also installs by itself once nobody has
//! touched the PC for two minutes, so the restart never lands in the middle of a sentence. Installing downloads the
//! installer, checks its signature against the key in `tauri.conf.json`, and runs it, which closes Tabwise and starts
//! the new version.
//!
//! Only builds from the release workflow check (`TABWISE_RELEASE` at compile time), so a build from source never
//! replaces itself with a release.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::state::AppState;
use crate::tray;

const FIRST_CHECK: Duration = Duration::from_secs(30);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// How long the PC has to be left alone before an update installs by itself.
const QUIET: Duration = Duration::from_secs(2 * 60);
/// How often a waiting update looks for that quiet moment.
const LOOK: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Updates {
    waiting: Mutex<Option<Update>>,
    installing: AtomicBool,
    watching: AtomicBool,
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
            let found = update.is_some();
            if let Ok(mut waiting) = updates.waiting.lock() {
                *waiting = update;
            }
            tray::refresh(app);
            if found {
                install_when_quiet(app.clone());
            }
        }
        Err(e) => log::warn!("Update check failed: {e}"),
    }
}

/// Installs the waiting update once the PC has been left alone for `QUIET`, while installing by itself is on. Stops
/// when the update is gone (installed from the tray, or the setting turned off). At most one watcher runs at a time.
fn install_when_quiet(app: AppHandle) {
    if !app.state::<AppState>().settings().install_updates {
        return;
    }
    if app.state::<Updates>().watching.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        struct Guard(AppHandle);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.state::<Updates>().watching.store(false, Ordering::Release);
            }
        }
        let _guard = Guard(app.clone());
        loop {
            tokio::time::sleep(LOOK).await;
            let updates = app.state::<Updates>();
            if updates.installing.load(Ordering::Relaxed)
                || updates.waiting_version().is_none()
                || !app.state::<AppState>().settings().install_updates
            {
                return;
            }
            if idle().is_some_and(|idle| idle >= QUIET) {
                install(&app);
                return;
            }
        }
    });
}

/// How long since the last key press or mouse move anywhere on the PC.
#[cfg(windows)]
fn idle() -> Option<Duration> {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` is a valid LASTINPUTINFO with its size set, as GetLastInputInfo requires.
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return None;
    }
    // SAFETY: GetTickCount has no preconditions. Both counters wrap after 49.7 days; the wrapping difference is right.
    let now = unsafe { GetTickCount() };
    Some(Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime))))
}

/// Elsewhere (a build on a Mac for development) there is no quiet moment: updates wait for the tray.
#[cfg(not(windows))]
fn idle() -> Option<Duration> {
    None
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
