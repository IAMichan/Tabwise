//! Tabwise on Linux: a daemon the fcitx5 addon asks for suggestions. On Wayland only the input method sees the keys and
//! the text around the cursor, so the addon does the typing side and this process does the model side.
//!
//! Protocol: one JSON object per line over `$XDG_RUNTIME_DIR/tabwise.sock`.
//! - `{"id": 7, "before": "…", "after": "…", "app": "chromium", "title": "", "continuing": false}` → `{"id": 7, "text": "…"}`
//!   (`text` is empty when there is nothing to suggest). A newer request cancels the one before it.
//! - `{"status": true}` → `{"status": "Qwen3 1.7B Base op Intel(R) Graphics"}`

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tabwise_engine::{log, paths, Engine, Field};

struct Request {
    id: u64,
    field: Field,
    continuing: bool,
}

#[derive(Default)]
struct Slot {
    request: Mutex<Option<Request>>,
    ready: Condvar,
}

fn field_from(value: &Value) -> Field {
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    Field { before: text("before"), after: text("after"), app: text("app"), title: text("title"), has_selection: false }
}

fn serve(engine: Engine, stream: UnixStream) {
    let slot = Arc::new(Slot::default());
    let writer = Arc::new(Mutex::new(stream.try_clone().expect("socket")));
    {
        let (engine, slot, writer) = (engine.clone(), slot.clone(), writer.clone());
        std::thread::spawn(move || loop {
            let request = {
                let mut guard = slot.request.lock().unwrap_or_else(|e| e.into_inner());
                while guard.is_none() {
                    guard = slot.ready.wait(guard).unwrap_or_else(|e| e.into_inner());
                }
                guard.take().unwrap()
            };
            if request.id == u64::MAX {
                return;
            }
            // Whole words go out as soon as the model has them; the addon shows them while the rest is written.
            let text = engine
                .suggest_with(&request.field, request.continuing, &mut |partial| {
                    if slot.request.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
                        let line = format!("{}\n", json!({"id": request.id, "text": partial, "partial": true}));
                        let _ = writer.lock().unwrap_or_else(|e| e.into_inner()).write_all(line.as_bytes());
                    }
                })
                .unwrap_or_default();
            // A newer request already waits: this answer is stale.
            if slot.request.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                continue;
            }
            let line = format!("{}\n", json!({"id": request.id, "text": text}));
            let _ = writer.lock().unwrap_or_else(|e| e.into_inner()).write_all(line.as_bytes());
        });
    }
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
        if value.get("status").is_some() {
            let line = format!("{}\n", json!({"status": engine.status().text(), "ready": engine.ready()}));
            let _ = writer.lock().unwrap_or_else(|e| e.into_inner()).write_all(line.as_bytes());
            continue;
        }
        if value.get("cancel").is_some() {
            engine.cancel();
            continue;
        }
        let id = value.get("id").and_then(Value::as_u64).unwrap_or(0);
        let continuing = value.get("continuing").and_then(Value::as_bool).unwrap_or(false);
        engine.cancel();
        *slot.request.lock().unwrap_or_else(|e| e.into_inner()) = Some(Request { id, field: field_from(&value), continuing });
        slot.ready.notify_one();
    }
    engine.cancel();
    *slot.request.lock().unwrap_or_else(|e| e.into_inner()) = Some(Request { id: u64::MAX, field: Field::default(), continuing: false });
    slot.ready.notify_one();
}

/// `tabwise status` and `tabwise ask "text"`: talk to the running daemon like the fcitx5 addon does.
pub fn client(ask: Option<String>) {
    let path = paths::socket_path();
    let mut stream = match UnixStream::connect(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("the Tabwise daemon is not running ({}: {e}); start it: systemctl --user start tabwise", path.display());
            std::process::exit(1);
        }
    };
    let request = match &ask {
        Some(text) => json!({"id": 1, "before": text, "after": "", "app": "cli"}),
        None => json!({"status": true}),
    };
    let started = std::time::Instant::now();
    let _ = stream.write_all(format!("{request}\n").as_bytes());
    let mut line = String::new();
    let _ = BufReader::new(stream).read_line(&mut line);
    let value: Value = serde_json::from_str(&line).unwrap_or_default();
    match ask {
        Some(text) => println!("{text}[{}]  ({} ms)", value["text"].as_str().unwrap_or(""), started.elapsed().as_millis()),
        None => println!("{}", value["status"].as_str().unwrap_or("?")),
    }
}

pub fn daemon() {
    let engine = Engine::new();
    engine.on_status(|status| log!("status: {}", status.text()));
    engine.start();
    {
        let engine = engine.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            engine.refresh_config();
        });
    }
    let path = paths::socket_path();
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            log!("socket {}: {e}", path.display());
            eprintln!("tabwise: cannot listen on {}: {e}", path.display());
            std::process::exit(1);
        }
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    log!("listening on {}", path.display());
    for stream in listener.incoming().flatten() {
        let engine = engine.clone();
        std::thread::spawn(move || serve(engine, stream));
    }
}
