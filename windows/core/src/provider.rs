//! The local servers a model for autocomplete can run on (Nook's `AIProvider`, limited to the servers on this
//! computer). Nook Autocomplete has no external brain: typed text never leaves the computer.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AIProvider {
    Ollama,
    Lmstudio,
}

impl AIProvider {
    pub fn id(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::Lmstudio => "lmstudio",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::Lmstudio => "LM Studio",
        }
    }

    /// The server's address when nothing else is set.
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::Ollama => "http://localhost:11434",
            Self::Lmstudio => "http://localhost:1234",
        }
    }

    /// Whether a model can write text, judged by its name (embedding, speech and image models cannot).
    pub fn is_chat_model(id: &str) -> bool {
        let lower = id.to_lowercase();
        const EXCLUDED: [&str; 18] = [
            "embed",
            "bge-",
            "all-minilm",
            "rerank",
            "clip",
            "whisper",
            "tts",
            "transcribe",
            "dall-e",
            "imagen",
            "gpt-image",
            "sora",
            "veo",
            "moderat",
            "realtime",
            "babbage",
            "davinci",
            "aqa",
        ];
        !EXCLUDED.iter().any(|e| lower.contains(e))
    }
}

/// An address as typed in Settings or in `OLLAMA_HOST` ("localhost:11434", "http://pc:11434/") in the form requests
/// use: with a scheme, without a trailing slash or `/v1`. `None` when empty.
pub fn clean_base_url(raw: &str) -> Option<String> {
    let host = raw.trim().trim_end_matches('/');
    let host = host.strip_suffix("/v1").unwrap_or(host).trim_end_matches('/');
    if host.is_empty() {
        return None;
    }
    if host.starts_with("http://") || host.starts_with("https://") {
        Some(host.to_string())
    } else {
        Some(format!("http://{host}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_addresses() {
        assert_eq!(clean_base_url(" localhost:11434/ ").as_deref(), Some("http://localhost:11434"));
        assert_eq!(clean_base_url("https://box:1234/v1").as_deref(), Some("https://box:1234"));
        assert_eq!(clean_base_url("  "), None);
        assert!(!AIProvider::is_chat_model("nomic-embed-text"));
        assert!(AIProvider::is_chat_model("qwen3:4b"));
    }
}
