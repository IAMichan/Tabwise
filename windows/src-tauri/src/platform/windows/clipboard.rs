//! The clipboard's text for the prompt (Settings › Style and context › The clipboard). What a password manager marks
//! as secret is never read.

use std::sync::{Mutex, OnceLock};

use windows::core::HSTRING;
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
};

fn secret_formats() -> &'static [u32; 2] {
    static FORMATS: OnceLock<[u32; 2]> = OnceLock::new();
    FORMATS.get_or_init(|| unsafe {
        [
            RegisterClipboardFormatW(&HSTRING::from("ExcludeClipboardContentFromMonitorProcessing")),
            RegisterClipboardFormatW(&HSTRING::from("Clipboard Viewer Ignore")),
        ]
    })
}

/// Password managers mark what they copy with one of these formats, so clipboard history and other readers skip it.
fn clipboard_is_secret() -> bool {
    let formats = secret_formats();
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let secret = formats.iter().any(|&format| format != 0 && IsClipboardFormatAvailable(format).is_ok());
        let _ = CloseClipboard();
        secret
    }
}

/// The text on the clipboard, trimmed; `None` when it is empty, not text, or marked secret.
/// Cached by `GetClipboardSequenceNumber()` so repeated reads of an unchanged clipboard avoid opening it.
pub fn clipboard_text() -> Option<String> {
    static CACHE: Mutex<Option<(u32, Option<String>)>> = Mutex::new(None);
    let seq = unsafe { GetClipboardSequenceNumber() };
    if seq != 0 {
        if let Some((cached_seq, ref text)) = *CACHE.lock().unwrap_or_else(|e| e.into_inner()) {
            if cached_seq == seq {
                return text.clone();
            }
        }
    }
    let value = if clipboard_is_secret() {
        None
    } else {
        arboard::Clipboard::new().ok().and_then(|mut board| board.get_text().ok()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
    };
    if seq != 0 {
        *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((seq, value.clone()));
    }
    value
}
