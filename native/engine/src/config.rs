//! Settings, in a TOML file the user can edit (the tray menu opens it). A missing file is written with the defaults and
//! comments; a field that is missing or wrong falls back to its default instead of failing.

use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    /// "auto", a catalog id (see `models.rs`), or the path of a `.gguf` file.
    pub model: String,
    /// "auto" (a graphics card, else the CPU: it beats integrated graphics), "cpu", or a llama.cpp device such as "Vulkan1".
    pub gpu: String,
    /// At most this many words per suggestion.
    pub max_words: usize,
    /// 0 = only suggestions the model is very sure of … 1 = eager.
    pub eagerness: f64,
    /// Characters of text before the cursor the model reads.
    pub context_chars: usize,
    /// Milliseconds to wait after a key before reading the field. Lower is snappier, higher saves work when typing fast.
    pub delay_ms: u64,
    /// A few lines about you (name, work); they go along with every suggestion.
    pub about_me: String,
    /// How suggestions should sound, e.g. "Schrijf kort en vriendelijk, in het Nederlands."
    pub instructions: String,
    /// Apps where Tabwise stays quiet, by program name ("code.exe", "WindowsTerminal.exe", "kitty").
    pub disabled_apps: Vec<String>,
    /// Take the next word: "Tab", "Right" or "End" (Windows; on Linux the fcitx5 addon always uses Tab).
    pub accept_word: String,
    /// Take the whole suggestion: "Shift+Tab", "End" or "" (off).
    pub accept_all: String,
    /// Linux: "popup" shows the suggestion in a small bubble at the cursor, "inline" in the text itself (preedit).
    pub linux_display: String,
    /// Minutes without typing before llama-server is stopped to free RAM/VRAM (0 = never). Restarts automatically on the next key.
    pub idle_unload_minutes: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            model: "auto".into(),
            gpu: "auto".into(),
            max_words: 6,
            eagerness: 0.3,
            context_chars: 1500,
            delay_ms: 20,
            about_me: String::new(),
            instructions: String::new(),
            disabled_apps: vec![
                "WindowsTerminal.exe".into(),
                "cmd.exe".into(),
                "powershell.exe".into(),
                "pwsh.exe".into(),
                "KeePassXC.exe".into(),
                "1Password.exe".into(),
                "Alacritty".into(),
                "kitty".into(),
                "com.mitchellh.ghostty".into(),
                "foot".into(),
            ],
            accept_word: "Tab".into(),
            accept_all: "Shift+Tab".into(),
            linux_display: "popup".into(),
            idle_unload_minutes: 15,
        }
    }
}

const HEADER: &str = "\
# Tabwise settings. Saved changes apply within a second.
#
# model:       \"auto\", one of: qwen3-0.6b, qwen3-1.7b, qwen3-4b, gemma3-1b, gemma3-4b, or a path to a .gguf file
# gpu:         \"auto\" (graphics card, else CPU), \"cpu\", or a llama.cpp device like \"Vulkan1\" (see tabwise.log for the list)
# max_words:   longest suggestion, in words
# eagerness:   0.0 (only sure suggestions) .. 1.0 (eager)
# delay_ms:    wait after a key before suggesting
# accept_word: Tab | Right | End        accept_all: Shift+Tab | End | \"\"
# linux_display: popup | inline

";

impl Config {
    pub fn load_from(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<Config>(&text) {
                Ok(config) => config.sanitized(),
                Err(e) => {
                    crate::log!("config: {e}; using defaults for what is wrong");
                    Self::default()
                }
            },
            Err(_) => {
                let config = Self::default();
                config.save_to(path);
                config
            }
        }
    }

    pub fn save_to(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(body) = toml::to_string_pretty(self) {
            let _ = std::fs::write(path, format!("{HEADER}{body}"));
        }
    }

    fn sanitized(mut self) -> Self {
        self.max_words = self.max_words.clamp(1, 20);
        self.eagerness = self.eagerness.clamp(0.0, 1.0);
        self.context_chars = self.context_chars.clamp(200, 8000);
        self.delay_ms = self.delay_ms.min(500);
        self.idle_unload_minutes = self.idle_unload_minutes.min(240);
        self
    }

    pub fn app_disabled(&self, app: &str) -> bool {
        !app.is_empty() && self.disabled_apps.iter().any(|a| a.eq_ignore_ascii_case(app))
    }
}

/// The config file, read again when it changes on disk.
pub struct LiveConfig {
    path: std::path::PathBuf,
    stamp: Option<SystemTime>,
    pub current: Config,
}

impl LiveConfig {
    pub fn open(path: std::path::PathBuf) -> Self {
        let current = Config::load_from(&path);
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        Self { path, stamp, current }
    }

    /// Reads the file again if it changed; true when the config is different now.
    pub fn refresh(&mut self) -> bool {
        let stamp = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if stamp == self.stamp {
            return false;
        }
        self.stamp = stamp;
        let next = Config::load_from(&self.path);
        let changed = next != self.current;
        self.current = next;
        changed
    }

    pub fn save(&mut self) {
        self.current.save_to(&self.path);
        self.stamp = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_keeps_defaults() {
        let config: Config = toml::from_str("max_words = 3\n").unwrap();
        assert_eq!(config.max_words, 3);
        assert_eq!(config.model, "auto");
        assert!(config.enabled);
    }

    #[test]
    fn disabled_apps_ignore_case() {
        let config = Config::default();
        assert!(config.app_disabled("windowsterminal.exe"));
        assert!(!config.app_disabled("outlook.exe"));
        assert!(!config.app_disabled(""));
    }
}
