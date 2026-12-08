//! The credential store for the key that seals the writing samples: Windows Credential Manager (Keychain on macOS).
//! Where there is no store the key lives in memory, so samples written there cannot be read after a restart.

use std::sync::Arc;

use autocomplete_core::secrets::SecretStore;

/// The service name the key is stored under, apart from Nook's own.
#[cfg(any(windows, target_os = "macos"))]
pub const SERVICE: &str = "nl.imdigital.nook-autocomplete";

#[cfg(any(windows, target_os = "macos"))]
pub struct SystemSecrets;

#[cfg(any(windows, target_os = "macos"))]
impl SecretStore for SystemSecrets {
    fn read(&self, account: &str) -> Option<String> {
        let value = keyring::Entry::new(SERVICE, account).ok()?.get_password().ok()?;
        let trimmed = value.trim().to_string();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    fn write(&self, account: &str, value: &str) -> Result<(), String> {
        let cleaned = autocomplete_core::secrets::clean_secret(value);
        if cleaned.is_empty() {
            return self.remove(account);
        }
        keyring::Entry::new(SERVICE, account).and_then(|e| e.set_password(&cleaned)).map_err(|e| e.to_string())
    }

    fn remove(&self, account: &str) -> Result<(), String> {
        match keyring::Entry::new(SERVICE, account).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

pub fn store() -> Arc<dyn SecretStore> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        Arc::new(SystemSecrets)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Arc::new(autocomplete_core::secrets::MemorySecrets::default())
    }
}
