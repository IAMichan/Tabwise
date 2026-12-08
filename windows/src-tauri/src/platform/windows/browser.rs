//! The website being typed on, for per-website rules: the host of the active tab, read from the browser window
//! through UI Automation (the part of Nook's Windows browser reader autocomplete uses).

use autocomplete_core::autocomplete::prefs::clean_site;
use autocomplete_core::browser::{match_browser, normalize_url};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

/// Host name of the active tab in a browser window (e.g. `"mail.google.com"`). Returns `None` immediately for apps
/// that are not browsers, so normal typing pays no UI Automation cost.
pub(super) fn focused_site(auto: &IUIAutomation, hwnd: HWND, exe: &str) -> Option<String> {
    match_browser(exe)?;
    unsafe {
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
