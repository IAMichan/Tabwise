//! The focused field through UI Automation (`TextPattern2`/`TextPattern`, `ValuePattern` as a fallback): the text
//! around the cursor, where the cursor is, and the font it is written in. Typing goes through `SendInput` with Unicode
//! key events (never the clipboard). Password fields, elevated apps, Tabwise itself and the secure desktop are skipped.
//!
//! Taken from Tabwise for Windows (`src-tauri/src/platform/windows/autocomplete.rs`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use tabwise_engine::config::Config;
use tabwise_engine::Field;
use windows::core::{Interface, BOOL, BSTR, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, POINT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, UOI_NAME,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, GUITHREADINFO,
};

use super::hook::MARKER;

const AFTER_LIMIT: i32 = 48;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Font {
    pub name: String,
    /// Height in physical pixels.
    pub pixels: f64,
}

/// What is read from the focused field.
#[derive(Debug, Clone, Default)]
pub struct Read {
    pub field: Field,
    /// The foreground window it was read in.
    pub window: isize,
    pub caret: Option<Rect>,
    pub bounds: Option<Rect>,
    pub font: Option<Font>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    NoField,
    Password,
    Elevated,
    OwnApp,
    SecureDesktop,
}

/// The window that has the focus now, as in [`Read::window`].
pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

pub fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

thread_local! {
    static AUTOMATION: RefCell<Option<(IUIAutomation, IUIAutomationCacheRequest)>> = const { RefCell::new(None) };
    static APPS: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
}

fn automation() -> Option<(IUIAutomation, IUIAutomationCacheRequest)> {
    AUTOMATION.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            com();
            if let Ok(auto) = unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) } {
                if let Ok(req) = unsafe { auto.CreateCacheRequest() } {
                    unsafe {
                        let _ = req.AddProperty(UIA_IsPasswordPropertyId);
                        let _ = req.AddProperty(UIA_ControlTypePropertyId);
                        let _ = req.AddProperty(UIA_BoundingRectanglePropertyId);
                        let _ = req.AddProperty(UIA_IsTextEditPatternAvailablePropertyId);
                        let _ = req.AddProperty(UIA_ValueIsReadOnlyPropertyId);
                        let _ = req.AddPattern(UIA_ValuePatternId);
                        let _ = req.AddPattern(UIA_TextPattern2Id);
                        let _ = req.AddPattern(UIA_TextPatternId);
                    }
                    *slot = Some((auto, req));
                }
            }
        }
        slot.clone()
    })
}

fn title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size).is_ok();
        let _ = CloseHandle(handle);
        ok.then(|| String::from_utf16_lossy(&buf[..size as usize]))
    }
}

/// The program's file name ("OUTLOOK.EXE" → "outlook.exe" stays as Windows reports it), cached per process.
fn app_name(pid: u32) -> String {
    APPS.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.len() > 256 {
            map.clear();
        }
        map.entry(pid)
            .or_insert_with(|| {
                exe_path(pid)
                    .and_then(|p| std::path::Path::new(&p).file_name().map(|f| f.to_string_lossy().to_string()))
                    .unwrap_or_default()
            })
            .clone()
    })
}

/// The name in a program's version information ("Google Chrome").
#[allow(dead_code)]
pub fn display_name(path: &str) -> Option<String> {
    unsafe {
        let wide = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&wide, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&wide, None, size, data.as_mut_ptr() as *mut _).ok()?;
        let mut pointer = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(data.as_ptr() as *const _, &HSTRING::from("\\VarFileInfo\\Translation"), &mut pointer, &mut len).as_bool()
            || len < 4
        {
            return None;
        }
        let words = std::slice::from_raw_parts(pointer as *const u16, 2);
        let key = format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", words[0], words[1]);
        if !VerQueryValueW(data.as_ptr() as *const _, &HSTRING::from(key), &mut pointer, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text = std::slice::from_raw_parts(pointer as *const u16, len as usize);
        let name = String::from_utf16_lossy(text).trim_end_matches('\0').trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

/// The input desktop is not the normal one: a UAC prompt or the lock screen. Zero-allocation UTF-16 compare.
fn secure_desktop() -> bool {
    const DEFAULT_UTF16: [u16; 7] = [b'd' as u16, b'e' as u16, b'f' as u16, b'a' as u16, b'u' as u16, b'l' as u16, b't' as u16];
    unsafe {
        let Ok(desk) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) else { return true };
        let mut name = [0u16; 64];
        let mut needed = 0u32;
        let ok = GetUserObjectInformationW(
            HANDLE(desk.0),
            UOI_NAME,
            Some(name.as_mut_ptr() as *mut _),
            (name.len() * 2) as u32,
            Some(&mut needed),
        )
        .is_ok();
        let _ = CloseDesktop(desk);
        if !ok {
            return true;
        }
        let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        if len != DEFAULT_UTF16.len() {
            return true;
        }
        !name[..len].iter().zip(DEFAULT_UTF16).all(|(&a, b)| a <= 0x7F && (a as u8).to_ascii_lowercase() as u16 == b)
    }
}

fn token_elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok.then_some(elevation.TokenIsElevated != 0)
    }
}

thread_local! {
    static ELEVATED: RefCell<HashMap<u32, bool>> = RefCell::new(HashMap::new());
}

fn self_elevated() -> bool {
    static OURS: OnceLock<bool> = OnceLock::new();
    *OURS.get_or_init(|| token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false))
}

/// Whether the app runs with more rights than Tabwise: Windows then blocks reading it and typing into it.
fn more_rights_than_us(pid: u32) -> bool {
    if self_elevated() {
        return false;
    }
    ELEVATED.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.len() > 256 {
            map.clear();
        }
        *map.entry(pid).or_insert_with(|| unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(handle) => {
                    let elevated = token_elevated(handle);
                    let _ = CloseHandle(handle);
                    elevated.unwrap_or(true)
                }
                Err(_) => true,
            }
        })
    })
}

fn rectangles(array: *mut SAFEARRAY) -> Vec<Rect> {
    if array.is_null() {
        return vec![];
    }
    let mut result = Vec::new();
    unsafe {
        let lower = SafeArrayGetLBound(array, 1).unwrap_or(0);
        let upper = SafeArrayGetUBound(array, 1).unwrap_or(-1);
        let count = (upper - lower + 1).max(0) as usize;
        let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
        if count >= 4 && SafeArrayAccessData(array, &mut data).is_ok() {
            let values = std::slice::from_raw_parts(data as *const f64, count);
            for chunk in values.as_chunks::<4>().0 {
                result.push(Rect { x: chunk[0], y: chunk[1], width: chunk[2], height: chunk[3] });
            }
            let _ = SafeArrayUnaccessData(array);
        }
        let _ = SafeArrayDestroy(array);
    }
    result
}

/// Where the cursor is: the caret range's own rectangle, or the right edge of the character before it.
/// Also returns the 1-char-back range when created so `font_at` can reuse it without another Clone + MoveEndpoint IPC.
fn caret_rect(caret: &IUIAutomationTextRange) -> (Option<Rect>, Option<IUIAutomationTextRange>) {
    unsafe {
        if let Some(rect) = caret.GetBoundingRectangles().ok().map(rectangles).and_then(|r| r.into_iter().next()) {
            if rect.height > 0.0 {
                return (Some(Rect { width: rect.width.max(1.0), ..rect }), None);
            }
        }
        let Ok(previous) = caret.Clone() else { return (None, None) };
        if previous.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1).is_err() {
            return (None, None);
        }
        let rect = previous
            .GetBoundingRectangles()
            .ok()
            .map(rectangles)
            .and_then(|r| r.into_iter().last())
            .filter(|r| r.height > 0.0)
            .map(|r| Rect { x: r.x + r.width, y: r.y, width: 1.0, height: r.height });
        (rect, Some(previous))
    }
}

/// The classic Win32 caret of the foreground thread (Notepad, edit controls).
fn win32_caret(hwnd: HWND) -> Option<Rect> {
    unsafe {
        let thread = GetWindowThreadProcessId(hwnd, None);
        let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        if info.hwndCaret.0.is_null() {
            return None;
        }
        let mut point = POINT { x: info.rcCaret.left, y: info.rcCaret.top };
        if !ClientToScreen(info.hwndCaret, &mut point).as_bool() {
            return None;
        }
        let height = (info.rcCaret.bottom - info.rcCaret.top) as f64;
        (height > 0.0).then_some(Rect { x: point.x as f64, y: point.y as f64, width: 1.0, height })
    }
}

fn dpi_at(x: f64, y: f64) -> f64 {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: x as i32, y: y as i32 }, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() {
            dx as f64
        } else {
            96.0
        }
    }
}

/// The font of the character before the cursor.
fn font_at(caret: &IUIAutomationTextRange, previous: Option<&IUIAutomationTextRange>, at: Rect) -> Option<Font> {
    unsafe {
        let owned;
        let range = match previous {
            Some(prev) => prev,
            None => {
                owned = caret.Clone().ok()?;
                let _ = owned.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1);
                &owned
            }
        };
        let name = range.GetAttributeValue(UIA_FontNameAttributeId).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| b.to_string());
        let points = range.GetAttributeValue(UIA_FontSizeAttributeId).ok().and_then(|v| f64::try_from(&v).ok());
        let pixels = points.filter(|p| *p > 3.0 && *p < 200.0).map(|p| p * dpi_at(at.x, at.y) / 72.0)?;
        Some(Font { name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| "Segoe UI".into()), pixels })
    }
}

fn line_rest(text: &str) -> String {
    text.split(['\n', '\r', '\u{2028}', '\u{2029}', '\u{0B}']).next().unwrap_or("").to_string()
}

pub fn read(config: &Config) -> Result<Read, Skip> {
    read_inner(config, false)
}

/// Lightweight read for Tab-accept verification: skips `after`, `caret_rect`, `font_at` and `title` (~12 fewer UIA IPCs).
pub fn read_before_only(config: &Config) -> Result<Read, Skip> {
    read_inner(config, true)
}

fn read_inner(config: &Config, before_only: bool) -> Result<Read, Skip> {
    if !config.enabled {
        return Err(Skip::NoField);
    }
    if secure_desktop() {
        return Err(Skip::SecureDesktop);
    }
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return Err(Skip::NoField);
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == std::process::id() {
        return Err(Skip::OwnApp);
    }
    if more_rights_than_us(pid) {
        return Err(Skip::Elevated);
    }
    let app = app_name(pid);
    // Remember last app for the tray menu's "Off in …" even when disabled, then skip all UIA IPCs if disabled.
    super::tray::set_last_app(&app);
    if config.app_disabled(&app) {
        return Err(Skip::NoField);
    }
    let before_limit = if before_only { 256 } else { (config.context_chars + 300).clamp(600, 8_300) as i32 };
    let (automation, cache_req) = automation().ok_or(Skip::NoField)?;
    unsafe {
        let element = automation.GetFocusedElementBuildCache(&cache_req).map_err(|_| Skip::NoField)?;
        if element.CachedIsPassword().map(|b| b.as_bool()).unwrap_or(true) {
            return Err(Skip::Password);
        }
        let value = element.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok();
        if value.is_some()
            && element.GetCachedPropertyValue(UIA_ValueIsReadOnlyPropertyId).map(|v| bool::try_from(&v).unwrap_or(true)).unwrap_or(true)
        {
            return Err(Skip::NoField);
        }
        let kind = element.CachedControlType().unwrap_or(UIA_CustomControlTypeId);
        let editable_document = kind != UIA_DocumentControlTypeId
            || value.is_some()
            || element.GetCachedPropertyValue(UIA_IsTextEditPatternAvailablePropertyId).is_ok_and(|v| bool::try_from(&v).unwrap_or(false));
        let text2 = element.GetCachedPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id).ok();
        let text = text2
            .as_ref()
            .and_then(|p2| p2.cast::<IUIAutomationTextPattern>().ok())
            .or_else(|| element.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok());
        if !(editable_document && text.is_some()) && value.is_none() {
            return Err(Skip::NoField);
        }

        let bounds = if before_only {
            None
        } else {
            element.CachedBoundingRectangle().ok().map(|r| Rect {
                x: r.left as f64,
                y: r.top as f64,
                width: (r.right - r.left) as f64,
                height: (r.bottom - r.top) as f64,
            })
        };
        let window_title = if before_only { String::new() } else { title(hwnd) };
        let mut result =
            Read { field: Field { app, title: window_title, ..Default::default() }, window: hwnd.0 as isize, bounds, ..Default::default() };

        if let (Some(pattern), true) = (text.as_ref(), editable_document) {
            let selection = pattern.GetSelection().ok();
            let first = selection.as_ref().and_then(|s| (s.Length().unwrap_or(0) > 0).then(|| s.GetElement(0).ok()).flatten());
            result.field.has_selection = first.as_ref().is_some_and(|r| r.GetText(2).map(|t| !t.is_empty()).unwrap_or(false));
            if result.field.has_selection {
                return Ok(result);
            }
            let caret = match text2.as_ref() {
                Some(p2) => {
                    let mut active = BOOL(0);
                    p2.GetCaretRange(&mut active).ok().or(first)
                }
                None => first,
            };
            let caret = caret.ok_or(Skip::NoField)?;
            if let Ok(before) = caret.Clone() {
                let _ = before.MoveEndpointByRange(TextPatternRangeEndpoint_End, &caret, TextPatternRangeEndpoint_Start);
                let _ = before.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -before_limit);
                result.field.before = before.GetText(before_limit + 10).map(|t| t.to_string()).unwrap_or_default();
            }
            if !before_only {
                if let Ok(after) = caret.Clone() {
                    let _ = after.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &caret, TextPatternRangeEndpoint_End);
                    let _ = after.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, AFTER_LIMIT);
                    result.field.after = line_rest(&after.GetText(AFTER_LIMIT).map(|t| t.to_string()).unwrap_or_default());
                }
                let (rect, previous_range) = caret_rect(&caret);
                result.caret = rect.or_else(|| win32_caret(hwnd));
                if let Some(at) = result.caret {
                    result.font = font_at(&caret, previous_range.as_ref(), at);
                }
            }
        } else if let Some(value) = value {
            // No text pattern: the whole value, with the cursor taken to be at its end.
            let text = value.CurrentValue().map(|v| v.to_string()).unwrap_or_default();
            let count = text.chars().count();
            result.field.before = text.chars().skip(count.saturating_sub(before_limit as usize)).collect();
            if !before_only {
                result.caret = win32_caret(hwnd);
            }
        } else {
            return Err(Skip::NoField);
        }
        result.field.before = normalize(&result.field.before);
        if !result.field.after.is_empty() {
            result.field.after = normalize(&result.field.after);
        }
        Ok(result)
    }
}

/// The same text the same way from every app: Word and Outlook end lines with "\r", others "\r\n"; Chromium and
/// Electron report a space at the end of an editable as a no-break space and add zero-width characters around
/// formatting. Single-pass with fast return when clean.
pub fn normalize(text: &str) -> String {
    let needs_norm = text.chars().any(|c| {
        matches!(c, '\r' | '\u{a0}' | '\u{202f}' | '\u{2007}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{fffc}')
    });
    if !needs_norm {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            }
            '\u{a0}' | '\u{202f}' | '\u{2007}' => out.push(' '),
            '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{fffc}' => {}
            other => out.push(other),
        }
    }
    out
}

fn key_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: MARKER } },
    }
}

/// Presses and releases one key (a virtual key code), marked as Tabwise's own so the hook lets it through.
pub fn send_key(vk: u16) -> Result<(), String> {
    if vk == 0 {
        return Ok(());
    }
    let inputs = [key_input(vk, 0, KEYBD_EVENT_FLAGS(0)), key_input(vk, 0, KEYEVENTF_KEYUP)];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent == 2 {
        Ok(())
    } else {
        Err("SendInput failed".into())
    }
}

/// Types `text` as Unicode key events in one `SendInput`, marked as Tabwise's own.
pub fn type_text(text: &str) -> Result<(), String> {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        inputs.push(key_input(0, unit, KEYEVENTF_UNICODE));
        inputs.push(key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err("Windows did not let Tabwise type (an app with more rights has the focus)".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_of_line() {
        assert_eq!(line_rest("abc\ndef"), "abc");
        assert_eq!(line_rest(""), "");
    }
}
