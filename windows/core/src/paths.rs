//! Where the app keeps its files: `%APPDATA%\Nook Autocomplete` on Windows (the data directory elsewhere).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static SUPPORT: OnceLock<PathBuf> = OnceLock::new();

/// The folder name, also used for the credential store's service.
pub const APP_FOLDER: &str = "Nook Autocomplete";

pub fn support_directory() -> PathBuf {
    SUPPORT
        .get_or_init(|| {
            let dir = std::env::var_os("NOOK_AUTOCOMPLETE_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| dirs::data_dir().unwrap_or_else(std::env::temp_dir).join(APP_FOLDER));
            let _ = std::fs::create_dir_all(&dir);
            restrict(&dir, 0o700);
            dir
        })
        .clone()
}

pub fn settings_file() -> PathBuf {
    support_directory().join("settings.json")
}

/// Owner-only permissions where the file system has them.
pub fn restrict(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
    }
}

/// Writes to a temporary file first and then moves it into place, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    restrict(&tmp, 0o600);
    std::fs::rename(&tmp, path)
}
