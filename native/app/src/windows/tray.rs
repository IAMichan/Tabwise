//! The tray icon and its menu: on/off, the model, off in the current app, settings, start with Windows, quit.
//! Menu events, status changes and app switches wake the UI thread via `PostMessageW` (zero idle timer wakeups).

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;

use tabwise_engine::models::CATALOG;
use tabwise_engine::{log, Engine};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, PostMessageW, PostQuitMessage, RegisterClassW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
    WNDCLASSW,
};

use super::{autostart, Event};

const WM_TRAY_UPDATE: u32 = WM_APP + 2;

static NOTIFY_HWND: AtomicIsize = AtomicIsize::new(0);
/// The program that last had the focus in a field (set by the controller), for "Off in …".
static LAST_APP: Mutex<String> = Mutex::new(String::new());
static STATUS: Mutex<Option<String>> = Mutex::new(None);

fn notify() {
    let hwnd = NOTIFY_HWND.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_TRAY_UPDATE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Updates the last focused app name for "Off in …" and wakes the UI thread only when it changes.
pub fn set_last_app(app: &str) {
    let mut guard = LAST_APP.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_str() != app {
        guard.clear();
        guard.push_str(app);
        drop(guard);
        notify();
    }
}

struct State {
    engine: Engine,
    events: Sender<Event>,
    tray: TrayIcon,
    status: MenuItem,
    enabled: CheckMenuItem,
    app_off: CheckMenuItem,
    app: String,
    models: Vec<(String, CheckMenuItem)>,
    /// "Fewer / normal / more suggestions": eagerness presets.
    amounts: Vec<(f64, CheckMenuItem)>,
    autostart: CheckMenuItem,
    settings: MenuItem,
    log: MenuItem,
    restart: MenuItem,
    quit: MenuItem,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub struct Tray;

fn icon() -> Option<Icon> {
    let decoder = png::Decoder::new(std::io::Cursor::new(include_bytes!("../../assets/icon64.png").as_slice()));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buffer[..info.buffer_size()].chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        _ => return None,
    };
    Icon::from_rgba(rgba, info.width, info.height).ok()
}

fn open_in_notepad(path: &std::path::Path) {
    let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
}

unsafe extern "system" fn notify_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_TRAY_UPDATE {
        STATE.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.update();
            }
        });
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn create_notify_window() -> Result<HWND, String> {
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(notify_proc),
            hInstance: instance.into(),
            lpszClassName: w!("TabwiseTrayNotify"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("TabwiseTrayNotify"),
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())
    }
}

impl Tray {
    pub fn new(engine: Engine, events: Sender<Event>) -> Result<Self, String> {
        let hwnd = create_notify_window()?;
        NOTIFY_HWND.store(hwnd.0 as isize, Ordering::Release);
        let config = engine.config();
        let status = MenuItem::new(engine.status().text(), false, None);
        let enabled = CheckMenuItem::new("Suggesties aan", true, config.enabled, None);
        let app_off = CheckMenuItem::new("Uit in deze app", false, false, None);
        let model_menu = Submenu::new("Model", true);
        let mut models = Vec::new();
        let auto = CheckMenuItem::new("Automatisch", true, config.model.eq_ignore_ascii_case("auto"), None);
        model_menu.append(&auto).map_err(|e| e.to_string())?;
        models.push(("auto".to_string(), auto));
        for m in CATALOG {
            let item = CheckMenuItem::new(format!("{} · {} MB", m.name, m.size_mb), true, config.model.eq_ignore_ascii_case(m.id), None);
            model_menu.append(&item).map_err(|e| e.to_string())?;
            models.push((m.id.to_string(), item));
        }
        let amount_menu = Submenu::new("Hoeveel suggesties", true);
        let mut amounts = Vec::new();
        for (label, value) in [("Minder, alleen hele zekere", 0.1), ("Normaal", 0.3), ("Veel, ook gokken", 0.6)] {
            let item = CheckMenuItem::new(label, true, (config.eagerness - value).abs() < 0.05, None);
            amount_menu.append(&item).map_err(|e| e.to_string())?;
            amounts.push((value, item));
        }
        let autostart = CheckMenuItem::new("Starten bij aanmelden", true, autostart::enabled(), None);
        let settings = MenuItem::new("Instellingen…", true, None);
        let log = MenuItem::new("Logboek", true, None);
        let restart = MenuItem::new("Model opnieuw laden", true, None);
        let quit = MenuItem::new("Afsluiten", true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &status,
            &PredefinedMenuItem::separator(),
            &enabled,
            &app_off,
            &amount_menu,
            &model_menu,
            &PredefinedMenuItem::separator(),
            &settings,
            &autostart,
            &restart,
            &log,
            &PredefinedMenuItem::separator(),
            &quit,
        ])
        .map_err(|e| e.to_string())?;
        let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip(format!("Tabwise · {}", engine.status().text()));
        if let Some(icon) = icon() {
            builder = builder.with_icon(icon);
        }
        let tray = builder.build().map_err(|e| e.to_string())?;
        engine.on_status(|status| {
            log!("status: {}", status.text());
            *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(status.text());
            notify();
        });
        STATE.with(|cell| {
            *cell.borrow_mut() = Some(State {
                engine,
                events,
                tray,
                status,
                enabled,
                app_off,
                app: String::new(),
                models,
                amounts,
                autostart,
                settings,
                log,
                restart,
                quit,
            })
        });
        // Wake the UI thread immediately on any tray menu click instead of polling every 200 ms.
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(|event: MenuEvent| {
            let id = event.id;
            PENDING_MENU_IDS.lock().unwrap_or_else(|e| e.into_inner()).push(id);
            notify();
        })));
        notify();
        Ok(Tray)
    }
}

static PENDING_MENU_IDS: Mutex<Vec<tray_icon::menu::MenuId>> = Mutex::new(Vec::new());

impl State {
    fn update(&mut self) {
        if let Some(text) = STATUS.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.status.set_text(&text);
            let _ = self.tray.set_tooltip(Some(format!("Tabwise · {text}")));
        }
        let app = LAST_APP.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if app != self.app {
            self.app = app;
            let config = self.engine.config();
            self.app_off.set_enabled(!self.app.is_empty());
            self.app_off.set_text(if self.app.is_empty() { "Uit in deze app".to_string() } else { format!("Uit in {}", self.app) });
            self.app_off.set_checked(config.app_disabled(&self.app));
        }
        let ids: Vec<_> = std::mem::take(&mut *PENDING_MENU_IDS.lock().unwrap_or_else(|e| e.into_inner()));
        for id in &ids {
            self.handle(id);
        }
    }

    fn handle(&mut self, id: &tray_icon::menu::MenuId) {
        if id == self.enabled.id() {
            let on = self.enabled.is_checked();
            self.engine.update_config(|c| c.enabled = on);
        } else if id == self.app_off.id() {
            let (app, off) = (self.app.clone(), self.app_off.is_checked());
            self.engine.update_config(|c| {
                c.disabled_apps.retain(|a| !a.eq_ignore_ascii_case(&app));
                if off {
                    c.disabled_apps.push(app);
                }
            });
        } else if let Some((value, _)) = self.amounts.iter().find(|(_, item)| item.id() == id) {
            let value = *value;
            for (v, item) in &self.amounts {
                item.set_checked(*v == value);
            }
            self.engine.update_config(|c| c.eagerness = value);
        } else if id == self.autostart.id() {
            autostart::set(self.autostart.is_checked());
        } else if id == self.settings.id() {
            open_in_notepad(&self.engine.config_path());
        } else if id == self.log.id() {
            open_in_notepad(&tabwise_engine::paths::log_file());
        } else if id == self.restart.id() {
            self.engine.restart();
        } else if id == self.quit.id() {
            unsafe { PostQuitMessage(0) };
        } else if let Some((model, _)) = self.models.iter().find(|(_, item)| item.id() == id) {
            let model = model.clone();
            for (m, item) in &self.models {
                item.set_checked(*m == model);
            }
            self.engine.update_config(|c| c.model = model);
        }
        let _ = self.events.send(Event::Settings);
    }
}
