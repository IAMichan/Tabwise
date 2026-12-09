//! The website being typed on, for per-website rules: the host of the active tab, read from the browser window
//! through UI Automation (the part of Nook's Windows browser reader autocomplete uses).

use std::cell::RefCell;
use std::time::{Duration, Instant};

use autocomplete_core::autocomplete::prefs::clean_site;
use autocomplete_core::browser::{match_browser, normalize_url};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

struct SiteCache {
    hwnd: isize,
    title: String,
    site: Option<String>,
    at: Instant,
}

thread_local! {
    static CACHE: RefCell<Option<SiteCache>> = const { RefCell::new(None) };
}

/// Host name of the active tab in a browser window (e.g. `"mail.google.com"`). Returns `None` immediately for apps
/// that are not browsers, caches per `(hwnd, window_title)` for 3 s, and walks up from `focused` before falling back
/// to expensive full-window descendant tree walks.
pub(super) fn focused_site(
    auto: &IUIAutomation,
    hwnd: HWND,
    exe: &str,
    window_title: &str,
    focused: &IUIAutomationElement,
) -> Option<String> {
    match_browser(exe)?;
    let hwnd_key = hwnd.0 as isize;
    let cached = CACHE.with(|cell| {
        let guard = cell.borrow();
        guard
            .as_ref()
            .filter(|c| c.hwnd == hwnd_key && c.title == window_title && c.at.elapsed() < Duration::from_secs(3))
            .map(|c| c.site.clone())
    });
    if let Some(site) = cached {
        return site;
    }

    let site = unsafe { query_site(auto, hwnd, focused) };
    CACHE.with(|cell| {
        *cell.borrow_mut() = Some(SiteCache { hwnd: hwnd_key, title: window_title.to_string(), site: site.clone(), at: Instant::now() });
    });
    site
}

unsafe fn query_site(auto: &IUIAutomation, hwnd: HWND, focused: &IUIAutomationElement) -> Option<String> {
    // Fast path: walk UP from the focused element to its enclosing Document (O(depth) ~ 5–15 hops vs walking 10k DOM nodes).
    if let Ok(walker) = auto.ControlViewWalker() {
        let mut current = focused.clone();
        for _ in 0..32 {
            if current.CurrentControlType().ok() == Some(UIA_DocumentControlTypeId) {
                if let Ok(pattern) = current.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                    if let Ok(val) = pattern.CurrentValue() {
                        let url = normalize_url(&val.to_string());
                        if let Some(host) = clean_site(&url) {
                            return Some(host);
                        }
                    }
                }
                break;
            }
            let Ok(parent) = walker.GetParentElement(&current) else { break };
            current = parent;
        }
    }

    let root = auto.ElementFromHandle(hwnd).ok()?;
    if let Ok(doc_cond) = auto.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_DocumentControlTypeId.0)) {
        if let Ok(doc) = root.FindFirst(TreeScope_Descendants, &doc_cond) {
            if let Ok(pattern) = doc.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                if let Ok(val) = pattern.CurrentValue() {
                    let url = normalize_url(&val.to_string());
                    if let Some(host) = clean_site(&url) {
                        return Some(host);
                    }
                }
            }
        }
    }
    let url = read_address_bar_url(auto, &root);
    clean_site(&url)
}

unsafe fn read_address_bar_url(auto: &IUIAutomation, root: &IUIAutomationElement) -> String {
    let Ok(edit_cond) = auto.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_EditControlTypeId.0)) else {
        return String::new();
    };
    let Ok(cache) = auto.CreateCacheRequest() else { return String::new() };
    let _ = cache.AddProperty(UIA_NamePropertyId);
    let _ = cache.AddProperty(UIA_AutomationIdPropertyId);
    let Ok(edits) = root.FindAllBuildCache(TreeScope_Descendants, &edit_cond, &cache) else {
        return String::new();
    };
    let count = edits.Length().unwrap_or(0).min(30);
    let mut fallback_url = String::new();
    for i in 0..count {
        let Ok(el) = edits.GetElement(i) else { continue };
        let name = el.CachedName().unwrap_or_default().to_string().to_lowercase();
        let aid = el.CachedAutomationId().unwrap_or_default().to_string().to_lowercase();
        let is_address_bar = ["address", "adres", "url", "location", "omnibox", "urlbar", "search or enter", "zoek"]
            .iter()
            .any(|k| name.contains(k) || aid.contains(k));
        let Ok(pattern) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) else { continue };
        let Ok(val) = pattern.CurrentValue() else { continue };
        let normalized = normalize_url(&val.to_string());
        if normalized.is_empty() {
            continue;
        }
        if is_address_bar {
            return normalized;
        }
        if fallback_url.is_empty() {
            fallback_url = normalized;
        }
    }
    fallback_url
}
