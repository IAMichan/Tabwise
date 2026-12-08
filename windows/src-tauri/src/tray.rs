//! The tray icon: turn autocomplete on or off, pause it, open Settings or quit. Its tooltip shows the words completed
//! today when that is on (Settings › General).

use autocomplete_core::i18n::{tr, trf};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::autocomplete::Autocomplete;
use crate::state::AppState;

const TRAY: &str = "tray";

fn tooltip(app: &AppHandle) -> String {
    let settings = app.state::<AppState>().settings().autocomplete;
    let shared = app.try_state::<Autocomplete>();
    if !settings.enabled {
        return tr("Nook Autocomplete · uit", "Nook Autocomplete · off").into();
    }
    if shared.as_ref().is_some_and(|a| a.is_paused()) {
        return tr("Nook Autocomplete · gepauzeerd", "Nook Autocomplete · paused").into();
    }
    match shared.filter(|_| settings.menu_bar_count) {
        Some(ac) => trf("Nook Autocomplete · {n} woorden vandaag", "Nook Autocomplete · {n} words today", &[("n", &ac.words_today())]),
        None => "Nook Autocomplete".into(),
    }
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let enabled = app.state::<AppState>().settings().autocomplete.enabled;
    let paused = app.try_state::<Autocomplete>().is_some_and(|a| a.is_paused());
    let toggle =
        if enabled { tr("Aanvullen uitzetten", "Turn Off Autocomplete") } else { tr("Aanvullen aanzetten", "Turn On Autocomplete") };
    let pause = if paused { tr("Hervat", "Resume") } else { tr("Pauzeer een uur", "Pause for an Hour") };
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "toggle", toggle, true, None::<&str>)?,
            &MenuItem::with_id(app, "pause", pause, enabled, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "settings", tr("Instellingen…", "Settings…"), true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", tr("Nook Autocomplete afsluiten", "Quit Nook Autocomplete"), true, None::<&str>)?,
        ],
    )
}

/// Shows the Settings window and brings it forward.
pub fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(tr("Instellingen Nook Autocomplete", "Nook Autocomplete Settings"));
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "toggle" => {
            let state = app.state::<AppState>();
            let mut settings = state.settings();
            settings.autocomplete.enabled = !settings.autocomplete.enabled;
            if let Err(e) = state.save(app, settings) {
                log::warn!("Settings not saved: {e}");
            }
        }
        "pause" => {
            if let Some(ac) = app.try_state::<Autocomplete>() {
                if ac.is_paused() {
                    ac.resume();
                } else {
                    ac.pause(Some(60));
                }
            }
            refresh(app);
        }
        "settings" => show_settings(app),
        "quit" => app.exit(0),
        _ => {}
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let mut builder = TrayIconBuilder::with_id(TRAY)
        .tooltip(tooltip(app))
        .menu(&menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_settings(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Rebuilds the tray's menu and tooltip from the settings and today's count.
pub fn refresh(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY) {
        let _ = tray.set_tooltip(Some(tooltip(app)));
        if let Ok(menu) = menu(app) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}
