//! The engine as the apps use it: it gets llama.cpp and the model in place (downloading them the first time), keeps
//! `llama-server` running, and turns a field into a suggestion. A new request cancels the one before it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::client::{Client, TOO_LONG};
use crate::config::{Config, LiveConfig};
use crate::models::{Gpu, ModelChoice};
use crate::server::{list_devices, pick_device, Server};
use crate::suggest::{CompletionOptions, CompletionPolicy, CompletionSuggestion};
use crate::{download, log, paths, prompt};

/// The field the user writes in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Field {
    pub before: String,
    /// The rest of the line after the cursor.
    pub after: String,
    /// Program name: "outlook.exe", "chromium".
    pub app: String,
    pub title: String,
    pub has_selection: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Starting,
    Downloading { what: String, percent: u32 },
    Ready { model: String, device: String },
    Idle,
    Error(String),
}

impl Status {
    pub fn text(&self) -> String {
        match self {
            Status::Starting => "Model laden…".into(),
            Status::Downloading { what, percent } => format!("{what} downloaden… {percent}%"),
            Status::Ready { model, device } => format!("{model} op {device}"),
            Status::Idle => "In slaapstand (laadt zodra je typt)".into(),
            Status::Error(e) => format!("Fout: {e}"),
        }
    }
}

type StatusSink = Box<dyn Fn(&Status) + Send + Sync>;

struct Inner {
    config: Mutex<(LiveConfig, Arc<Config>)>,
    status: Mutex<Status>,
    sink: Mutex<Option<StatusSink>>,
    client: Mutex<Option<Arc<Client>>>,
    server: Mutex<Option<Server>>,
    last_used: Mutex<Instant>,
    unloaded_idle: AtomicBool,
    generation: AtomicU64,
    loading: Mutex<Loading>,
    text_window: Mutex<prompt::TextWindow>,
    /// Another llama.cpp release could not be downloaded: not tried again until Tabwise starts again, so waking up without
    /// a network does not wait for it every time.
    update_failed: AtomicBool,
}

/// After a load that failed (no network yet, no room on the graphics card) typing tries again, at most this often.
const RETRY_LOAD: Duration = Duration::from_secs(60);

/// The background load: one at a time.
#[derive(Default)]
struct Loading {
    running: bool,
    /// The model or GPU changed while loading: what is being loaded is no longer wanted.
    again: bool,
    failed_at: Option<Instant>,
}

impl Loading {
    fn retry_due(&self, now: Instant) -> bool {
        !self.running && self.failed_at.is_some_and(|at| now.duration_since(at) >= RETRY_LOAD)
    }
}

/// Right-size the KV cache from the settings (1024 tokens at the default 1500 characters vs 2048 hardcoded), cutting
/// VRAM/RAM in half. The notes go along with every prompt, so they need room too.
fn context_tokens(config: &Config) -> u32 {
    let chars = config.context_chars + config.about_me.chars().count() + config.instructions.chars().count();
    ((chars / 2 + 256).clamp(1024, 4096) as u32 + 255) & !255
}

/// Whether llama-server has to start again for these settings.
fn needs_restart(old: &Config, new: &Config) -> bool {
    old.model != new.model || old.gpu != new.gpu || context_tokens(old) != context_tokens(new)
}

#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        let live = LiveConfig::open(paths::config_file());
        let snapshot = Arc::new(live.current.clone());
        Self {
            inner: Arc::new(Inner {
                config: Mutex::new((live, snapshot)),
                status: Mutex::new(Status::Starting),
                sink: Mutex::new(None),
                client: Mutex::new(None),
                server: Mutex::new(None),
                last_used: Mutex::new(Instant::now()),
                unloaded_idle: AtomicBool::new(false),
                generation: AtomicU64::new(0),
                loading: Mutex::new(Loading::default()),
                text_window: Mutex::new(prompt::TextWindow::default()),
                update_failed: AtomicBool::new(false),
            }),
        }
    }

    pub fn on_status(&self, sink: impl Fn(&Status) + Send + Sync + 'static) {
        *self.inner.sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(sink));
    }

    fn set_status(&self, status: Status) {
        *self.inner.status.lock().unwrap_or_else(|e| e.into_inner()) = status.clone();
        if let Some(sink) = self.inner.sink.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            sink(&status);
        }
    }

    pub fn status(&self) -> Status {
        self.inner.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn config(&self) -> Arc<Config> {
        self.inner.config.lock().unwrap_or_else(|e| e.into_inner()).1.clone()
    }

    pub fn config_path(&self) -> PathBuf {
        self.inner.config.lock().unwrap_or_else(|e| e.into_inner()).0.path().to_path_buf()
    }

    /// Changes the config (from the tray menu) and saves it; a new model, GPU, or context size restarts llama.cpp.
    pub fn update_config(&self, change: impl FnOnce(&mut Config)) {
        let restart = {
            let mut guard = self.inner.config.lock().unwrap_or_else(|e| e.into_inner());
            let (live, snapshot) = &mut *guard;
            let prev = snapshot.clone();
            change(&mut live.current);
            live.save();
            *snapshot = Arc::new(live.current.clone());
            needs_restart(&prev, &live.current)
        };
        if restart {
            self.restart();
        }
    }

    /// Reads the config file again when it changed on disk, and unloads `llama-server` when idle past
    /// `idle_unload_minutes` to free RAM/VRAM and let laptop GPUs sleep. Returns `true` when the config changed.
    pub fn refresh_config(&self) -> bool {
        let (changed, restart) = {
            let mut guard = self.inner.config.lock().unwrap_or_else(|e| e.into_inner());
            let (live, snapshot) = &mut *guard;
            if !live.refresh() {
                (false, false)
            } else {
                let prev = snapshot.clone();
                *snapshot = Arc::new(live.current.clone());
                (true, needs_restart(&prev, &live.current))
            }
        };
        if restart {
            log!("config: model, gpu or context changed, restarting llama.cpp");
            self.restart();
        } else {
            self.unload_if_idle();
        }
        changed
    }

    /// Stops `llama-server` after `idle_unload_minutes` without requests, freeing all RAM/VRAM until typing resumes.
    pub fn unload_if_idle(&self) {
        let minutes = self.config().idle_unload_minutes;
        if minutes == 0 || self.loading().running {
            return;
        }
        let elapsed = self.inner.last_used.lock().unwrap_or_else(|e| e.into_inner()).elapsed();
        if elapsed < Duration::from_secs(minutes * 60) {
            return;
        }
        let had_server = {
            let mut client = self.inner.client.lock().unwrap_or_else(|e| e.into_inner());
            let mut server = self.inner.server.lock().unwrap_or_else(|e| e.into_inner());
            if server.is_some() || client.is_some() {
                *client = None;
                *server = None;
                true
            } else {
                false
            }
        };
        if had_server {
            self.inner.unloaded_idle.store(true, Ordering::Release);
            log!("llama-server unloaded after {minutes} min idle");
            self.set_status(Status::Idle);
        }
    }

    fn loading(&self) -> std::sync::MutexGuard<'_, Loading> {
        self.inner.loading.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Gets llama.cpp and the model ready in the background.
    pub fn start(&self) {
        self.load_in_background(false);
    }

    /// `again`: when a load is running already, do another one after it (the settings changed).
    fn load_in_background(&self, again: bool) {
        {
            let mut loading = self.loading();
            if loading.running {
                loading.again |= again;
                return;
            }
            *loading = Loading { running: true, ..Default::default() };
        }
        self.inner.unloaded_idle.store(false, Ordering::Release);
        *self.inner.last_used.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        let engine = self.clone();
        let thread = std::thread::Builder::new().name("tabwise-load".into()).spawn(move || loop {
            let result = engine.load();
            let mut loading = engine.loading();
            if std::mem::take(&mut loading.again) {
                log!("settings changed while loading, loading again");
                continue;
            }
            if let Err(e) = result {
                log!("load failed: {e}");
                loading.failed_at = Some(Instant::now());
                engine.set_status(Status::Error(e));
            }
            loading.running = false;
            return;
        });
        if thread.is_err() {
            *self.loading() = Loading { failed_at: Some(Instant::now()), ..Default::default() };
        }
    }

    fn stop_server(&self) {
        *self.inner.client.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.inner.server.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn restart(&self) {
        self.stop_server();
        self.load_in_background(true);
    }

    pub fn ready(&self) -> bool {
        self.inner.client.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Shows how far a download is, and stops it when another model was chosen meanwhile.
    fn progress(&self, what: &str) -> impl Fn(u64, u64) -> bool + '_ {
        let what = what.to_string();
        move |done, total| {
            let percent = (done * 100).checked_div(total).unwrap_or(0) as u32;
            self.set_status(Status::Downloading { what: what.clone(), percent });
            !self.loading().again
        }
    }

    fn llama_server_binary(&self) -> Result<PathBuf, String> {
        // TABWISE_LLAMA_SERVER (another build, for tests), next to Tabwise (an installer may put it there), or in the
        // data folder.
        if let Ok(path) = std::env::var("TABWISE_LLAMA_SERVER") {
            return Ok(PathBuf::from(path));
        }
        if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("llama"))) {
            if let Some(found) = download::find_server_in(&dir) {
                return Ok(found);
            }
        }
        let dir = paths::llama_dir();
        let update = !self.inner.update_failed.load(Ordering::Acquire);
        let (server, failed) = download::ready(&dir, update, || {
            log!("llama.cpp {} downloaden", download::LLAMA_BUILD);
            download::llama(&dir, &self.progress("llama.cpp"))
        })?;
        if self.loading().again {
            // The download was stopped for the new settings: the next load goes on with it.
            return Err("settings changed".into());
        }
        if failed {
            self.inner.update_failed.store(true, Ordering::Release);
        }
        Ok(server)
    }

    fn load(&self) -> Result<(), String> {
        // Never two models in memory at once.
        self.stop_server();
        self.set_status(Status::Starting);
        let config = self.config();
        let binary = self.llama_server_binary()?;
        // Skip spawning `llama-server --list-devices` (300–1500 ms Vulkan init) when CPU mode is explicitly chosen.
        let device = if config.gpu.trim().eq_ignore_ascii_case("cpu") {
            None
        } else {
            let devices = list_devices(&binary);
            for d in &devices {
                log!("device {}: {} ({} MB free)", d.id, d.description, d.free_mb);
            }
            pick_device(&config.gpu, &devices)
        };
        // TABWISE_MODEL overrides the config for one run (tabwise bench with another model).
        let wanted = std::env::var("TABWISE_MODEL").unwrap_or_else(|_| config.model.clone());
        let gpu = match &device {
            None => Gpu::None,
            Some(d) if d.integrated() => Gpu::Integrated,
            Some(d) => Gpu::Card(d.free_mb),
        };
        let choice = ModelChoice::from_config(&wanted, gpu);
        let model = match &choice {
            ModelChoice::File(path) => {
                if !path.is_file() {
                    return Err(format!("modelbestand niet gevonden: {}", path.display()));
                }
                path.clone()
            }
            ModelChoice::Catalog(m) => {
                let path = m.path();
                if !path.is_file() {
                    log!("model {} downloaden", m.id);
                    download::file(&m.url(), &path, &self.progress(m.name))?;
                }
                path
            }
        };
        self.set_status(Status::Starting);
        let mut server = Server::start(&binary, &model, device.as_ref(), context_tokens(&config))?;
        server.wait_ready(Duration::from_secs(180))?;
        if self.loading().again {
            return Err("settings changed".into());
        }
        let client = Arc::new(Client::new(&server.base_url, &server.api_key));
        *self.inner.server.lock().unwrap_or_else(|e| e.into_inner()) = Some(server);
        *self.inner.client.lock().unwrap_or_else(|e| e.into_inner()) = Some(client);
        *self.inner.last_used.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        let device_name = device.map(|d| d.description).unwrap_or_else(|| "CPU".into());
        self.set_status(Status::Ready { model: choice.label(), device: device_name });
        Ok(())
    }

    /// Cancels the request that is running, if any.
    pub fn cancel(&self) {
        self.inner.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Whether Tabwise would suggest anything here at all (on, app allowed, cursor at a good spot).
    pub fn wants(&self, field: &Field) -> bool {
        let config = self.config();
        config.enabled
            && !config.app_disabled(&field.app)
            && CompletionPolicy::default().should_complete(&field.before, &field.after, field.has_selection)
    }

    /// A suggestion for `field`, or `None` (nothing good, not ready, or a newer request came in).
    /// `continuing`: right after a suggestion was taken whole, so a less sure one is fine.
    pub fn suggest(&self, field: &Field, continuing: bool) -> Option<String> {
        self.suggest_with(field, continuing, &mut |_| {})
    }

    /// As [`Self::suggest`], and `on_partial` hears the suggestion as it grows, whole words at a time, from the
    /// moment the model is sure of the first word: the ghost text can show it long before the last word is written.
    pub fn suggest_with(&self, field: &Field, continuing: bool, on_partial: &mut dyn FnMut(&str)) -> Option<String> {
        let generation = self.inner.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if !self.wants(field) {
            return None;
        }
        *self.inner.last_used.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        let client = match self.inner.client.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            Some(c) => c,
            None => {
                if self.inner.unloaded_idle.swap(false, Ordering::AcqRel) {
                    log!("waking llama-server from idle sleep");
                    self.start();
                } else if self.loading().retry_due(Instant::now()) {
                    log!("trying again to load the model");
                    self.start();
                }
                return None;
            }
        };
        let config = self.config();
        let (head, prefix) = prompt::heal_split(&field.before);
        // TABWISE_EAGERNESS overrides the config for one run (tuning with tabwise eval).
        static ENV_EAGERNESS: OnceLock<Option<f64>> = OnceLock::new();
        let eagerness = (*ENV_EAGERNESS.get_or_init(|| std::env::var("TABWISE_EAGERNESS").ok().and_then(|v| v.parse().ok())))
            .unwrap_or(config.eagerness);
        let mut options = CompletionOptions::new(config.max_words, eagerness);
        if continuing {
            options = options.continuing();
        }
        let started = Instant::now();
        let cancelled = || self.inner.generation.load(Ordering::SeqCst) != generation;
        let mut last_partial = String::new();
        let mut partial = |raw: &str| {
            // The newest word may still grow: show only the finished ones.
            if let Some(s) = CompletionSuggestion::make(raw, &field.before, &field.after, config.max_words, true, false) {
                if s.remaining() != last_partial && !cancelled() {
                    last_partial = s.remaining().to_string();
                    on_partial(&last_partial);
                }
            }
        };
        let mut max_chars = config.context_chars;
        let answer = loop {
            let prompt = {
                let mut window = self.inner.text_window.lock().unwrap_or_else(|e| e.into_inner());
                prompt::build(&config, window.cut(head, max_chars), &field.app, &field.title)
            };
            match client.complete(&prompt, prefix, options, &cancelled, &mut partial) {
                // Chinese, emoji or rows of digits take more tokens than the context was sized for: go on with less
                // text. The next key starts from the same place, so this happens once in a while, not on every key.
                Err(e) if e == TOO_LONG && max_chars > 200 && !cancelled() => max_chars /= 2,
                answer => break answer,
            }
        };
        match answer {
            Ok(Some(result)) => {
                let suggestion = CompletionSuggestion::make(
                    &result.text,
                    &field.before,
                    &field.after,
                    config.max_words,
                    result.truncated,
                    result.unfinished,
                )
                .map(|s| s.remaining().to_string());
                log!(
                    "suggestion in {} ms: {} words",
                    started.elapsed().as_millis(),
                    suggestion.as_deref().map(|s| s.split_whitespace().count()).unwrap_or(0)
                );
                suggestion
            }
            Ok(None) => None,
            Err(e) => {
                log!("completion failed: {e}");
                let dead = self.inner.server.lock().unwrap_or_else(|e| e.into_inner()).as_mut().is_some_and(|s| !s.alive());
                if dead {
                    log!("llama-server stopped; starting it again");
                    self.restart();
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_load_is_tried_again_after_a_while() {
        let now = Instant::now();
        let mut loading = Loading::default();
        assert!(!loading.retry_due(now + RETRY_LOAD));
        loading.failed_at = Some(now);
        assert!(!loading.retry_due(now + RETRY_LOAD / 2));
        assert!(loading.retry_due(now + RETRY_LOAD));
        loading.running = true;
        assert!(!loading.retry_due(now + RETRY_LOAD));
    }

    #[test]
    fn context_has_room_for_the_notes() {
        let config = Config::default();
        assert_eq!(context_tokens(&config), 1024);
        let short = Config { about_me: "Ik ben Arjan.".into(), ..Config::default() };
        assert!(!needs_restart(&config, &short));
        let long = Config { instructions: "x".repeat(2000), ..Config::default() };
        assert_eq!(context_tokens(&long), 2048);
        assert!(needs_restart(&config, &long));
    }
}
