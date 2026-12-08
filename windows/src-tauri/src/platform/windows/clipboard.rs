//! The clipboard's text for the prompt (Settings › Style and context › The clipboard). What a password manager marks
//! as secret is never read.

use windows::core::HSTRING;
use windows::Win32::System::DataExchange::{CloseClipboard, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW};

/// Password managers mark what they copy with one of these formats, so clipboard history and other readers skip it.
fn clipboard_is_secret() -> bool {
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let secret = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"].iter().any(|name| {
            let format = RegisterClipboardFormatW(&HSTRING::from(*name));
            format != 0 && IsClipboardFormatAvailable(format).is_ok()
        });
        let _ = CloseClipboard();
        secret
    }
}

/// The text on the clipboard, trimmed; `None` when it is empty, not text, or marked secret.
pub fn clipboard_text() -> Option<String> {
    if clipboard_is_secret() {
        return None;
    }
    let mut board = arboard::Clipboard::new().ok()?;
    board.get_text().ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}
