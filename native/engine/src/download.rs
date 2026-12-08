//! Downloads: a model from Hugging Face and llama.cpp from its GitHub releases. Each goes to a `.part` file first and
//! is renamed when complete, so a cut connection never leaves a broken file behind under the real name.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The llama.cpp build Tabwise was tested with.
pub const LLAMA_BUILD: &str = "b13075";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).build()
}

/// Downloads `url` to `dest`, calling `progress(done, total)` now and then (total 0 when unknown).
pub fn file(url: &str, dest: &Path, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let part = dest.with_extension("part");
    let response = agent().get(url).set("User-Agent", "tabwise").call().map_err(|e| format!("download {url}: {e}"))?;
    let total: u64 = response.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut reader = response.into_reader();
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; 1 << 20];
    let mut done: u64 = 0;
    let mut last_report = 0u64;
    loop {
        let n = reader.read(&mut buffer).map_err(|e| format!("download {url}: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if done - last_report > 4 << 20 {
            last_report = done;
            progress(done, total);
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    if total > 0 && done != total {
        let _ = std::fs::remove_file(&part);
        return Err(format!("download {url}: got {done} of {total} bytes"));
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())?;
    progress(done, total.max(done));
    Ok(())
}

fn llama_asset() -> Option<String> {
    let b = LLAMA_BUILD;
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some(format!("llama-{b}-bin-win-vulkan-x64.zip")),
        ("windows", "aarch64") => Some(format!("llama-{b}-bin-win-vulkan-arm64.zip")),
        ("linux", "x86_64") => Some(format!("llama-{b}-bin-ubuntu-vulkan-x64.tar.gz")),
        ("linux", "aarch64") => Some(format!("llama-{b}-bin-ubuntu-vulkan-arm64.tar.gz")),
        _ => None,
    }
}

fn server_name() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

/// `llama-server` somewhere under `dir` (release archives keep it in a subfolder on Linux).
pub fn find_server_in(dir: &Path) -> Option<PathBuf> {
    let direct = dir.join(server_name());
    if direct.is_file() {
        return Some(direct);
    }
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let nested = path.join(server_name());
            if nested.is_file() {
                return Some(nested);
            }
        }
    }
    None
}

/// Downloads and unpacks llama.cpp into `dir`; returns the path of `llama-server`.
pub fn llama(dir: &Path, progress: &dyn Fn(u64, u64)) -> Result<PathBuf, String> {
    let asset = llama_asset().ok_or("llama.cpp has no ready build for this system")?;
    let url = format!("https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_BUILD}/{asset}");
    let staging = dir.with_extension("new");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let archive = staging.join(&asset);
    file(&url, &archive, progress)?;
    unpack(&archive, &staging)?;
    let _ = std::fs::remove_file(&archive);
    let _ = std::fs::remove_dir_all(dir);
    std::fs::rename(&staging, dir).map_err(|e| e.to_string())?;
    find_server_in(dir).ok_or_else(|| "llama-server is not in the llama.cpp download".to_string())
}

#[cfg(windows)]
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    zip.extract(into).map_err(|e| e.to_string())
}

#[cfg(unix)]
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    tar.set_preserve_permissions(true);
    tar.unpack(into).map_err(|e| e.to_string())?;
    if let Some(server) = find_server_in(into) {
        let _ = std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755));
    }
    Ok(())
}
