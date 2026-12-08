//! One completion from `llama-server`, streamed token by token. Reading stops (and the connection closes, which stops
//! the server) as soon as the suggestion is long enough, the model is no longer sure, the line ends, or a newer key
//! cancelled it.

use std::io::{BufRead, BufReader};
use std::time::Duration;

use serde_json::Value;

use crate::suggest::{finished_words, CompletionOptions, CompletionResult};

/// Decides token by token whether the model is still sure enough.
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

    pub fn admit(&mut self, probability: f32) -> bool {
        let bar = if self.tokens == 0 { self.options.min_first_probability } else { self.options.min_probability };
        if probability < bar || self.sequence * probability < self.options.min_sequence_probability {
            return false;
        }
        self.sequence *= probability;
        self.tokens += 1;
        true
    }
}

/// What a [`WordGate`] says about the next token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Admit,
    /// Stop here and keep what came before.
    Stop,
    /// Show nothing: the model is not sure enough of the first word.
    Reject,
}

/// Decides whether a suggestion is worth showing: first on its whole first word (how likely the model finds that word,
/// the letters it heals included), then token by token for the rest.
#[derive(Debug, Clone)]
pub struct WordGate {
    options: CompletionOptions,
    word: f32,
    sequence: f32,
    first_done: bool,
}

impl WordGate {
    pub fn new(options: CompletionOptions, start_probability: f32) -> Self {
        Self { options, word: start_probability, sequence: 1.0, first_done: false }
    }

    /// `text`: the suggestion so far (with the healed letters); `token` comes next with probability `p`.
    pub fn step(&mut self, text: &str, token: &str, p: f32) -> Step {
        if !self.first_done {
            let has_word = text.chars().any(char::is_alphanumeric);
            if !(has_word && !continues_word(token)) {
                self.word *= p;
                return Step::Admit;
            }
            self.first_done = true;
            if self.word < self.options.min_first_probability {
                return Step::Reject;
            }
            self.sequence = self.word;
        }
        if p < self.options.min_probability || self.sequence * p < self.options.min_sequence_probability {
            return Step::Stop;
        }
        self.sequence *= p;
        Step::Admit
    }

    /// Whether the first word is complete and sure enough to show.
    pub fn first_word_done(&self) -> bool {
        self.first_done
    }

    /// At the end: whether the first word (maybe the only one) was sure enough.
    pub fn finish(&self) -> bool {
        self.first_done || self.word >= self.options.min_first_probability
    }
}

pub fn continues_word(token: &str) -> bool {
    token.chars().next().is_some_and(|c| c.is_alphanumeric() || "'’".contains(c))
}

/// The probability of the token in a streamed chunk, in either of llama-server's formats.
fn token_probability(chunk: &Value) -> Option<f32> {
    let entry = chunk.get("completion_probabilities")?.as_array()?.first()?;
    if let Some(logprob) = entry.get("logprob").and_then(Value::as_f64) {
        return Some((logprob as f32).exp());
    }
    if let Some(prob) = entry.get("prob").and_then(Value::as_f64) {
        return Some(prob as f32);
    }
    // Older format: {"content": "x", "probs": [{"tok_str": "x", "prob": 0.9}, …]}
    let content = entry.get("content").and_then(Value::as_str)?;
    entry
        .get("probs")?
        .as_array()?
        .iter()
        .find_map(|p| (p.get("tok_str").and_then(Value::as_str) == Some(content)).then(|| p.get("prob").and_then(Value::as_f64)).flatten())
        .map(|p| p as f32)
}

pub struct Client {
    agent: ureq::Agent,
    base_url: String,
    authorization: String,
}

impl Client {
    pub fn new(base_url: &str, api_key: &str) -> Self {
        // Kept alive between requests: no new connection per key.
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(2))
            .timeout_read(Duration::from_secs(20))
            .max_idle_connections_per_host(2)
            .build();
        Self { agent, base_url: base_url.trim_end_matches('/').to_string(), authorization: format!("Bearer {api_key}") }
    }

    /// One streamed request; `on_token(text, probability)` returns false to stop reading (which closes the
    /// connection, and the server stops). `Ok(false)` when cancelled.
    fn stream(
        &self,
        prompt: &str,
        grammar: Option<String>,
        n_predict: usize,
        cancelled: &dyn Fn() -> bool,
        on_token: &mut dyn FnMut(&str, Option<f32>) -> bool,
    ) -> Result<bool, String> {
        let mut body = serde_json::json!({
            "prompt": prompt,
            "n_predict": n_predict,
            "temperature": 0.0,
            "top_k": 1,
            "stream": true,
            "cache_prompt": true,
            "n_probs": 1,
            "id_slot": 0,
            "stop": ["\n", "\r"],
        });
        if let Some(grammar) = grammar {
            body["grammar"] = Value::String(grammar);
        }
        let response = self
            .agent
            .post(&format!("{}/completion", self.base_url))
            .set("Authorization", &self.authorization)
            .send_json(body)
            .map_err(|e| format!("llama-server: {e}"))?;
        let reader = BufReader::new(response.into_reader());
        for line in reader.lines() {
            if cancelled() {
                return Ok(false);
            }
            let line = line.map_err(|e| format!("llama-server: {e}"))?;
            let Some(data) = line.strip_prefix("data: ") else { continue };
            let Ok(chunk) = serde_json::from_str::<Value>(data) else { continue };
            let content = chunk.get("content").and_then(Value::as_str).unwrap_or("");
            if !content.is_empty() && !on_token(content, token_probability(&chunk)) {
                break;
            }
            if chunk.get("stop").and_then(Value::as_bool) == Some(true) {
                break;
            }
        }
        Ok(!cancelled())
    }

    /// The 40 most likely next tokens after `prompt` with their probabilities, most likely first.
    fn top_tokens(&self, prompt: &str) -> Result<Vec<(String, f32)>, String> {
        let body = serde_json::json!({
            "prompt": prompt, "n_predict": 1, "temperature": 0.0, "top_k": 1,
            "cache_prompt": true, "n_probs": 40, "id_slot": 0,
        });
        let value: Value = self
            .agent
            .post(&format!("{}/completion", self.base_url))
            .set("Authorization", &self.authorization)
            .send_json(body)
            .map_err(|e| format!("llama-server: {e}"))?
            .into_json()
            .map_err(|e| format!("llama-server: {e}"))?;
        let entry = &value["completion_probabilities"][0];
        let list = entry.get("top_logprobs").or_else(|| entry.get("probs")).and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(list
            .iter()
            .filter_map(|t| {
                let token = t.get("token").or_else(|| t.get("tok_str")).and_then(Value::as_str)?;
                let p = t
                    .get("logprob")
                    .and_then(Value::as_f64)
                    .map(|l| (l as f32).exp())
                    .or_else(|| t.get("prob").and_then(Value::as_f64).map(|p| p as f32))
                    .unwrap_or(0.0);
                Some((token.to_string(), p))
            })
            .collect())
    }

    /// The first tokens of the answer, which together start with `prefix`: picked from the model's most likely tokens
    /// (no grammar, so no slowdown), with how likely they are given the letters already typed. `Ok(None)` when none
    /// fits; `Err` stays an error.
    fn heal(&self, prompt: &str, prefix: &str, cancelled: &dyn Fn() -> bool) -> Result<Option<(String, f32)>, String> {
        let mut head = String::new();
        let mut probability = 1.0f32;
        for _ in 0..4 {
            if cancelled() {
                return Ok(Some((String::new(), 0.0)));
            }
            let need = &prefix[head.len()..];
            let tops = self.top_tokens(&format!("{prompt}{head}"))?;
            let fitting: Vec<&(String, f32)> =
                tops.iter().filter(|(t, _)| !t.is_empty() && (t.starts_with(need) || need.starts_with(t.as_str()))).collect();
            let Some((token, p)) = fitting.first() else {
                return Ok(None);
            };
            // Among the tokens that fit what was typed, how likely this one is.
            let total: f32 = fitting.iter().map(|(_, p)| *p).sum();
            probability *= if total > 0.0 { p / total } else { 0.5 };
            head.push_str(token);
            if head.len() >= prefix.len() {
                return Ok(Some((head, probability)));
            }
        }
        Ok(None)
    }

    /// Writes on from `prompt`; the answer starts with `prefix` (token healing, see `prompt::heal_split`), which is
    /// taken off again. `None` when `cancelled()` said so before the answer was complete.
    ///
    /// The prefix comes from the model's most likely tokens, or else from a grammar for only the first few tokens (a
    /// grammar makes every token slower); the rest is a normal request that reuses the cache.
    pub fn complete(
        &self,
        prompt: &str,
        prefix: &str,
        options: CompletionOptions,
        cancelled: &dyn Fn() -> bool,
        on_partial: &mut dyn FnMut(&str),
    ) -> Result<Option<CompletionResult>, String> {
        let mut head = String::new();
        let mut start_probability = 1.0f32;
        if !prefix.is_empty() {
            if let Some((found, p)) = self.heal(prompt, prefix, cancelled)? {
                if cancelled() {
                    return Ok(None);
                }
                head = found;
                start_probability = p;
                if let Some(i) = head.find(['\n', '\r']) {
                    head.truncate(i);
                    let text = head.get(prefix.len()..).unwrap_or("").to_string();
                    return Ok(Some(CompletionResult { text, ..Default::default() }));
                }
            }
        }
        if !prefix.is_empty() && head.is_empty() {
            // None of the likely tokens fits the typed letters: an unusual word, so the model is not sure of it.
            start_probability = 0.3;
            let literal = prefix.replace('\\', "\\\\").replace('"', "\\\"");
            let grammar = format!("root ::= \"{literal}\" [^\\n\\r]*");
            let mut ended = false;
            let ok = self.stream(prompt, Some(grammar), prefix.chars().count() + 1, cancelled, &mut |content, _| {
                if content.contains(['\n', '\r']) {
                    ended = true;
                    return false;
                }
                head.push_str(content);
                head.len() < prefix.len()
            })?;
            if !ok {
                return Ok(None);
            }
            if !head.starts_with(prefix) {
                return Ok(Some(CompletionResult::default()));
            }
            if ended {
                return Ok(Some(CompletionResult { text: head[prefix.len()..].to_string(), ..Default::default() }));
            }
        }
        let full_prompt = format!("{prompt}{head}");
        let mut gate = WordGate::new(options, start_probability);
        let mut result = CompletionResult { text: head.clone(), ..Default::default() };
        let mut tokens = 0usize;
        let mut rejected = false;
        let ok = self.stream(&full_prompt, None, options.max_tokens, cancelled, &mut |content, probability| {
            match gate.step(&result.text, content, probability.unwrap_or(1.0)) {
                Step::Admit => {}
                Step::Reject => {
                    rejected = true;
                    return false;
                }
                Step::Stop => {
                    // Unsure here: a half word is never shown.
                    result.unfinished = continues_word(content) && !result.text.ends_with(char::is_whitespace);
                    return false;
                }
            }
            if content.contains(['\n', '\r']) {
                return false;
            }
            result.text.push_str(content);
            tokens += 1;
            if gate.first_word_done() {
                on_partial(result.text.get(prefix.len()..).unwrap_or(""));
            }
            // Enough whole words (the newest token started the next one): stop instead of waiting for the limit.
            if finished_words(result.text.get(prefix.len()..).unwrap_or("")) >= options.max_words {
                return false;
            }
            if tokens >= options.max_tokens {
                result.truncated = true;
                return false;
            }
            true
        })?;
        if !ok {
            return Ok(None);
        }
        if rejected || !gate.finish() {
            return Ok(Some(CompletionResult::default()));
        }
        result.text = result.text.get(prefix.len()..).unwrap_or("").to_string();
        Ok(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_probability_formats() {
        let new = serde_json::json!({"content":"x","completion_probabilities":[{"token":"x","logprob":-0.105}]});
        assert!((token_probability(&new).unwrap() - 0.9).abs() < 0.01);
        let old = serde_json::json!({"content":"x","completion_probabilities":[{"content":"x","probs":[{"tok_str":"y","prob":0.1},{"tok_str":"x","prob":0.8}]}]});
        assert_eq!(token_probability(&old), Some(0.8));
    }

    #[test]
    fn word_gate_judges_the_whole_first_word() {
        let options = CompletionOptions::new(6, 0.5);
        // " volg" healed to " volgende" with 0.9, then " week": the word is sure, the rest goes on.
        let mut gate = WordGate::new(options, 0.9);
        assert_eq!(gate.step(" volgende", " week", 0.8), Step::Admit);
        assert!(gate.finish());
        // A word made of two unsure tokens is not shown.
        let mut gate = WordGate::new(options, 1.0);
        assert_eq!(gate.step("", " ver", 0.4), Step::Admit);
        assert_eq!(gate.step(" ver", "gade", 0.3), Step::Admit);
        assert_eq!(gate.step(" vergade", " de", 0.9), Step::Reject);
    }

    #[test]
    fn gate_stops_when_unsure() {
        let mut gate = ConfidenceGate::new(CompletionOptions::new(6, 0.5));
        assert!(gate.admit(0.9));
        assert!(gate.admit(0.5));
        assert!(!gate.admit(0.01));
    }
}
