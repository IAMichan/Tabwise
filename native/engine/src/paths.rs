//! Where Tabwise keeps things. `TABWISE_HOME` puts everything in one folder (handy for tests and portable use).
//!
//! - config: `%APPDATA%\Tabwise\config.toml`, `~/.config/tabwise/config.toml`
//! - data (models, llama.cpp, log): `%LOCALAPPDATA%\Tabwise`, `~/.local/share/tabwise`

use std::path::PathBuf;

fn home_override() -> Option<PathBuf> {
    std::env::var_os("TABWISE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn app_dir(base: Option<PathBuf>) -> PathBuf {
    let name = if cfg!(windows) { "Tabwise" } else { "tabwise" };
    base.unwrap_or_else(std::env::temp_dir).join(name)
}

pub fn config_dir() -> PathBuf {
    home_override().unwrap_or_else(|| app_dir(dirs::config_dir()))
}

pub fn data_dir() -> PathBuf {
    home_override().unwrap_or_else(|| app_dir(dirs::data_local_dir()))
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn models_dir() -> PathBuf {
    data_dir().join("models")
}

pub fn llama_dir() -> PathBuf {
    data_dir().join("llama")
}

pub fn log_file() -> PathBuf {
    data_dir().join("tabwise.log")
}

/// The Unix socket the fcitx5 addon talks to.
#[cfg(unix)]
pub fn socket_path() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    runtime.join("tabwise.sock")
}
