use std::collections::HashMap;
use std::sync::RwLock;
use vericode_core::{Redacted, VericodeError, VericodeResult};

/// Default service identifier used in OS credential stores (Keychain / Credential Manager / Secret Service).
pub const DEFAULT_KEYRING_SERVICE: &str = "dev.vericode.desktop";

/// Platform secret store contract for passwords, AI API keys, and device secrets.
pub trait SecretStore: Send + Sync {
    fn get_secret(&self, key: &str) -> VericodeResult<Option<Redacted<String>>>;
    fn set_secret(&self, key: &str, value: &Redacted<String>) -> VericodeResult<()>;
    fn delete_secret(&self, key: &str) -> VericodeResult<()>;
}

/// Production OS credential store backed by `keyring`
/// (macOS Keychain, Windows Credential Manager, Linux Secret Service).
#[derive(Debug, Clone)]
pub struct KeyringSecretStore {
    service: String,
}

impl KeyringSecretStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, key: &str) -> VericodeResult<keyring::Entry> {
        keyring::Entry::new(&self.service, key).map_err(|err| {
            VericodeError::Storage(format!("Failed to initialize OS credential entry: {err}"))
        })
    }
}

impl Default for KeyringSecretStore {
    fn default() -> Self {
        Self::new(DEFAULT_KEYRING_SERVICE)
    }
}

impl SecretStore for KeyringSecretStore {
    fn get_secret(&self, key: &str) -> VericodeResult<Option<Redacted<String>>> {
        let entry = self.entry(key)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(Redacted::new(secret))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(VericodeError::Storage(format!(
                "Failed to read credential from OS secret store: {err}"
            ))),
        }
    }

    fn set_secret(&self, key: &str, value: &Redacted<String>) -> VericodeResult<()> {
        let entry = self.entry(key)?;
        entry.set_password(value.expose()).map_err(|err| {
            VericodeError::Storage(format!(
                "Failed to write credential to OS secret store: {err}"
            ))
        })
    }

    fn delete_secret(&self, key: &str) -> VericodeResult<()> {
        let entry = self.entry(key)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(VericodeError::Storage(format!(
                "Failed to delete credential from OS secret store: {err}"
            ))),
        }
    }
}

/// Deterministic in-memory secret store for automated tests without touching the host OS keychain.
#[derive(Debug, Default)]
pub struct InMemorySecretStore {
    entries: RwLock<HashMap<String, Redacted<String>>>,
}

impl InMemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for InMemorySecretStore {
    fn get_secret(&self, key: &str) -> VericodeResult<Option<Redacted<String>>> {
        let guard = self
            .entries
            .read()
            .map_err(|_| VericodeError::Storage("Secret store lock poisoned".to_string()))?;
        Ok(guard.get(key).cloned())
    }

    fn set_secret(&self, key: &str, value: &Redacted<String>) -> VericodeResult<()> {
        let mut guard = self
            .entries
            .write()
            .map_err(|_| VericodeError::Storage("Secret store lock poisoned".to_string()))?;
        guard.insert(key.to_string(), value.clone());
        Ok(())
    }

    fn delete_secret(&self, key: &str) -> VericodeResult<()> {
        let mut guard = self
            .entries
            .write()
            .map_err(|_| VericodeError::Storage("Secret store lock poisoned".to_string()))?;
        guard.remove(key);
        Ok(())
    }
}
