//! Secrets in the system's credential store (Windows Credential Manager in the app; a map in memory for tests). The
//! only secret is the key that seals the writing samples on disk.

use std::collections::HashMap;
use std::sync::Mutex;

pub trait SecretStore: Send + Sync {
    /// The secret, trimmed; `None` when it is missing or empty.
    fn read(&self, account: &str) -> Option<String>;
    /// Stores the secret; an empty value removes it.
    fn write(&self, account: &str, value: &str) -> Result<(), String>;
    fn remove(&self, account: &str) -> Result<(), String>;
}

/// Copied keys often come with a blank line or quotes around them.
pub fn clean_secret(value: &str) -> String {
    value.trim().trim_matches(|c| c == '"' || c == '\'' || c == '`').trim().to_string()
}

/// Secrets in memory only: for tests, and where the system has no credential store.
#[derive(Default)]
pub struct MemorySecrets(Mutex<HashMap<String, String>>);

impl SecretStore for MemorySecrets {
    fn read(&self, account: &str) -> Option<String> {
        self.0.lock().ok()?.get(account).cloned().filter(|v| !v.is_empty())
    }

    fn write(&self, account: &str, value: &str) -> Result<(), String> {
        let cleaned = clean_secret(value);
        if cleaned.is_empty() {
            return self.remove(account);
        }
        self.0.lock().map_err(|e| e.to_string())?.insert(account.into(), cleaned);
        Ok(())
    }

    fn remove(&self, account: &str) -> Result<(), String> {
        self.0.lock().map_err(|e| e.to_string())?.remove(account);
        Ok(())
    }
}
