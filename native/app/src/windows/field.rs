//! The focused field through UI Automation (`TextPattern2`/`TextPattern`, `ValuePattern` as a fallback): the text
//! around the cursor, where the cursor is, and the font it is written in. Typing goes through `SendInput` with Unicode
//! key events (never the clipboard). Password fields, elevated apps, Tabwise itself and the secure desktop are skipped.
//!
//! Taken from Tabwise for Windows (`src-tauri/src/platform/windows/autocomplete.rs`).

use std::cell::RefCell;
use std::collections::HashMap;

use tabwise_engine::Field;
use windows::core::{BOOL, BSTR, HSTRING, PWSTR};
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

const BEFORE_LIMIT: i32 = 4_000;
const AFTER_LIMIT: i32 = 200;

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

pub fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

thread_local! {
    static AUTOMATION: RefCell<Option<IUIAutomation>> = const { RefCell::new(None) };
    static APPS: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
}

fn automation() -> Option<IUIAutomation> {
    AUTOMATION.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            com();
            *slot = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() };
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
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size).is_ok();
        let _ = CloseHandle(handle);
        ok.then(|| String::from_utf16_lossy(&buf[..size as usize]))
    }
}

/// The program's file name ("OUTLOOK.EXE" → "outlook.exe" stays as Windows reports it), cached per process.
fn app_name(pid: u32) -> String {
    APPS.with(|cell| {
        cell.borrow_mut()
            .entry(pid)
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

/// The input desktop is not the normal one: a UAC prompt or the lock screen.
fn secure_desktop() -> bool {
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
        let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        !ok || !String::from_utf16_lossy(&name[..len]).eq_ignore_ascii_case("Default")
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

/// Whether the app runs with more rights than Tabwise: Windows then blocks reading it and typing into it.
fn more_rights_than_us(pid: u32) -> bool {
    if token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false) {
        return false;
    }
    ELEVATED.with(|cell| {
        *cell.borrow_mut().entry(pid).or_insert_with(|| unsafe {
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
fn caret_rect(caret: &IUIAutomationTextRange) -> Option<Rect> {
    unsafe {
        if let Some(rect) = caret.GetBoundingRectangles().ok().map(rectangles).and_then(|r| r.into_iter().next()) {
            if rect.height > 0.0 {
                return Some(Rect { width: rect.width.max(1.0), ..rect });
            }
        }
        let previous = caret.Clone().ok()?;
        previous.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1).ok()?;
        let rect = previous.GetBoundingRectangles().ok().map(rectangles)?.into_iter().last()?;
        (rect.height > 0.0).then_some(Rect { x: rect.x + rect.width, y: rect.y, width: 1.0, height: rect.height })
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
fn font_at(caret: &IUIAutomationTextRange, at: Rect) -> Option<Font> {
    unsafe {
        let range = caret.Clone().ok()?;
        let _ = range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1);
        let name = range.GetAttributeValue(UIA_FontNameAttributeId).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| b.to_string());
        let points = range.GetAttributeValue(UIA_FontSizeAttributeId).ok().and_then(|v| f64::try_from(&v).ok());
        let pixels = points.filter(|p| *p > 3.0 && *p < 200.0).map(|p| p * dpi_at(at.x, at.y) / 72.0)?;
        Some(Font { name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| "Segoe UI".into()), pixels })
    }
}

fn line_rest(text: &str) -> String {
    text.split(['\n', '\r', '\u{2028}', '\u{2029}', '\u{0B}']).next().unwrap_or("").to_string()
}

pub fn read() -> Result<Read, Skip> {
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
    let automation = automation().ok_or(Skip::NoField)?;
    unsafe {
        let element = automation.GetFocusedElement().map_err(|_| Skip::NoField)?;
        if element.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(true) {
            return Err(Skip::Password);
        }
        let value = element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok();
        if value.as_ref().is_some_and(|v| v.CurrentIsReadOnly().map(|b| b.as_bool()).unwrap_or(true)) {
            return Err(Skip::NoField);
        }
        let kind = element.CurrentControlType().unwrap_or(UIA_CustomControlTypeId);
        let editable_document = kind != UIA_DocumentControlTypeId
            || value.is_some()
            || element.GetCurrentPropertyValue(UIA_IsTextEditPatternAvailablePropertyId).is_ok_and(|v| bool::try_from(&v).unwrap_or(false));
        let bounds = element.CurrentBoundingRectangle().ok().map(|r| Rect {
            x: r.left as f64,
            y: r.top as f64,
            width: (r.right - r.left) as f64,
            height: (r.bottom - r.top) as f64,
        });
        let mut result =
            Read { field: Field { app: app_name(pid), title: title(hwnd), ..Default::default() }, bounds, ..Default::default() };

        let text2 = element.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id).ok();
        let text = element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok();
        if let (Some(pattern), true) = (text.as_ref(), editable_document) {
            let selection = pattern.GetSelection().ok();
            let first = selection.as_ref().and_then(|s| (s.Length().unwrap_or(0) > 0).then(|| s.GetElement(0).ok()).flatten());
            result.field.has_selection = first.as_ref().is_some_and(|r| r.GetText(2).map(|t| !t.is_empty()).unwrap_or(false));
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
                let _ = before.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -BEFORE_LIMIT);
                result.field.before = before.GetText(BEFORE_LIMIT + 10).map(|t| t.to_string()).unwrap_or_default();
            }
            if let Ok(after) = caret.Clone() {
                let _ = after.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &caret, TextPatternRangeEndpoint_End);
                let _ = after.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, AFTER_LIMIT);
                result.field.after = line_rest(&after.GetText(AFTER_LIMIT).map(|t| t.to_string()).unwrap_or_default());
            }
            result.caret = caret_rect(&caret).or_else(|| win32_caret(hwnd));
            if let Some(at) = result.caret {
                result.font = font_at(&caret, at);
            }
        } else if let Some(value) = value {
            // No text pattern: the whole value, with the cursor taken to be at its end.
            let text = value.CurrentValue().map(|v| v.to_string()).unwrap_or_default();
            let count = text.chars().count();
            result.field.before = text.chars().skip(count.saturating_sub(BEFORE_LIMIT as usize)).collect();
            result.caret = win32_caret(hwnd);
        } else {
            return Err(Skip::NoField);
        }
        result.field.before = normalize(&result.field.before);
        result.field.after = normalize(&result.field.after);
        Ok(result)
    }
}

/// The same text the same way from every app: Word and Outlook end lines with "\r", others "\r\n"; Chromium and
/// Electron report a space at the end of an editable as a no-break space and add zero-width characters around
/// formatting. Without this, the text read again after a key would not match the text a suggestion was made for.
pub fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\r' => Some('\n'),
            '\u{a0}' | '\u{202f}' | '\u{2007}' => Some(' '),
            '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{fffc}' => None,
            c => Some(c),
        })
        .collect()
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
    let mut inputs: Vec<INPUT> = Vec::new();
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
