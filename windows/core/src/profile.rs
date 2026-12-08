//! How large a context window a local model gets (from Nook's `brain::profile`). Ollama loads a model again whenever
//! `num_ctx` changes, so autocomplete asks for the same window Nook's brain uses for that model: running Nook and Nook
//! Autocomplete side by side never makes Ollama reload the model.

use std::sync::LazyLock;

use regex::Regex;

/// What autocomplete needs from a model profile: its context window and whether it is a small local model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelProfile {
    /// Tokens the model reads at once (prompt and answer).
    pub context_tokens: u32,
    pub is_small: bool,
}

impl ModelProfile {
    pub const LOCAL_SMALL: Self = Self { context_tokens: 8_192, is_small: true };
    pub const LOCAL_COMPACT: Self = Self { context_tokens: 8_192, is_small: true };
    pub const LOCAL_LARGE: Self = Self { context_tokens: 16_384, is_small: true };
    pub const LOCAL_XL: Self = Self { context_tokens: 24_576, is_small: true };
    pub const LOCAL_MODERN_SMALL: Self = Self { context_tokens: 16_384, is_small: true };
    pub const LOCAL_MODERN: Self = Self { context_tokens: 32_768, is_small: true };
    pub const LOCAL_PRO: Self = Self { context_tokens: 32_768, is_small: true };

    /// A small window on a computer with memory to spare wastes what is read: from 8k to 16k costs a 3–4B model about
    /// 1.2 GB more.
    pub fn roomier(self, memory_gb: u64) -> Self {
        if !self.is_small || self.context_tokens > 8_192 || memory_gb < 16 {
            return self;
        }
        Self { context_tokens: 16_384, ..self }
    }
}

/// The models Nook offers for Ollama, with their profiles (Nook's `CATALOG`).
const CATALOG: [(&str, ModelProfile); 14] = [
    ("qwen3.5:4b", ModelProfile::LOCAL_MODERN_SMALL),
    ("qwen3.5:9b", ModelProfile::LOCAL_MODERN),
    ("gemma4:12b", ModelProfile::LOCAL_MODERN),
    ("qwen3.6:27b", ModelProfile::LOCAL_MODERN),
    ("gemma4:26b", ModelProfile::LOCAL_PRO),
    ("qwen3.6:35b-a3b", ModelProfile::LOCAL_PRO),
    ("qwen3:4b", ModelProfile::LOCAL_COMPACT),
    ("qwen3:8b", ModelProfile::LOCAL_LARGE),
    ("qwen3:30b-a3b", ModelProfile { context_tokens: 24_576, is_small: true }),
    ("qwen2.5:3b", ModelProfile::LOCAL_SMALL),
    ("llama3.2:3b", ModelProfile::LOCAL_SMALL),
    ("qwen2.5:7b", ModelProfile::LOCAL_LARGE),
    ("llama3.1:8b", ModelProfile::LOCAL_LARGE),
    ("qwen2.5:14b", ModelProfile::LOCAL_XL),
];

/// Without ":latest" and capitals, so "Qwen3.5:4B" and "qwen3.5:4b" are the same model.
fn tag(name: &str) -> String {
    name.trim().to_lowercase().trim_end_matches(":latest").to_string()
}

/// The number of billions of parameters from the name ("qwen2.5:14b" → 14), rounded.
pub fn parameter_billions(name: &str) -> Option<u64> {
    static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+(?:\.\d+)?)b\b").expect("valid regex"));
    let lower = name.to_lowercase();
    let caps = SIZE.captures(&lower)?;
    caps[1].parse::<f64>().ok().map(|v| v.round() as u64)
}

/// The profile of a model on Ollama or LM Studio: from the catalog, or from the size in its name.
pub fn profile_for_server_model(name: &str) -> ModelProfile {
    let wanted = tag(name);
    if let Some((_, profile)) = CATALOG.iter().find(|(id, _)| tag(id) == wanted) {
        return *profile;
    }
    match parameter_billions(name).unwrap_or(3) {
        size if size >= 12 => ModelProfile::LOCAL_XL,
        size if size >= 6 => ModelProfile::LOCAL_LARGE,
        _ => ModelProfile::LOCAL_SMALL,
    }
}

/// This computer's memory in GB, rounded down; `None` when it cannot be read (as in Nook, where Windows reports none
/// and 16 GB is assumed).
pub fn system_memory_gb() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
        let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(((kib as f64 / 1_048_576.0) + 0.5) as u64)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles() {
        assert_eq!(profile_for_server_model("Qwen3.5:4B:latest").context_tokens, 16_384);
        assert_eq!(profile_for_server_model("qwen3:4b").roomier(16).context_tokens, 16_384);
        assert_eq!(profile_for_server_model("qwen3:4b").roomier(8).context_tokens, 8_192);
        assert_eq!(profile_for_server_model("mistral-nemo:12b").context_tokens, 24_576);
        assert_eq!(parameter_billions("llama3.2:3b-text"), Some(3));
    }
}
