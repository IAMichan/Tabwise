//! Tabwise on Windows: a tray icon, the keyboard hook, a controller thread that reads the focused field and asks the
//! engine, a worker thread for the model, and the ghost-text window. No web view: it starts in milliseconds and uses a
//! few MB of memory (llama.cpp and the model live in `llama-server`).

mod autostart;
mod controller;
mod field;
mod hook;
mod overlay;
mod tray;

use std::sync::{mpsc, Arc};

use tabwise_engine::{log, Engine};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MessageBoxW, TranslateMessage, MB_ICONINFORMATION, MB_OK, MSG,
};

/// What the controller hears.
#[derive(Debug)]
pub enum Event {
    /// A key that types or moves (not which one).
    Key,
    /// Ctrl/Alt/Win with a key.
    Shortcut,
    AcceptWord,
    AcceptAll,
    Escape,
    Click,
    /// The worker's answer for request `generation`.
    Result {
        generation: u64,
        read: Arc<field::Read>,
        text: Option<String>,
    },
    /// The answer so far, while the model is still writing (whole words only).
    Partial {
        generation: u64,
        read: Arc<field::Read>,
        text: String,
    },
    /// Settings changed from the tray.
    Settings,
}

/// Prints to the terminal Tabwise was started from (the release build has no console of its own).
pub fn attach_console() {
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
}

/// `tabwise ghost-test`: shows the ghost text at a fixed spot for a few seconds (to check the drawing).
pub fn ghost_test() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if let Err(e) = overlay::create() {
        eprintln!("{e}");
        return;
    }
    overlay::show(Some(overlay::Ghost {
        text: " volgende week afronden.".into(),
        caret: field::Rect { x: 300.0, y: 300.0, width: 1.0, height: 30.0 },
        font: None,
        right_edge: None,
    }));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
    unsafe {
        let mut message = MSG::default();
        while std::time::Instant::now() < until {
            while windows::Win32::UI::WindowsAndMessaging::PeekMessageW(
                &mut message,
                None,
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::PM_REMOVE,
            )
            .as_bool()
            {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

fn first_run() -> bool {
    !tabwise_engine::paths::config_file().exists()
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _mutex = CreateMutexW(None, true, w!("Local\\TabwiseNative"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            log!("already running");
            return;
        }
        std::mem::forget(_mutex);
    }
    let first = first_run();
    let engine = Engine::new();
    engine.start();

    if let Err(e) = overlay::create() {
        log!("ghost window: {e}");
        return;
    }
    let (tx, rx) = mpsc::channel::<Event>();
    if let Err(e) = hook::start(tx.clone()) {
        log!("{e}");
    }
    let config = engine.config();
    hook::set_keys(&config.accept_word, &config.accept_all);
    controller::start(engine.clone(), rx, tx.clone());

    let _tray = match tray::Tray::new(engine.clone(), tx) {
        Ok(t) => Some(t),
        Err(e) => {
            log!("tray: {e}");
            None
        }
    };
    if first {
        autostart::set(true);
        std::thread::spawn(|| unsafe {
            MessageBoxW(
                None,
                w!("Tabwise draait nu rechtsonder in het systeemvak.\n\nDe eerste keer downloadt het llama.cpp en een taalmodel (ongeveer 1 GB). Daarna verschijnen suggesties in grijs terwijl je typt:\n\nTab: volgend woord\nShift+Tab: hele suggestie\nEsc: wegdoen\n\nTabwise start voortaan automatisch bij aanmelden (uit te zetten in het menu)."),
                w!("Tabwise"),
                MB_OK | MB_ICONINFORMATION,
            );
        });
    }

    unsafe {
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    log!("Tabwise stopped");
}
