//! The ghost text: a layered, click-through, always-on-top window without a taskbar button that never takes the focus.
//! Text is drawn with GDI in the field's own font and size and turned into a gray with per-pixel alpha, so it sits on
//! any background. It is left out of screenshots and screen sharing.

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::field::{Font, Rect};

pub const WM_GHOST: u32 = WM_APP + 1;

#[derive(Debug, Clone)]
pub struct Ghost {
    pub text: String,
    pub caret: Rect,
    pub font: Option<Font>,
    /// The right edge of the field: the ghost never runs past it.
    pub right_edge: Option<f64>,
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static PENDING: Mutex<Option<Option<Ghost>>> = Mutex::new(None);

/// Shows `ghost` (or hides the ghost text) from any thread.
pub fn show(ghost: Option<Ghost>) {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(ghost);
    let hwnd = WINDOW.load(Ordering::SeqCst);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_GHOST, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_GHOST {
        let pending = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(ghost) = pending {
            match ghost {
                Some(g) if !g.text.is_empty() => render(hwnd, &g),
                _ => unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                },
            }
        }
        return LRESULT(0);
    }
    if message == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Creates the window on the calling (UI) thread.
pub fn create() -> Result<(), String> {
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: w!("TabwiseGhost"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("TabwiseGhost"),
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        // TABWISE_CAPTURE=1 keeps it in screenshots (for testing and screen recordings of Tabwise itself).
        if std::env::var_os("TABWISE_CAPTURE").is_none() {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);
    }
    Ok(())
}

/// Whether the screen right of the cursor is dark (a dark theme), so the ghost gets a lighter gray.
fn dark_background(caret: &Rect) -> bool {
    unsafe {
        let dc = GetDC(None);
        let x = (caret.x + caret.width + 8.0) as i32;
        let y = (caret.y + caret.height / 2.0) as i32;
        let color = GetPixel(dc, x, y);
        ReleaseDC(None, dc);
        if color.0 == CLR_INVALID {
            return false;
        }
        let (r, g, b) = (color.0 & 0xFF, (color.0 >> 8) & 0xFF, (color.0 >> 16) & 0xFF);
        (r * 299 + g * 587 + b * 114) / 1000 < 110
    }
}

fn make_font(font: Option<&Font>, caret_height: f64) -> HFONT {
    let pixels = font.map(|f| f.pixels).unwrap_or(caret_height * 0.72).clamp(8.0, 120.0);
    let name = font.map(|f| f.name.clone()).unwrap_or_else(|| "Segoe UI".into());
    let face = HSTRING::from(name);
    unsafe {
        CreateFontW(
            -(pixels.round() as i32),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

/// How wide `text` is in the field's font, in pixels (to move the ghost along after words are taken).
pub fn text_width(text: &str, font: Option<&Font>, caret_height: f64) -> f64 {
    unsafe {
        let hfont = make_font(font, caret_height);
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, hfont.into());
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        SelectObject(dc, old);
        let _ = DeleteObject(hfont.into());
        let _ = DeleteDC(dc);
        size.cx as f64
    }
}

fn render(hwnd: HWND, ghost: &Ghost) {
    unsafe {
        let caret = ghost.caret;
        let font = make_font(ghost.font.as_ref(), caret.height);
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let old_font = SelectObject(memory, font.into());
        let wide: Vec<u16> = ghost.text.encode_utf16().collect();
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(memory, &wide, &mut size);
        let mut width = size.cx + 4;
        if let Some(edge) = ghost.right_edge {
            let room = (edge - caret.x - 2.0) as i32;
            if room > 30 {
                width = width.min(room);
            }
        }
        let height = size.cy.max(caret.height.round() as i32).max(1);
        let width = width.max(1);

        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            SelectObject(memory, old_font);
            let _ = DeleteObject(font.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            return;
        };
        let old_bitmap = SelectObject(memory, bitmap.into());
        SetBkMode(memory, TRANSPARENT);
        SetTextColor(memory, COLORREF(0x00FF_FFFF));
        let top = (height - size.cy) / 2;
        let _ = TextOutW(memory, 1, top, &wide);
        let _ = GdiFlush();

        // White-on-black coverage becomes alpha; the color is a gray that reads on light and dark backgrounds.
        let gray: u32 = if dark_background(&caret) { 0xA8 } else { 0x80 };
        let count = (width * height) as usize;
        let data = std::slice::from_raw_parts_mut(bits as *mut u32, count);
        for pixel in data.iter_mut() {
            let r = *pixel & 0xFF;
            let g = (*pixel >> 8) & 0xFF;
            let b = (*pixel >> 16) & 0xFF;
            let alpha = r.max(g).max(b) * 235 / 255;
            let c = gray * alpha / 255;
            *pixel = (alpha << 24) | (c << 16) | (c << 8) | c;
        }

        let x = (caret.x + caret.width.min(2.0)).round() as i32;
        let y = (caret.y + (caret.height - height as f64) / 2.0).round() as i32;
        let destination = POINT { x, y };
        let source = POINT { x: 0, y: 0 };
        let window_size = SIZE { cx: width, cy: height };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(
            hwnd,
            Some(screen),
            Some(&destination),
            Some(&window_size),
            Some(memory),
            Some(&source),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);

        SelectObject(memory, old_bitmap);
        SelectObject(memory, old_font);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
    }
}
