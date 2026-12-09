//! The keyboard and mouse hooks (`WH_KEYBOARD_LL`, on-demand `WH_MOUSE_LL`) on a thread of their own. They take only
//! the accept keys and Escape, and only while a suggestion is on screen (armed); every other key goes to the app
//! untouched. Which key was pressed is never recorded: the controller only hears "a key", "accept", "Escape" or "a click".

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::Event;

/// `dwExtraInfo` on the keys Tabwise types itself, so the hook lets them through without reporting them.
pub const MARKER: usize = 0x5441_4257; // "TABW"
const WM_SET_MOUSE_HOOK: u32 = WM_APP + 1;

static ARMED: AtomicBool = AtomicBool::new(false);
static WORD_KEY: AtomicU32 = AtomicU32::new(0x09);
static ALL_KEY: AtomicU32 = AtomicU32::new(0x09 | SHIFT);
/// The key whose key-up is swallowed too, after its key-down was.
static SWALLOWED: AtomicU32 = AtomicU32::new(0);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static SINK: OnceLock<Sender<Event>> = OnceLock::new();

pub const SHIFT: u32 = 1 << 16;
pub const CONTROL: u32 = 1 << 17;
pub const ALT: u32 = 1 << 18;

/// "Tab", "Shift+Tab", "Right", "End" as a virtual key with modifier bits; 0 for "" or anything unknown.
pub fn parse_chord(text: &str) -> u32 {
    let mut chord = 0u32;
    let mut key = 0u32;
    for part in text.split('+').map(|p| p.trim().to_lowercase()) {
        match part.as_str() {
            "shift" => chord |= SHIFT,
            "ctrl" | "control" => chord |= CONTROL,
            "alt" => chord |= ALT,
            "tab" => key = 0x09,
            "right" => key = 0x27,
            "end" => key = 0x23,
            "enter" | "return" => key = 0x0D,
            "`" | "backtick" => key = 0xC0,
            _ => return 0,
        }
    }
    if key == 0 {
        0
    } else {
        chord | key
    }
}

pub fn set_keys(word: &str, all: &str) {
    WORD_KEY.store(parse_chord(word), Ordering::Relaxed);
    ALL_KEY.store(parse_chord(all), Ordering::Relaxed);
}

fn sync_mouse_hook(want: bool) {
    let tid = HOOK_THREAD_ID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_SET_MOUSE_HOOK, WPARAM(usize::from(want)), LPARAM(0));
        }
    }
}

pub fn arm(armed: bool) {
    if ARMED.swap(armed, Ordering::AcqRel) != armed {
        sync_mouse_hook(armed);
    }
}

fn down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}

fn is_modifier(vk: u32) -> bool {
    [VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_CAPITAL]
        .iter()
        .any(|k| k.0 as u32 == vk)
}

fn emit(event: Event) {
    if let Some(sink) = SINK.get() {
        let _ = sink.send(event);
    }
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let injected = info.flags.0 & LLKHF_INJECTED.0 != 0;
        if !(injected && info.dwExtraInfo == MARKER) {
            let message = wparam.0 as u32;
            let vk = info.vkCode;
            if message == WM_KEYUP || message == WM_SYSKEYUP {
                if SWALLOWED.load(Ordering::Relaxed) == vk {
                    SWALLOWED.store(0, Ordering::Relaxed);
                    return LRESULT(1);
                }
            } else if (message == WM_KEYDOWN || message == WM_SYSKEYDOWN) && !is_modifier(vk) {
                let alt = info.flags.0 & LLKHF_ALTDOWN.0 != 0;
                let control = down(VK_CONTROL);
                let windows_key = down(VK_LWIN) || down(VK_RWIN);
                if ARMED.load(Ordering::Acquire) {
                    if !windows_key {
                        let chord =
                            vk | if down(VK_SHIFT) { SHIFT } else { 0 } | if control { CONTROL } else { 0 } | if alt { ALT } else { 0 };
                        let event = if chord == WORD_KEY.load(Ordering::Relaxed) {
                            Some(Event::AcceptWord)
                        } else if chord == ALL_KEY.load(Ordering::Relaxed) {
                            Some(Event::AcceptAll)
                        } else if chord == VK_ESCAPE.0 as u32 {
                            Some(Event::Escape)
                        } else {
                            None
                        };
                        if let Some(event) = event {
                            ARMED.store(false, Ordering::Release);
                            sync_mouse_hook(false);
                            SWALLOWED.store(vk, Ordering::Relaxed);
                            emit(event);
                            return LRESULT(1);
                        }
                    }
                    ARMED.store(false, Ordering::Release);
                    sync_mouse_hook(false);
                }
                // Shortcuts (Ctrl+S, Alt+Tab) are not typing: they hide the suggestion without asking for a new one.
                emit(if control || alt || windows_key { Event::Shortcut } else { Event::Key });
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let message = wparam.0 as u32;
        if (message == WM_LBUTTONDOWN || message == WM_RBUTTONDOWN || message == WM_MBUTTONDOWN) && ARMED.swap(false, Ordering::AcqRel) {
            sync_mouse_hook(false);
            emit(Event::Click);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Starts the hooks on their own high-priority thread; they run as long as the app.
/// `WH_MOUSE_LL` is only installed while a suggestion is armed (zero mouse-move overhead otherwise).
pub fn start(sink: Sender<Event>) -> Result<(), String> {
    let _ = SINK.set(sink);
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::Builder::new()
        .name("tabwise-hook".into())
        .spawn(move || unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let module = GetModuleHandleW(None).ok().map(|m| m.into());
            let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
            if let Err(e) = keyboard {
                let _ = tx.send(Err(format!("keyboard hook: {e}")));
                return;
            }
            HOOK_THREAD_ID.store(GetCurrentThreadId(), Ordering::Release);
            let _ = tx.send(Ok(()));
            let mut mouse: Option<HHOOK> = None;
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                if message.message == WM_SET_MOUSE_HOOK {
                    let want = message.wParam.0 != 0;
                    if want && mouse.is_none() {
                        mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0).ok();
                    } else if !want {
                        if let Some(h) = mouse.take() {
                            let _ = UnhookWindowsHookEx(h);
                        }
                    }
                }
            }
            if let Some(h) = mouse {
                let _ = UnhookWindowsHookEx(h);
            }
        })
        .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords() {
        assert_eq!(parse_chord("Tab"), 0x09);
        assert_eq!(parse_chord("Shift+Tab"), 0x09 | SHIFT);
        assert_eq!(parse_chord("ctrl + right"), 0x27 | CONTROL);
        assert_eq!(parse_chord(""), 0);
        assert_eq!(parse_chord("Shift+Q"), 0);
    }
}
