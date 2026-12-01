//! Secret storage. Secrets live only in the OS keyring (Secret Service on
//! Linux), never in SQLite or on disk. Entries: service `skiff`, account
//! `host:<uuid>:password` / `host:<uuid>:passphrase`.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::{CoreError, Result};

const SERVICE: &str = "skiff";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretKind {
    Password,
    Passphrase,
}

impl SecretKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Passphrase => "passphrase",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "password" => Some(Self::Password),
            "passphrase" => Some(Self::Passphrase),
            _ => None,
        }
    }
}

pub fn account(host_id: &str, kind: SecretKind) -> String {
    format!("host:{host_id}:{}", kind.as_str())
}

pub trait SecretStore: Send + Sync {
    fn set(&self, host_id: &str, kind: SecretKind, value: &str) -> Result<()>;
    fn get(&self, host_id: &str, kind: SecretKind) -> Result<Option<String>>;
    fn delete(&self, host_id: &str, kind: SecretKind) -> Result<()>;
    fn exists(&self, host_id: &str, kind: SecretKind) -> Result<bool> {
        Ok(self.get(host_id, kind)?.is_some())
    }
}

/// Remove every keyring entry for a host (called when the host is deleted).
pub fn delete_host_secrets(store: &dyn SecretStore, host_id: &str) -> Result<()> {
    store.delete(host_id, SecretKind::Password)?;
    store.delete(host_id, SecretKind::Passphrase)
}

pub struct KeyringStore;

fn kr(e: keyring::Error) -> CoreError {
    CoreError::Keyring(e.to_string())
}

fn entry(host_id: &str, kind: SecretKind) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, &account(host_id, kind)).map_err(kr)
}

impl SecretStore for KeyringStore {
    fn set(&self, host_id: &str, kind: SecretKind, value: &str) -> Result<()> {
        entry(host_id, kind)?.set_password(value).map_err(kr)
    }
    fn get(&self, host_id: &str, kind: SecretKind) -> Result<Option<String>> {
        match entry(host_id, kind)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(kr(e)),
        }
    }
    fn delete(&self, host_id: &str, kind: SecretKind) -> Result<()> {
        match entry(host_id, kind)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(kr(e)),
        }
    }
}

/// In-memory store for tests.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn set(&self, host_id: &str, kind: SecretKind, value: &str) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .insert(account(host_id, kind), value.into());
        Ok(())
    }
    fn get(&self, host_id: &str, kind: SecretKind) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(&account(host_id, kind)).cloned())
    }
    fn delete(&self, host_id: &str, kind: SecretKind) -> Result<()> {
        self.0.lock().unwrap().remove(&account(host_id, kind));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_format() {
        assert_eq!(account("abc", SecretKind::Password), "host:abc:password");
        assert_eq!(
            account("abc", SecretKind::Passphrase),
            "host:abc:passphrase"
        );
    }

    #[test]
    fn delete_host_secrets_removes_both() {
        let s = MemoryStore::default();
        s.set("h", SecretKind::Password, "a").unwrap();
        s.set("h", SecretKind::Passphrase, "b").unwrap();
        s.set("other", SecretKind::Password, "c").unwrap();
        delete_host_secrets(&s, "h").unwrap();
        assert!(!s.exists("h", SecretKind::Password).unwrap());
        assert!(!s.exists("h", SecretKind::Passphrase).unwrap());
        assert!(s.exists("other", SecretKind::Password).unwrap());
    }

    #[test]
    fn memory_store_roundtrip() {
        let s = MemoryStore::default();
        assert!(!s.exists("h", SecretKind::Password).unwrap());
        s.set("h", SecretKind::Password, "pw").unwrap();
        assert_eq!(
            s.get("h", SecretKind::Password).unwrap().as_deref(),
            Some("pw")
        );
        assert!(!s.exists("h", SecretKind::Passphrase).unwrap());
        s.delete("h", SecretKind::Password).unwrap();
        assert!(!s.exists("h", SecretKind::Password).unwrap());
    }
}

#[cfg(test)]
mod keyring_tests {
    use super::*;

    /// Needs a running Secret Service (gnome-keyring / KWallet). Run with `--ignored`.
    #[test]
    #[ignore]
    fn keyring_roundtrip() {
        let s = KeyringStore;
        let id = "skiff-test-00000000";
        s.set(id, SecretKind::Password, "pw").unwrap();
        assert_eq!(
            s.get(id, SecretKind::Password).unwrap().as_deref(),
            Some("pw")
        );
        assert!(s.exists(id, SecretKind::Password).unwrap());
        s.delete(id, SecretKind::Password).unwrap();
        assert!(!s.exists(id, SecretKind::Password).unwrap());
        s.delete(id, SecretKind::Password).unwrap(); // idempotent
    }
}
