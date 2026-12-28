//! Downloads: a model from Hugging Face and llama.cpp from its GitHub releases. Each goes to a `.part` file first and
//! is renamed when complete, so a cut connection never leaves a broken file behind under the real name.

use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The llama.cpp build Tabwise was tested with.
pub const LLAMA_BUILD: &str = "b13075";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).build()
}

/// Tries in a row without a single new byte before a download that was cut off is given up.
const ATTEMPTS: u32 = 5;

/// A download under way: what is in the `.part` file so far.
struct Partial {
    out: std::fs::File,
    done: u64,
    /// 0 when unknown.
    total: u64,
    /// Which version of the file this is; only that same version is continued.
    etag: Option<String>,
}

/// Downloads `url` to `dest`, calling `progress(done, total)` now and then (total 0 when unknown); it stops when that
/// returns false. When the connection is cut halfway it goes on from there: a model is gigabytes.
pub fn file(url: &str, dest: &Path, progress: &dyn Fn(u64, u64) -> bool) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let part = dest.with_extension("part");
    let out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut partial = Partial { out, done: 0, total: 0, etag: None };
    let mut failures = 0;
    loop {
        let before = partial.done;
        let Err((error, cut_off)) = fetch(url, &mut partial, progress) else { break };
        failures = if partial.done > before { 1 } else { failures + 1 };
        if !cut_off || partial.done == 0 || failures > ATTEMPTS {
            drop(partial);
            let _ = std::fs::remove_file(&part);
            return Err(error);
        }
        crate::log!("{error}; going on from {} MB", partial.done >> 20);
        std::thread::sleep(Duration::from_millis(500 << failures));
    }
    partial.out.flush().map_err(|e| e.to_string())?;
    let (done, total) = (partial.done, partial.total);
    drop(partial);
    std::fs::rename(&part, dest).map_err(|e| e.to_string())?;
    progress(done, total.max(done));
    Ok(())
}

/// One request for what is still missing. The error says whether the connection was the problem (then it is worth
/// another try) or not (no such file, a full disk, told to stop).
fn fetch(url: &str, partial: &mut Partial, progress: &dyn Fn(u64, u64) -> bool) -> Result<(), (String, bool)> {
    let disk = |e: std::io::Error| (e.to_string(), false);
    let mut request = agent().get(url).set("User-Agent", "tabwise");
    if let (true, Some(etag)) = (partial.done > 0, &partial.etag) {
        // The rest, or the whole file when it is another version by now.
        request = request.set("Range", &format!("bytes={}-", partial.done)).set("If-Range", etag);
    }
    let response = request.call().map_err(|e| {
        let cut_off = matches!(&e, ureq::Error::Transport(_)) || matches!(&e, ureq::Error::Status(code, _) if *code >= 500);
        (format!("download {url}: {e}"), cut_off)
    })?;
    let continues =
        response.status() == 206 && response.header("Content-Range").is_some_and(|r| r.starts_with(&format!("bytes {}-", partial.done)));
    if !continues {
        partial.out.set_len(0).map_err(disk)?;
        partial.out.rewind().map_err(disk)?;
        partial.done = 0;
        partial.total = response.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
        // A weak tag ("W/…") does not promise the same bytes.
        partial.etag = response.header("ETag").filter(|t| t.starts_with('"')).map(str::to_string);
    }
    let mut reader = response.into_reader();
    let mut buffer = vec![0u8; 1 << 20];
    let mut last_report = partial.done;
    loop {
        let n = reader.read(&mut buffer).map_err(|e| (format!("download {url}: {e}"), true))?;
        if n == 0 {
            break;
        }
        partial.out.write_all(&buffer[..n]).map_err(disk)?;
        partial.done += n as u64;
        if partial.done - last_report > 4 << 20 {
            last_report = partial.done;
            if !progress(partial.done, partial.total) {
                return Err(("download stopped".into(), false));
            }
        }
    }
    if partial.total > 0 && partial.done != partial.total {
        return Err((format!("download {url}: got {} of {} bytes", partial.done, partial.total), true));
    }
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

/// Holds the llama.cpp release that is in the folder.
const BUILD_FILE: &str = "tabwise-build.txt";

/// Whether the llama.cpp in `dir` is the release this Tabwise was made for. Without the note it is from before Tabwise
/// wrote one, so it can be any release.
pub fn is_current(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join(BUILD_FILE)).is_ok_and(|build| build.trim() == LLAMA_BUILD)
}

/// The `llama-server` in `dir`, first replaced with `fetch` when it is missing or, with `update`, of another release. One
/// that cannot be replaced now (no network) is still used. The flag says whether that happened.
pub fn ready(dir: &Path, update: bool, fetch: impl FnOnce() -> Result<PathBuf, String>) -> Result<(PathBuf, bool), String> {
    let installed = find_server_in(dir);
    if let Some(server) = &installed {
        if !update || is_current(dir) {
            return Ok((server.clone(), false));
        }
    }
    match (fetch(), installed) {
        (Ok(server), _) => Ok((server, false)),
        (Err(e), Some(server)) => {
            crate::log!("llama.cpp not updated, going on with the one that is here: {e}");
            Ok((server, true))
        }
        (Err(e), None) => Err(e),
    }
}

/// Puts the new release in `staging` in the place of `dir`. The old one stays whole when that fails (on Windows a
/// program that still runs keeps its folder in place).
fn replace(dir: &Path, staging: &Path) -> Result<PathBuf, String> {
    if find_server_in(staging).is_none() {
        return Err("llama-server is not in the llama.cpp download".into());
    }
    std::fs::write(staging.join(BUILD_FILE), LLAMA_BUILD).map_err(|e| e.to_string())?;
    let old = dir.with_extension("old");
    let _ = std::fs::remove_dir_all(&old);
    if dir.exists() {
        std::fs::rename(dir, &old).map_err(|e| e.to_string())?;
    }
    if let Err(e) = std::fs::rename(staging, dir) {
        let _ = std::fs::rename(&old, dir);
        return Err(e.to_string());
    }
    let _ = std::fs::remove_dir_all(&old);
    find_server_in(dir).ok_or_else(|| "llama-server is gone".to_string())
}

/// Downloads and unpacks llama.cpp into `dir`; returns the path of `llama-server`.
pub fn llama(dir: &Path, progress: &dyn Fn(u64, u64) -> bool) -> Result<PathBuf, String> {
    let asset = llama_asset().ok_or("llama.cpp has no ready build for this system")?;
    let url = format!("https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_BUILD}/{asset}");
    let staging = dir.with_extension("new");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let archive = staging.join(&asset);
    file(&url, &archive, progress)?;
    unpack(&archive, &staging)?;
    let _ = std::fs::remove_file(&archive);
    replace(dir, &staging)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Answers one connection per entry of `answers` and returns the requests it got.
    fn serve(answers: Vec<Vec<u8>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for answer in answers {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buffer = [0u8; 4096];
                let n = socket.read(&mut buffer).unwrap();
                requests.push(String::from_utf8_lossy(&buffer[..n]).to_string());
                // Fails when the download stops halfway, as it should in one test.
                let _ = socket.write_all(&answer);
            }
            requests
        });
        (url, server)
    }

    fn target(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tabwise-download-{}-{name}.gguf", std::process::id()))
    }

    /// A folder with a `llama-server` that holds `text`.
    fn build(dir: &Path, text: &str) {
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin").join(server_name()), text).unwrap();
    }

    #[test]
    fn llama_of_another_release_is_replaced() {
        let home = std::env::temp_dir().join(format!("tabwise-llama-{}", std::process::id()));
        let (dir, staging) = (home.join("llama"), home.join("llama.new"));
        let text = |server: &Path| std::fs::read_to_string(server).unwrap();
        // From before the note was written, and no network: still used.
        build(&dir, "old");
        let (server, failed) = ready(&dir, true, || Err("no network".into())).unwrap();
        assert!(failed && text(&server) == "old");
        // Not asked to look again.
        assert!(!ready(&dir, false, || panic!("no download")).unwrap().1);
        // A download without the program leaves the old one alone.
        std::fs::create_dir_all(&staging).unwrap();
        assert!(ready(&dir, true, || replace(&dir, &staging)).unwrap().1);
        build(&staging, "new");
        let (server, failed) = ready(&dir, true, || replace(&dir, &staging)).unwrap();
        assert!(!failed && text(&server) == "new" && is_current(&dir));
        assert!(!staging.exists() && !home.join("llama.old").exists());
        // The right release: nothing to download.
        assert!(!ready(&dir, true, || panic!("no download")).unwrap().1);
        // A later Tabwise wants another one.
        std::fs::write(dir.join(BUILD_FILE), "b1").unwrap();
        assert!(!is_current(&dir));
        // Nothing there at all: the download has to work.
        std::fs::remove_dir_all(&home).unwrap();
        assert!(ready(&dir, true, || Err("no network".into())).is_err());
    }

    #[test]
    fn goes_on_after_a_cut_connection() {
        let (url, server) = serve(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nETag: \"v1\"\r\n\r\nabcd".to_vec(),
            b"HTTP/1.1 206 Partial Content\r\nContent-Length: 6\r\nContent-Range: bytes 4-9/10\r\n\r\nefghij".to_vec(),
        ]);
        let dest = target("cut");
        file(&url, &dest, &|_, _| true).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"abcdefghij");
        std::fs::remove_file(&dest).unwrap();
        let requests = server.join().unwrap();
        assert!(!requests[0].contains("Range"));
        assert!(requests[1].contains("Range: bytes=4-\r\n") && requests[1].contains("If-Range: \"v1\"\r\n"));
    }

    #[test]
    fn starts_over_when_the_file_changed() {
        let (url, server) = serve(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nETag: \"v1\"\r\n\r\nabcd".to_vec(),
            b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nETag: \"v2\"\r\n\r\nxyz".to_vec(),
        ]);
        let dest = target("changed");
        file(&url, &dest, &|_, _| true).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"xyz");
        std::fs::remove_file(&dest).unwrap();
        server.join().unwrap();
    }

    #[test]
    fn stops_when_told_to_or_when_there_is_no_such_file() {
        let mut big = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", 6 << 20).into_bytes();
        big.resize(big.len() + (6 << 20), b'x');
        let (url, server) = serve(vec![big, b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec()]);
        let dest = target("stopped");
        assert_eq!(file(&url, &dest, &|_, _| false).unwrap_err(), "download stopped");
        assert!(file(&url, &dest, &|_, _| true).unwrap_err().contains("404"));
        assert!(!dest.exists() && !dest.with_extension("part").exists());
        server.join().unwrap();
    }
}
