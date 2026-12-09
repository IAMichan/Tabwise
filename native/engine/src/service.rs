//! The engine as the apps use it: it gets llama.cpp and the model in place (downloading them the first time), keeps
//! `llama-server` running, and turns a field into a suggestion. A new request cancels the one before it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::client::Client;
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
    loading: AtomicBool,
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
                loading: AtomicBool::new(false),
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
            prev.model != live.current.model || prev.gpu != live.current.gpu || prev.context_chars != live.current.context_chars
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
                let restart =
                    prev.model != live.current.model || prev.gpu != live.current.gpu || prev.context_chars != live.current.context_chars;
                (true, restart)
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
        if minutes == 0 || self.inner.loading.load(Ordering::Acquire) {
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

    /// Gets llama.cpp and the model ready in the background.
    pub fn start(&self) {
        if self.inner.loading.swap(true, Ordering::SeqCst) {
            return;
        }
        self.inner.unloaded_idle.store(false, Ordering::Release);
        *self.inner.last_used.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        let engine = self.clone();
        std::thread::Builder::new()
            .name("tabwise-load".into())
            .spawn(move || {
                let result = engine.load();
                if let Err(e) = &result {
                    log!("load failed: {e}");
                    engine.set_status(Status::Error(e.clone()));
                }
                engine.inner.loading.store(false, Ordering::SeqCst);
            })
            .ok();
    }

    pub fn restart(&self) {
        *self.inner.client.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.inner.server.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.start();
    }

    pub fn ready(&self) -> bool {
        self.inner.client.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    fn progress(&self, what: &str) -> impl Fn(u64, u64) + '_ {
        let what = what.to_string();
        move |done, total| {
            let percent = (done * 100).checked_div(total).unwrap_or(0) as u32;
            self.set_status(Status::Downloading { what: what.clone(), percent });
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
        if let Some(found) = download::find_server_in(&paths::llama_dir()) {
            return Ok(found);
        }
        log!("llama.cpp {} downloaden", download::LLAMA_BUILD);
        download::llama(&paths::llama_dir(), &self.progress("llama.cpp"))
    }

    fn load(&self) -> Result<(), String> {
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
        // Right-size KV cache context from `context_chars` (1024 at default 1500 chars vs 2048 hardcoded), cutting VRAM/RAM in half.
        let context = (((config.context_chars / 2) + 256).clamp(1024, 4096) as u32 + 255) & !255;
        let mut server = Server::start(&binary, &model, device.as_ref(), context)?;
        server.wait_ready(Duration::from_secs(180))?;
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
                }
                return None;
            }
        };
        let config = self.config();
        let (head, prefix) = prompt::heal_split(&field.before);
        let prompt = prompt::build(&config, head, &field.app, &field.title);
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
        match client.complete(&prompt, prefix, options, &cancelled, &mut partial) {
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
