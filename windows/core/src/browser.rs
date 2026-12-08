//! The browsers whose address bar the app reads for per-website rules, and cleaning up what an address bar shows
//! (from Nook's `brain::open_browser_tab`). Platform-free; the reading itself is in `src-tauri/src/platform/windows`.

/// A desktop browser the app knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub title_suffixes: &'static [&'static str],
}

/// Desktop browsers, in priority order.
pub const BROWSERS: &[BrowserSpec] = &[
    BrowserSpec {
        name: "Google Chrome",
        aliases: &["chrome", "google chrome", "google-chrome", "chrome.exe"],
        title_suffixes: &[" - Google Chrome", " — Google Chrome", " - Chrome"],
    },
    BrowserSpec {
        name: "Microsoft Edge",
        aliases: &["msedge", "edge", "microsoft edge", "microsoft-edge", "msedge.exe"],
        title_suffixes: &[" - Microsoft Edge", " — Microsoft Edge", " - Microsoft\u{200b} Edge"],
    },
    BrowserSpec {
        name: "Brave Browser",
        aliases: &["brave", "brave browser", "brave-browser", "brave.exe"],
        title_suffixes: &[" - Brave", " — Brave", " - Brave Browser"],
    },
    BrowserSpec { name: "Arc", aliases: &["arc", "arc.exe"], title_suffixes: &[" - Arc", " — Arc"] },
    BrowserSpec { name: "Vivaldi", aliases: &["vivaldi", "vivaldi.exe"], title_suffixes: &[" - Vivaldi", " — Vivaldi"] },
    BrowserSpec { name: "Opera", aliases: &["opera", "opera.exe"], title_suffixes: &[" - Opera", " — Opera"] },
    BrowserSpec {
        name: "Firefox",
        aliases: &["firefox", "mozilla firefox", "firefox-esr", "firefox.exe"],
        title_suffixes: &[" — Mozilla Firefox", " - Mozilla Firefox", " — Firefox", " - Firefox"],
    },
    BrowserSpec {
        name: "Zen",
        aliases: &["zen", "zen browser", "zen-browser", "zen.exe"],
        title_suffixes: &[" — Zen Browser", " - Zen Browser", " — Zen", " - Zen"],
    },
    BrowserSpec {
        name: "Chromium",
        aliases: &["chromium", "chromium-browser", "chromium.exe"],
        title_suffixes: &[" - Chromium", " — Chromium"],
    },
];

/// Matches a display name, executable name or user-typed browser name against `BROWSERS`.
pub fn match_browser(name_or_id: &str) -> Option<&'static BrowserSpec> {
    let lower = name_or_id.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    BROWSERS.iter().find(|spec| {
        spec.name.eq_ignore_ascii_case(stem)
            || spec.aliases.iter().any(|a| *a == lower || *a == stem)
            || spec.name.to_lowercase().contains(stem) && stem.len() >= 3
            || stem.contains(&spec.name.to_lowercase())
    })
}

/// Normalizes a URL read from a browser's address bar or document value (adds `https://` when Chromium hides it).
/// Returns an empty string when `raw` does not look like an address.
pub fn normalize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return String::new();
    }
    let candidate = if trimmed.starts_with("https://") || trimmed.starts_with("http://") || trimmed.starts_with("file://") {
        trimmed.to_string()
    } else if trimmed.starts_with("localhost") && (trimmed.len() == 9 || trimmed[9..].starts_with(':') || trimmed[9..].starts_with('/')) {
        format!("http://{trimmed}")
    } else if trimmed.contains('.') && !trimmed.starts_with('.') && !trimmed.ends_with('.') && !trimmed.contains("://") {
        let host = trimmed.split('/').next().unwrap_or("");
        if host.split('.').all(|part| !part.is_empty()) {
            format!("https://{trimmed}")
        } else {
            return String::new();
        }
    } else {
        return String::new();
    };
    match url::Url::parse(&candidate) {
        Ok(u) if matches!(u.scheme(), "https" | "http" | "file") => candidate,
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_browsers() {
        assert_eq!(match_browser("msedge.exe").map(|b| b.name), Some("Microsoft Edge"));
        assert_eq!(match_browser("chrome").map(|b| b.name), Some("Google Chrome"));
        assert_eq!(match_browser("firefox").map(|b| b.name), Some("Firefox"));
        assert!(match_browser("notepad.exe").is_none());
    }

    #[test]
    fn normalizes_urls() {
        assert_eq!(normalize_url("github.com/IAMichan/Nook"), "https://github.com/IAMichan/Nook");
        assert_eq!(normalize_url("localhost:3000/app"), "http://localhost:3000/app");
        assert_eq!(normalize_url("Search or enter web address"), "");
        assert_eq!(normalize_url(""), "");
    }
}
