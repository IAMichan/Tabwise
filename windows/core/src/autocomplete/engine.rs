//! The model that writes suggestions. On the Mac that is llama.cpp in the app's own process; here it is a local server
//! (Ollama's `/api/generate` with `raw: true`, or LM Studio's `/v1/completions`), with a small token budget, greedy
//! sampling and a stop at the end of the line. Each request is a future: dropping it (a new key) closes the connection,
//! and the server stops writing. Typed text never leaves the computer: there is no external service to choose.
//!
//! When the server returns token probabilities (`logprobs`), the same certainty thresholds as on the Mac apply
//! ([`ConfidenceGate`]); otherwise only the token limit and the stops end a suggestion.

use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::prefs::{AutocompleteSettings, LocalServer};
use super::prompt::{is_chat_model, ChatTemplate, CompletionPrompt};
use super::suggestion::{CompletionOptions, CompletionResult};
use crate::http::lines;
use crate::i18n::{tr, trf};
use crate::profile::profile_for_server_model;
use crate::provider::{clean_base_url, AIProvider};
use crate::{Result, TabwiseError};

/// How long Ollama keeps the model in memory after a request (`keep_alive`).
const KEEP_ALIVE_MINUTES: u64 = 10;
/// How long loading a model may take: as long as Ollama itself gives it (`OLLAMA_LOAD_TIMEOUT`).
const LOAD_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The servers to ask, in order: the one chosen in Settings, or Ollama and then LM Studio.
pub fn servers(settings: &AutocompleteSettings) -> Vec<AIProvider> {
    match settings.local_server {
        LocalServer::Ollama => vec![AIProvider::Ollama],
        LocalServer::Lmstudio => vec![AIProvider::Lmstudio],
        LocalServer::Auto => vec![AIProvider::Ollama, AIProvider::Lmstudio],
    }
}

/// Ollama's address from `OLLAMA_HOST`, as Ollama itself reads it.
fn ollama_host() -> Option<String> {
    std::env::var("OLLAMA_HOST").ok().and_then(|h| clean_base_url(&h))
}

/// The server's address: the one in Settings, else (for Ollama) `OLLAMA_HOST`, else the server's default.
pub fn base_url(settings: &AutocompleteSettings, server: AIProvider) -> String {
    let chosen = match server {
        AIProvider::Ollama => clean_base_url(&settings.ollama_url).or_else(ollama_host),
        AIProvider::Lmstudio => clean_base_url(&settings.lmstudio_url),
    };
    chosen.unwrap_or_else(|| server.default_base_url().to_string())
}

/// A model a local server has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModel {
    pub name: String,
    /// Bytes on disk, 0 when the server does not say.
    pub size: u64,
}

/// Shared HTTP client for local Ollama/LM Studio calls: reuses TCP keep-alive connections and TLS state instead of
/// initializing a new `reqwest::Client` on every model list or engine creation.
///
/// `localhost` is 127.0.0.1 first, then ::1. Windows gives ::1 first, where Ollama and LM Studio do not listen, and the
/// client then waits 300 ms before it tries the other one: on every new connection, so after every key that cancelled a
/// request.
fn shared_client() -> reqwest::Client {
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .tcp_nodelay(true)
            .pool_max_idle_per_host(2)
            // Port 0: the port in the address is used.
            .resolve_to_addrs("localhost", &[SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), SocketAddr::from((Ipv6Addr::LOCALHOST, 0))])
            .build()
            .unwrap_or_default()
    });
    CLIENT.clone()
}

fn not_running(server: AIProvider) -> TabwiseError {
    TabwiseError(trf("{name} draait niet.", "{name} is not running.", &[("name", &server.title())]))
}

fn bad_status(server: AIProvider, status: u16) -> TabwiseError {
    TabwiseError(trf("{name} gaf status {status}.", "{name} returned status {status}.", &[("name", &server.title()), ("status", &status)]))
}

/// What a server that refused a request says about it.
async fn refused(server: AIProvider, response: reqwest::Response) -> TabwiseError {
    let status = response.status().as_u16();
    let object: Value = response.json().await.unwrap_or_default();
    let message = object.pointer("/error/message").or_else(|| object.get("error")).and_then(Value::as_str).unwrap_or("");
    TabwiseError(format!("{} {message}", bad_status(server, status)).trim().to_string())
}

/// The models on a local server; an error when it does not answer.
pub async fn list_local_models(settings: &AutocompleteSettings, server: AIProvider) -> Result<Vec<LocalModel>> {
    list_local_models_at(server, &base_url(settings, server)).await
}

pub async fn list_local_models_at(server: AIProvider, base: &str) -> Result<Vec<LocalModel>> {
    let client = shared_client();
    let url = if server == AIProvider::Ollama { format!("{base}/api/tags") } else { format!("{base}/v1/models") };
    let response = client.get(url).timeout(Duration::from_secs(5)).send().await.map_err(|_| not_running(server))?;
    if !response.status().is_success() {
        return Err(bad_status(server, response.status().as_u16()));
    }
    let object: Value = response.json().await.unwrap_or_default();
    let list = object.get("models").or_else(|| object.get("data")).and_then(Value::as_array).cloned().unwrap_or_default();
    Ok(list
        .iter()
        .filter_map(|m| {
            let name = m.get("name").or_else(|| m.get("id")).and_then(Value::as_str)?;
            Some(LocalModel { name: name.to_string(), size: m.get("size").and_then(Value::as_u64).unwrap_or(0) })
        })
        .filter(|m| AIProvider::is_chat_model(&m.name))
        .collect())
}

/// How suitable a model is for autocomplete, lower first: chat (instruct) models, then base models, code and math
/// models last (as on the Mac); smaller first within a group, since a suggestion has to come within a keystroke.
fn rank(model: &LocalModel) -> (u8, u64) {
    let lower = model.name.to_lowercase();
    let group = if ["code", "coder", "math", "vision", "-vl", "ocr"].iter().any(|w| lower.contains(w)) {
        2
    } else if lower.contains("base") || lower.contains("-text") || lower.contains("-pt") {
        1
    } else {
        0
    };
    (group, if model.size == 0 { u64::MAX } else { model.size })
}

/// The model to use: the one chosen in Settings, or the most suitable one the server has.
pub fn choose_model(settings: &AutocompleteSettings, models: &[LocalModel]) -> Option<String> {
    let chosen = settings.model.trim();
    if !chosen.is_empty() {
        return Some(chosen.to_string());
    }
    models.iter().min_by_key(|m| rank(m)).map(|m| m.name.clone())
}

/// How a request is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Backend {
    Ollama,
    LmStudio,
}

/// The model a request goes to.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineTarget {
    pub backend: Backend,
    pub provider: AIProvider,
    pub base_url: String,
    pub model: String,
    /// Ollama: the same context as Nook's brain uses for this model, so switching between Nook's chat and
    /// autocomplete never makes Ollama load the model again.
    pub num_ctx: u32,
}

impl EngineTarget {
    /// Autocomplete prompts are short (~1–1.5k tokens max): capping Ollama's `num_ctx` at 4096 avoids allocating
    /// 16k–32k KV caches (1–4 GB extra VRAM/RAM that often spills layers to CPU on Windows laptops).
    const AUTOCOMPLETE_NUM_CTX: u32 = 4_096;

    pub fn local(server: AIProvider, model: &str, base_url: &str) -> Self {
        Self {
            backend: if server == AIProvider::Lmstudio { Backend::LmStudio } else { Backend::Ollama },
            provider: server,
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            num_ctx: profile_for_server_model(model).context_tokens.min(Self::AUTOCOMPLETE_NUM_CTX),
        }
    }

    pub fn with_base_url(mut self, base: &str) -> Self {
        self.base_url = base.trim_end_matches('/').to_string();
        self
    }

    /// "Ollama · qwen3:4b".
    pub fn label(&self) -> String {
        format!("{} · {}", self.provider.title(), self.model)
    }
}

/// Decides token by token whether the model is still sure enough (the Mac's certainty thresholds).
#[derive(Debug, Clone)]
pub struct ConfidenceGate {
    options: CompletionOptions,
    sequence: f32,
    tokens: usize,
}

impl ConfidenceGate {
    pub fn new(options: CompletionOptions) -> Self {
        Self { options, sequence: 1.0, tokens: 0 }
    }

    /// Whether a token with this log probability may still be part of the suggestion.
    pub fn admit(&mut self, logprob: f32) -> bool {
        let probability = logprob.exp();
        let bar = if self.tokens == 0 { self.options.min_first_probability } else { self.options.min_probability };
        if probability < bar || self.sequence * probability < self.options.min_sequence_probability {
            return false;
        }
        self.sequence *= probability;
        self.tokens += 1;
        true
    }

    pub fn tokens(&self) -> usize {
        self.tokens
    }
}

/// Whether `token` goes on with the word before it (a letter, digit or apostrophe first).
pub fn continues_word(token: &str) -> bool {
    token.chars().next().is_some_and(|c| c.is_alphanumeric() || "'’".contains(c))
}

/// Text written so far and how it ended, while a stream is read.
#[derive(Debug, Default)]
struct Collector {
    text: String,
    truncated: bool,
    unfinished: bool,
    /// The gate said no: stop reading.
    stopped: bool,
    logprobs: bool,
}

impl Collector {
    /// Adds a piece of text with the log probabilities of its tokens, when the server gave them.
    fn push(&mut self, text: &str, tokens: &[(String, f32)], gate: &mut ConfidenceGate) {
        if self.stopped {
            return;
        }
        if tokens.is_empty() {
            self.text.push_str(text);
            return;
        }
        self.logprobs = true;
        for (token, logprob) in tokens {
            if !gate.admit(*logprob) {
                self.unfinished = continues_word(token) && self.text.chars().last().is_some_and(|c| c.is_alphanumeric());
                self.stopped = true;
                return;
            }
            self.text.push_str(token);
        }
    }

    fn result(self, gate: &ConfidenceGate) -> Option<CompletionResult> {
        // Not sure of the first token: no suggestion at all.
        if self.logprobs && gate.tokens() == 0 {
            return None;
        }
        Some(CompletionResult { text: self.text, truncated: self.truncated, unfinished: self.unfinished })
    }
}

/// What the model answered, for the controller and the Playground.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineOutput {
    pub result: Option<CompletionResult>,
    /// Everything the model wrote before the gate cut it.
    pub raw: String,
    /// The server gave token probabilities, so the certainty thresholds applied.
    pub confidence: bool,
    pub milliseconds: u64,
    /// The prompt exactly as the model read it (for the Playground; never logged or stored).
    pub prompt: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StreamError {
    Message(String),
    Object { message: Option<String> },
}

impl StreamError {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Message(s) => Some(s.as_str()),
            Self::Object { message } => message.as_deref(),
        }
    }
}

#[derive(Deserialize)]
struct OllamaLogprob {
    token: String,
    logprob: f32,
}

#[derive(Deserialize)]
struct OllamaStreamChunk {
    #[serde(default)]
    response: String,
    #[serde(default)]
    done: bool,
    done_reason: Option<String>,
    #[serde(default)]
    logprobs: Vec<OllamaLogprob>,
    error: Option<StreamError>,
}

#[derive(Deserialize)]
struct OpenAiLogprobs {
    #[serde(default)]
    tokens: Vec<String>,
    #[serde(default)]
    token_logprobs: Vec<Option<f32>>,
}

#[derive(Deserialize)]
struct OpenAiChoice {
    #[serde(default)]
    text: String,
    finish_reason: Option<String>,
    logprobs: Option<OpenAiLogprobs>,
}

#[derive(Deserialize)]
struct OpenAiStreamChunk {
    #[serde(default)]
    choices: Vec<OpenAiChoice>,
    error: Option<StreamError>,
}

/// A model on a server, ready for requests. Remembers each model's chat format.
pub struct Engine {
    target: EngineTarget,
    client: reqwest::Client,
    templates: Mutex<HashMap<String, ChatTemplate>>,
    /// When the model last answered: it was in memory then.
    used: Mutex<Option<Instant>>,
    /// Held while the model loads (see [`Self::load`]).
    loading: Arc<tokio::sync::Mutex<()>>,
}

impl Engine {
    pub fn new(target: EngineTarget) -> Self {
        Self { target, client: shared_client(), templates: Mutex::new(HashMap::new()), used: Mutex::new(None), loading: Default::default() }
    }

    pub fn target(&self) -> &EngineTarget {
        &self.target
    }

    /// The chat format of the model (asked once): Ollama reports its template, LM Studio is guessed from the name.
    async fn template(&self) -> ChatTemplate {
        if let Some(found) = self.templates.lock().unwrap_or_else(|e| e.into_inner()).get(&self.target.model) {
            return *found;
        }
        let template = match self.target.backend {
            Backend::Ollama => {
                let url = format!("{}/api/show", self.target.base_url);
                let request = self.client.post(url).timeout(Duration::from_secs(10)).json(&json!({"model": self.target.model}));
                let shown: Option<Value> = match request.send().await {
                    Ok(response) if response.status().is_success() => response.json().await.ok(),
                    Ok(response) if response.status().is_client_error() => Some(Value::Null),
                    _ => None,
                };
                // No answer (a busy server): asked again next time, or a chat model would be written to as a base model
                // for as long as the app runs.
                let Some(shown) = shown else { return ChatTemplate::Document };
                let text = shown.get("template").and_then(Value::as_str).unwrap_or("");
                let detected = ChatTemplate::detect(text);
                if is_chat_model(&self.target.model, detected != ChatTemplate::Document) {
                    detected
                } else {
                    ChatTemplate::Document
                }
            }
            Backend::LmStudio => {
                let guessed = ChatTemplate::guess(&self.target.model);
                if is_chat_model(&self.target.model, guessed != ChatTemplate::Document) {
                    guessed
                } else {
                    ChatTemplate::Document
                }
            }
        };
        self.templates.lock().unwrap_or_else(|e| e.into_inner()).insert(self.target.model.clone(), template);
        template
    }

    fn mark_used(&self) {
        *self.used.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }

    /// The server may have taken the model out of memory since it last answered, or never loaded it.
    pub fn is_cold(&self) -> bool {
        let used = *self.used.lock().unwrap_or_else(|e| e.into_inner());
        used.is_none_or(|at| at.elapsed() >= Duration::from_secs(KEEP_ALIVE_MINUTES * 60))
    }

    /// Makes sure the model is in memory before a request a key may cancel. Ollama stops loading when the request it loads
    /// for goes away, so while someone types on, a model of a few seconds would start loading at every key and never get
    /// there. This load runs on when the caller is dropped, and only one runs at a time.
    pub async fn load(self: &Arc<Self>, prompt: &CompletionPrompt) -> Result<()> {
        if !self.is_cold() {
            return Ok(());
        }
        let Ok(guard) = self.loading.clone().try_lock_owned() else {
            // Already loading: wait for that one.
            drop(self.loading.lock().await);
            return Ok(());
        };
        let (engine, prompt) = (self.clone(), prompt.clone());
        let load = tokio::spawn(async move {
            let _guard = guard;
            engine.warm(&prompt).await
        });
        load.await.unwrap_or_else(|e| Err(TabwiseError(e.to_string())))
    }

    /// Loads the model into memory and prefills its KV cache for `prompt`, so the first suggestion comes quickly.
    pub async fn warm(&self, prompt: &CompletionPrompt) -> Result<()> {
        let template = self.template().await;
        let raw_prompt = template.render(prompt);
        let server = self.target.provider;
        let (request, body) = match self.target.backend {
            Backend::Ollama => (
                self.client.post(format!("{}/api/generate", self.target.base_url)),
                json!({
                    "model": self.target.model,
                    "prompt": raw_prompt,
                    "raw": true,
                    "stream": false,
                    "keep_alive": format!("{KEEP_ALIVE_MINUTES}m"),
                    "options": {
                        "num_predict": 1,
                        "num_ctx": self.target.num_ctx,
                        "temperature": 0.0,
                        "top_k": 1,
                    },
                }),
            ),
            Backend::LmStudio => (
                self.client.post(format!("{}/v1/completions", self.target.base_url)),
                json!({
                    "model": self.target.model,
                    "prompt": raw_prompt,
                    "stream": false,
                    "max_tokens": 1,
                    "temperature": 0.0,
                }),
            ),
        };
        let response = request.timeout(LOAD_TIMEOUT).json(&body).send().await.map_err(|_| not_running(server))?;
        if !response.status().is_success() {
            return Err(refused(server, response).await);
        }
        self.mark_used();
        Ok(())
    }

    /// Continues the text of `prompt`. `Ok` with `result: None` when the model was not sure enough.
    pub async fn complete(&self, prompt: &CompletionPrompt, options: &CompletionOptions) -> Result<EngineOutput> {
        let start = Instant::now();
        let mut output = self.complete_local(prompt, options).await?;
        output.milliseconds = start.elapsed().as_millis() as u64;
        Ok(output)
    }

    async fn complete_local(&self, prompt: &CompletionPrompt, options: &CompletionOptions) -> Result<EngineOutput> {
        let template = self.template().await;
        let raw_prompt = template.render(prompt);
        let stops = template.stops();
        let mut gate = ConfidenceGate::new(*options);
        let mut collector = Collector::default();
        let server = self.target.provider;
        let (request, body) = match self.target.backend {
            Backend::Ollama => (
                self.client.post(format!("{}/api/generate", self.target.base_url)),
                json!({
                    "model": self.target.model,
                    "prompt": raw_prompt,
                    "raw": true,
                    "stream": true,
                    "keep_alive": format!("{KEEP_ALIVE_MINUTES}m"),
                    "logprobs": true,
                    "options": {
                        "num_predict": options.max_tokens,
                        "num_ctx": self.target.num_ctx,
                        "temperature": 0.0,
                        "top_k": 1,
                        "stop": stops,
                    },
                }),
            ),
            Backend::LmStudio => (
                self.client.post(format!("{}/v1/completions", self.target.base_url)),
                json!({
                    "model": self.target.model,
                    "prompt": raw_prompt,
                    "stream": true,
                    "max_tokens": options.max_tokens,
                    "temperature": 0.0,
                    "logprobs": 1,
                    "stop": stops,
                }),
            ),
        };
        let response = request.timeout(Duration::from_secs(60)).json(&body).send().await.map_err(|_| not_running(server))?;
        if !response.status().is_success() {
            return Err(refused(server, response).await);
        }
        self.mark_used();
        let mut stream = Box::pin(lines(response.bytes_stream().map(|r| r.map_err(|e| TabwiseError(e.to_string())))));
        let mut token_buf: Vec<(String, f32)> = Vec::new();
        while let Some(line) = stream.next().await {
            let line = line?;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let data = line.strip_prefix("data:").map(str::trim).unwrap_or(line);
            if data == "[DONE]" {
                break;
            }
            if self.target.backend == Backend::Ollama {
                let Ok(chunk) = serde_json::from_str::<OllamaStreamChunk>(data) else { continue };
                if let Some(error) = chunk.error {
                    let message = error.as_str().unwrap_or(tr("onbekende fout", "unknown error"));
                    return Err(TabwiseError(format!("{}: {message}", server.title())));
                }
                token_buf.clear();
                token_buf.extend(chunk.logprobs.into_iter().map(|t| (t.token, t.logprob)));
                collector.push(&chunk.response, &token_buf, &mut gate);
                if chunk.done {
                    collector.truncated = chunk.done_reason.as_deref() == Some("length");
                    break;
                }
            } else {
                let Ok(chunk) = serde_json::from_str::<OpenAiStreamChunk>(data) else { continue };
                if let Some(error) = chunk.error {
                    let message = error.as_str().unwrap_or(tr("onbekende fout", "unknown error"));
                    return Err(TabwiseError(format!("{}: {message}", server.title())));
                }
                if let Some(choice) = chunk.choices.into_iter().next() {
                    token_buf.clear();
                    if let Some(lp) = choice.logprobs {
                        token_buf.extend(lp.tokens.into_iter().zip(lp.token_logprobs).filter_map(|(t, v)| Some((t, v?))));
                    }
                    collector.push(&choice.text, &token_buf, &mut gate);
                    if let Some(reason) = choice.finish_reason {
                        collector.truncated = reason == "length";
                        break;
                    }
                }
            }
            if collector.stopped {
                // Dropping the stream closes the connection: the server stops writing.
                break;
            }
        }
        let raw = collector.text.clone();
        let confidence = collector.logprobs;
        Ok(EngineOutput { result: collector.result(&gate), raw, confidence, milliseconds: 0, prompt: raw_prompt })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_servers_and_addresses() {
        let mut s = AutocompleteSettings::default();
        assert_eq!(servers(&s), vec![AIProvider::Ollama, AIProvider::Lmstudio]);
        s.local_server = LocalServer::Lmstudio;
        assert_eq!(servers(&s), vec![AIProvider::Lmstudio]);
        assert_eq!(base_url(&s, AIProvider::Lmstudio), "http://localhost:1234");
        s.ollama_url = "pc.local:11434/".into();
        assert_eq!(base_url(&s, AIProvider::Ollama), "http://pc.local:11434");
    }

    #[test]
    fn chooses_models() {
        let models = vec![
            LocalModel { name: "qwen2.5-coder:1.5b".into(), size: 1 },
            LocalModel { name: "gemma3:4b".into(), size: 3_000 },
            LocalModel { name: "qwen3:1.7b".into(), size: 1_400 },
            LocalModel { name: "llama3.2:3b-text".into(), size: 900 },
        ];
        let mut s = AutocompleteSettings::default();
        assert_eq!(choose_model(&s, &models).as_deref(), Some("qwen3:1.7b"));
        s.model = "llama3.2:3b-text".into();
        assert_eq!(choose_model(&s, &models).as_deref(), Some("llama3.2:3b-text"));
        assert_eq!(choose_model(&AutocompleteSettings::default(), &[]), None);
    }

    #[test]
    fn gate_follows_eagerness() {
        let options = CompletionOptions::new(8, 0.5);
        let mut gate = ConfidenceGate::new(options);
        assert!(gate.admit(-0.1));
        assert!(gate.admit(-0.5));
        // 1% sure: stop.
        assert!(!gate.admit((0.01f32).ln()));
        assert_eq!(gate.tokens(), 2);
        let mut first = ConfidenceGate::new(options);
        assert!(!first.admit((0.1f32).ln()));
    }

    #[test]
    fn collector_stops_mid_word() {
        let options = CompletionOptions::new(8, 0.5);
        let mut gate = ConfidenceGate::new(options);
        let mut c = Collector::default();
        c.push(" see you", &[(" see".into(), -0.1), (" you".into(), -0.2)], &mut gate);
        c.push(" tom", &[(" tom".into(), -0.3)], &mut gate);
        c.push("orrow", &[("orrow".into(), -4.0)], &mut gate);
        assert!(c.stopped);
        let result = c.result(&gate).unwrap();
        assert_eq!(result.text, " see you tom");
        assert!(result.unfinished);
        // Unsure of the first token: nothing.
        let mut gate = ConfidenceGate::new(options);
        let mut c = Collector::default();
        c.push(" maybe", &[(" maybe".into(), -5.0)], &mut gate);
        assert!(c.result(&gate).is_none());
        // Without probabilities everything is kept.
        let mut gate = ConfidenceGate::new(options);
        let mut c = Collector::default();
        c.push(" see you", &[], &mut gate);
        assert_eq!(c.result(&gate).unwrap().text, " see you");
    }

    #[test]
    fn targets() {
        let t = EngineTarget::local(AIProvider::Ollama, "qwen3:4b", "http://localhost:11434/");
        assert_eq!(t.label(), "Ollama · qwen3:4b");
        assert_eq!(t.base_url, "http://localhost:11434");
        assert!(t.num_ctx >= 4096);
        assert_eq!(EngineTarget::local(AIProvider::Lmstudio, "gemma-3-4b-pt", "x").backend, Backend::LmStudio);
    }

    /// A small server answering requests by path, to test the streams for real.
    async fn serve(routes: Vec<(&'static str, &'static str)>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { break };
                let routes = routes.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buf[..n]).to_string();
                    let path = request.split_whitespace().nth(1).unwrap_or("").to_string();
                    let body = routes.iter().find(|(p, _)| *p == path).map(|(_, b)| *b).unwrap_or("{}");
                    let response = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn ollama_raw_generate_with_logprobs() {
        let generate = "{\"response\":\" see\",\"logprobs\":[{\"token\":\" see\",\"logprob\":-0.05}]}\n\
{\"response\":\" you\",\"logprobs\":[{\"token\":\" you\",\"logprob\":-0.1}]}\n\
{\"response\":\" later\",\"logprobs\":[{\"token\":\" later\",\"logprob\":-6.0}]}\n\
{\"response\":\"\",\"done\":true,\"done_reason\":\"stop\"}\n";
        let base = serve(vec![("/api/show", "{\"template\":\"<|im_start|>user\"}"), ("/api/generate", generate)]).await;
        let engine = Engine::new(EngineTarget::local(AIProvider::Ollama, "qwen2.5:3b-instruct", &base));
        let prompt = CompletionPrompt { context: String::new(), text: "I will".into() };
        let output = engine.complete(&prompt, &CompletionOptions::new(8, 0.5)).await.unwrap();
        assert!(output.confidence);
        assert_eq!(output.result.unwrap().text, " see you");
        assert!(output.prompt.ends_with("<|im_start|>assistant\nI will"));
    }

    #[tokio::test]
    async fn ollama_without_logprobs_and_base_model() {
        let generate = "{\"response\":\" see you\"}\n{\"response\":\" tomor\",\"done\":true,\"done_reason\":\"length\"}\n";
        let base = serve(vec![("/api/show", "{\"template\":\"{{ .Prompt }}\"}"), ("/api/generate", generate)]).await;
        let engine = Engine::new(EngineTarget::local(AIProvider::Ollama, "llama3.2:3b-text", &base));
        let prompt = CompletionPrompt { context: "About the author:\nAnna".into(), text: "I will".into() };
        let output = engine.complete(&prompt, &CompletionOptions::new(8, 0.5)).await.unwrap();
        assert!(!output.confidence);
        let result = output.result.unwrap();
        assert_eq!(result.text, " see you tomor");
        assert!(result.truncated);
        assert_eq!(output.prompt, "About the author:\nAnna\n\nI will");
    }

    #[tokio::test]
    async fn lm_studio_completions_stream() {
        let sse = "data: {\"choices\":[{\"text\":\" see\",\"logprobs\":{\"tokens\":[\" see\"],\"token_logprobs\":[-0.1]},\"finish_reason\":null}]}\n\n\
data: {\"choices\":[{\"text\":\" you\",\"logprobs\":null,\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let base = serve(vec![("/v1/completions", sse)]).await;
        let engine = Engine::new(EngineTarget::local(AIProvider::Lmstudio, "gemma-3-4b-pt", &base));
        let prompt = CompletionPrompt { context: String::new(), text: "I will".into() };
        let output = engine.complete(&prompt, &CompletionOptions::new(8, 0.5)).await.unwrap();
        assert_eq!(output.result.unwrap().text, " see you");
    }

    #[tokio::test]
    async fn lists_models() {
        let tags = "{\"models\":[{\"name\":\"qwen3:4b\",\"size\":2500},{\"name\":\"nomic-embed-text\",\"size\":10}]}";
        let base = serve(vec![("/api/tags", tags)]).await;
        let models = list_local_models_at(AIProvider::Ollama, &base).await.unwrap();
        assert_eq!(models, vec![LocalModel { name: "qwen3:4b".into(), size: 2500 }]);
        assert!(list_local_models_at(AIProvider::Ollama, "http://127.0.0.1:9").await.is_err());
    }

    #[tokio::test]
    async fn warm_prefills() {
        let prompt = CompletionPrompt { context: "Message to Claude".into(), text: String::new() };

        // Nothing listening: an error, not a hang.
        let missing = Engine::new(EngineTarget::local(AIProvider::Ollama, "qwen3:4b", "http://127.0.0.1:9"));
        assert!(missing.warm(&prompt).await.is_err());

        // Ollama local warm hits /api/show + /api/generate.
        let ollama_base =
            serve(vec![("/api/show", "{\"template\":\"<|im_start|>user\"}"), ("/api/generate", "{\"response\":\"\",\"done\":true}")]).await;
        let ollama = Engine::new(EngineTarget::local(AIProvider::Ollama, "qwen3:4b", &ollama_base));
        assert!(ollama.warm(&prompt).await.is_ok());

        // LM Studio local warm hits /v1/completions.
        let lms_base = serve(vec![("/v1/completions", "{\"choices\":[{\"text\":\"\"}]}")]).await;
        let lms = Engine::new(EngineTarget::local(AIProvider::Lmstudio, "gemma-3-4b-pt", &lms_base));
        assert!(lms.warm(&prompt).await.is_ok());
    }

    /// A server on both loopback addresses with the same port, each answering with its own model.
    async fn serve_tags(listener: tokio::net::TcpListener, model: &'static str) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = vec![0u8; 4096];
            let _ = socket.read(&mut buf).await;
            let body = format!("{{\"models\":[{{\"name\":\"{model}\"}}]}}");
            let response = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            let _ = socket.write_all(response.as_bytes()).await;
        }
    }

    #[tokio::test]
    async fn localhost_is_ipv4_first() {
        let v4 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = v4.local_addr().unwrap().port();
        // No IPv6 on this computer: nothing to choose.
        let Ok(v6) = tokio::net::TcpListener::bind(("::1", port)).await else { return };
        let v4 = tokio::spawn(serve_tags(v4, "four"));
        tokio::spawn(serve_tags(v6, "six"));
        let base = format!("http://localhost:{port}");
        assert_eq!(list_local_models_at(AIProvider::Ollama, &base).await.unwrap()[0].name, "four");
        // A server on ::1 only is still found.
        v4.abort();
        let _ = v4.await;
        assert_eq!(list_local_models_at(AIProvider::Ollama, &base).await.unwrap()[0].name, "six");
    }

    /// An Ollama that takes `delay` to answer `/api/generate` and counts the requests, and those that were cancelled.
    async fn slow_ollama(delay: Duration) -> (String, Arc<[std::sync::atomic::AtomicUsize; 2]>) {
        use std::sync::atomic::Ordering::SeqCst;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let counts: Arc<[std::sync::atomic::AtomicUsize; 2]> = Default::default();
        let shared = counts.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let counts = shared.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let generate = String::from_utf8_lossy(&buf[..n]).contains("/api/generate");
                    if generate {
                        counts[0].fetch_add(1, SeqCst);
                        tokio::select! {
                            _ = tokio::time::sleep(delay) => {}
                            _ = async { while socket.read(&mut buf).await.is_ok_and(|n| n > 0) {} } => {
                                counts[1].fetch_add(1, SeqCst);
                                return;
                            }
                        }
                    }
                    let body = "{\"response\":\" ok\",\"done\":true}";
                    let response = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        (format!("http://{addr}"), counts)
    }

    #[tokio::test]
    async fn loading_survives_the_keys_typed_meanwhile() {
        use std::sync::atomic::Ordering::SeqCst;
        let (base, counts) = slow_ollama(Duration::from_millis(400)).await;
        let engine = Arc::new(Engine::new(EngineTarget::local(AIProvider::Ollama, "qwen3:4b", &base)));
        let prompt = CompletionPrompt { context: String::new(), text: "I will".into() };
        assert!(engine.is_cold());
        // Keys typed while the model loads: each drops the request before it.
        for _ in 0..4 {
            assert!(tokio::time::timeout(Duration::from_millis(50), engine.load(&prompt)).await.is_err());
        }
        engine.load(&prompt).await.unwrap();
        assert!(!engine.is_cold());
        assert_eq!((counts[0].load(SeqCst), counts[1].load(SeqCst)), (1, 0), "one load, not cancelled");
        // In memory: nothing is sent.
        engine.load(&prompt).await.unwrap();
        assert_eq!(counts[0].load(SeqCst), 1);
        // Nothing listening: the reason, and still cold.
        let missing = Arc::new(Engine::new(EngineTarget::local(AIProvider::Ollama, "qwen3:4b", "http://127.0.0.1:9")));
        assert!(missing.load(&prompt).await.is_err());
        assert!(missing.is_cold());
    }

    #[tokio::test]
    async fn asks_for_the_template_again_after_no_answer() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            // Busy the first time, then the template; after that nobody answers.
            for (status, body) in [("503 Busy", "{}"), ("200 OK", "{\"template\":\"<|im_start|>user\"}")] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let _ = socket.read(&mut vec![0u8; 4096]).await;
                let response = format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });
        let engine = Engine::new(EngineTarget::local(AIProvider::Ollama, "qwen2.5:3b-instruct", &base));
        assert_eq!(engine.template().await, ChatTemplate::Document);
        assert_eq!(engine.template().await, ChatTemplate::ChatMl { think: false });
        assert_eq!(engine.template().await, ChatTemplate::ChatMl { think: false }, "remembered");
    }
}
