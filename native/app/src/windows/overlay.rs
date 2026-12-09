//! The ghost text: a layered, click-through, always-on-top window without a taskbar button that never takes the focus.
//! Text is drawn with GDI in the field's own font and size and turned into a gray with per-pixel alpha, so it sits on
//! any background. It is left out of screenshots and screen sharing.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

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
static VISIBLE: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<Option<Ghost>>> = Mutex::new(None);

/// Cached GDI resources on the UI thread: avoids recreating `HFONT`, `HDC`, and `DIBSection` on every render, and
/// caches the sampled background luminance per `(foreground_hwnd, caret_y_bucket)` to eliminate 15–40 ms DWM GPU
/// readback stalls (`GetPixel`) on every streamed token and type-through.
struct RenderCache {
    memory_dc: HDC,
    font_key: (String, i32),
    font: HFONT,
    bitmap: HBITMAP,
    bits: *mut u32,
    bmp_w: i32,
    bmp_h: i32,
    bg_cache: Option<(isize, i32, bool, Instant)>,
}

impl RenderCache {
    fn new() -> Self {
        let memory_dc = unsafe { CreateCompatibleDC(None) };
        Self {
            memory_dc,
            font_key: (String::new(), 0),
            font: HFONT::default(),
            bitmap: HBITMAP::default(),
            bits: std::ptr::null_mut(),
            bmp_w: 0,
            bmp_h: 0,
            bg_cache: None,
        }
    }

    fn font_for(&mut self, font: Option<&Font>, caret_height: f64) -> HFONT {
        let pixels = font.map(|f| f.pixels).unwrap_or(caret_height * 0.72).clamp(8.0, 120.0).round() as i32;
        let name = font.map(|f| f.name.as_str()).unwrap_or("Segoe UI");
        if !self.font.0.is_null() && self.font_key.1 == pixels && self.font_key.0 == name {
            return self.font;
        }
        unsafe {
            if !self.font.0.is_null() {
                let _ = DeleteObject(self.font.into());
            }
            let hfont = create_font(name, pixels);
            self.font = hfont;
            self.font_key.0.clear();
            self.font_key.0.push_str(name);
            self.font_key.1 = pixels;
            hfont
        }
    }

    fn ensure_bitmap(&mut self, width: i32, height: i32) -> bool {
        if !self.bitmap.0.is_null() && self.bmp_w >= width && self.bmp_h >= height {
            return true;
        }
        let new_w = width.max(self.bmp_w).max(256);
        let new_h = height.max(self.bmp_h).max(64);
        unsafe {
            if !self.bitmap.0.is_null() {
                let _ = DeleteObject(self.bitmap.into());
                self.bitmap = HBITMAP::default();
                self.bits = std::ptr::null_mut();
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: new_w,
                    biHeight: -new_h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(self.memory_dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                return false;
            };
            self.bitmap = bitmap;
            self.bits = bits as *mut u32;
            self.bmp_w = new_w;
            self.bmp_h = new_h;
            true
        }
    }

    fn dark_background(&mut self, screen: HDC, caret: &Rect) -> bool {
        let fg = unsafe { GetForegroundWindow().0 as isize };
        let y_bucket = (caret.y as i32) / 64;
        if let Some((cached_fg, cached_y, dark, at)) = self.bg_cache {
            if cached_fg == fg && cached_y == y_bucket && at.elapsed() < Duration::from_secs(2) {
                return dark;
            }
        }
        // Sample just left of the caret when possible so an already-visible ghost window never alters the pixel.
        let x = (caret.x - 4.0).max(0.0) as i32;
        let y = (caret.y + caret.height / 2.0) as i32;
        let dark = unsafe {
            let color = GetPixel(screen, x, y);
            if color.0 == CLR_INVALID {
                false
            } else {
                let (r, g, b) = (color.0 & 0xFF, (color.0 >> 8) & 0xFF, (color.0 >> 16) & 0xFF);
                (r * 299 + g * 587 + b * 114) / 1000 < 110
            }
        };
        self.bg_cache = Some((fg, y_bucket, dark, Instant::now()));
        dark
    }
}

thread_local! {
    static CACHE: RefCell<Option<RenderCache>> = const { RefCell::new(None) };
    static MEASURE_CACHE: RefCell<Option<(HDC, String, i32, HFONT)>> = const { RefCell::new(None) };
}

/// Shows `ghost` (or hides the ghost text) from any thread.
pub fn show(ghost: Option<Ghost>) {
    let want_visible = ghost.as_ref().is_some_and(|g| !g.text.is_empty());
    if !want_visible && !VISIBLE.load(Ordering::Acquire) {
        return;
    }
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(ghost);
    let hwnd = WINDOW.load(Ordering::Acquire);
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
                _ => {
                    if VISIBLE.swap(false, Ordering::AcqRel) {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    }
                }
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
        WINDOW.store(hwnd.0 as isize, Ordering::Release);
    }
    Ok(())
}

unsafe fn create_font(name: &str, pixels: i32) -> HFONT {
    let face = HSTRING::from(name);
    CreateFontW(
        -pixels,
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

/// How wide `text` is in the field's font, in pixels (to move the ghost along after words are taken).
/// Reuses a thread-local memory DC and `HFONT` on the controller thread.
pub fn text_width(text: &str, font: Option<&Font>, caret_height: f64) -> f64 {
    let pixels = font.map(|f| f.pixels).unwrap_or(caret_height * 0.72).clamp(8.0, 120.0).round() as i32;
    let name = font.map(|f| f.name.as_str()).unwrap_or("Segoe UI");
    MEASURE_CACHE.with(|cell| unsafe {
        let mut slot = cell.borrow_mut();
        let entry = slot.get_or_insert_with(|| (CreateCompatibleDC(None), String::new(), 0, HFONT::default()));
        if entry.3 .0.is_null() || entry.2 != pixels || entry.1 != name {
            if !entry.3 .0.is_null() {
                let _ = DeleteObject(entry.3.into());
            }
            entry.3 = create_font(name, pixels);
            entry.1.clear();
            entry.1.push_str(name);
            entry.2 = pixels;
        }
        let old = SelectObject(entry.0, entry.3.into());
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(entry.0, &wide, &mut size);
        SelectObject(entry.0, old);
        size.cx as f64
    })
}

fn render(hwnd: HWND, ghost: &Ghost) {
    CACHE.with(|cell| unsafe {
        let mut slot = cell.borrow_mut();
        let cache = slot.get_or_insert_with(RenderCache::new);
        let caret = ghost.caret;
        let font = cache.font_for(ghost.font.as_ref(), caret.height);
        let memory = cache.memory_dc;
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

        if !cache.ensure_bitmap(width, height) {
            SelectObject(memory, old_font);
            return;
        }
        let stride = cache.bmp_w as usize;
        // Clear only the active top `height` rows of the grow-only DIBSection.
        let active_rows = (height as usize) * stride;
        let data = std::slice::from_raw_parts_mut(cache.bits, active_rows);
        for row in 0..height as usize {
            let row_slice = &mut data[row * stride..row * stride + width as usize];
            row_slice.fill(0);
        }

        let old_bitmap = SelectObject(memory, cache.bitmap.into());
        SetBkMode(memory, TRANSPARENT);
        SetTextColor(memory, COLORREF(0x00FF_FFFF));
        let top = (height - size.cy) / 2;
        let _ = TextOutW(memory, 1, top, &wide);
        let _ = GdiFlush();

        let screen = GetDC(None);
        // White-on-black coverage becomes alpha; the color is a gray that reads on light and dark backgrounds.
        let gray: u32 = if cache.dark_background(screen, &caret) { 0xA8 } else { 0x80 };
        for row in 0..height as usize {
            let row_slice = &mut data[row * stride..row * stride + width as usize];
            for pixel in row_slice.iter_mut() {
                let p = *pixel;
                if p == 0 {
                    continue;
                }
                let r = p & 0xFF;
                let g = (p >> 8) & 0xFF;
                let b = (p >> 16) & 0xFF;
                let cov = r.max(g).max(b);
                let alpha = (cov * 235 + 128) >> 8;
                let c = (gray * alpha + 128) >> 8;
                *pixel = (alpha << 24) | (c << 16) | (c << 8) | c;
            }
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
        if !VISIBLE.swap(true, Ordering::AcqRel) {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }

        SelectObject(memory, old_bitmap);
        SelectObject(memory, old_font);
        ReleaseDC(None, screen);
    });
}
