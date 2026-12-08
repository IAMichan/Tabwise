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
}

impl Client {
    pub fn new(base_url: &str) -> Self {
        // Kept alive between requests: no new connection per key.
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(2))
            .timeout_read(Duration::from_secs(20))
            .max_idle_connections_per_host(2)
            .build();
        Self { agent, base_url: base_url.trim_end_matches('/').to_string() }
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
        let response =
            self.agent.post(&format!("{}/completion", self.base_url)).send_json(body).map_err(|e| format!("llama-server: {e}"))?;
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

    /// The 40 most likely next tokens after `prompt`, most likely first.
    fn top_tokens(&self, prompt: &str) -> Result<Vec<String>, String> {
        let body = serde_json::json!({
            "prompt": prompt, "n_predict": 1, "temperature": 0.0, "top_k": 1,
            "cache_prompt": true, "n_probs": 40, "id_slot": 0,
        });
        let value: Value = self
            .agent
            .post(&format!("{}/completion", self.base_url))
            .send_json(body)
            .map_err(|e| format!("llama-server: {e}"))?
            .into_json()
            .map_err(|e| format!("llama-server: {e}"))?;
        let entry = &value["completion_probabilities"][0];
        let list = entry.get("top_logprobs").or_else(|| entry.get("probs")).and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(list.iter().filter_map(|t| t.get("token").or_else(|| t.get("tok_str")).and_then(Value::as_str).map(str::to_string)).collect())
    }

    /// The first tokens of the answer, which together start with `prefix`: picked from the model's most likely tokens
    /// (no grammar, so no slowdown). `Ok(None)` when none fits; `Err` stays an error.
    fn heal(&self, prompt: &str, prefix: &str, cancelled: &dyn Fn() -> bool) -> Result<Option<String>, String> {
        let mut head = String::new();
        for _ in 0..4 {
            if cancelled() {
                return Ok(Some(String::new()));
            }
            let need = &prefix[head.len()..];
            let tops = self.top_tokens(&format!("{prompt}{head}"))?;
            let Some(token) = tops.into_iter().find(|t| !t.is_empty() && (t.starts_with(need) || need.starts_with(t.as_str()))) else {
                return Ok(None);
            };
            head.push_str(&token);
            if head.len() >= prefix.len() {
                return Ok(Some(head));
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
    ) -> Result<Option<CompletionResult>, String> {
        let mut head = String::new();
        if !prefix.is_empty() {
            if let Some(found) = self.heal(prompt, prefix, cancelled)? {
                if cancelled() {
                    return Ok(None);
                }
                head = found;
                if let Some(i) = head.find(['\n', '\r']) {
                    head.truncate(i);
                    let text = head.get(prefix.len()..).unwrap_or("").to_string();
                    return Ok(Some(CompletionResult { text, ..Default::default() }));
                }
            }
        }
        if !prefix.is_empty() && head.is_empty() {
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
        let mut gate = ConfidenceGate::new(options);
        let mut result = CompletionResult { text: head.clone(), ..Default::default() };
        let mut tokens = 0usize;
        let ok = self.stream(&full_prompt, None, options.max_tokens, cancelled, &mut |content, probability| {
            if let Some(p) = probability {
                if !gate.admit(p) {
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
    fn gate_stops_when_unsure() {
        let mut gate = ConfidenceGate::new(CompletionOptions::new(6, 0.5));
        assert!(gate.admit(0.9));
        assert!(gate.admit(0.5));
        assert!(!gate.admit(0.01));
    }
}
