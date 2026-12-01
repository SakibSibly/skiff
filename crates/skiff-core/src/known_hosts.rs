//! `known_hosts` verification on top of russh's parser (plain and hashed
//! host entries are supported on read; new entries are written in plain
//! OpenSSH format, `[host]:port` for non-default ports).

use std::path::{Path, PathBuf};

use russh::keys::known_hosts::{check_known_hosts_path, known_host_keys_path};
use russh::keys::{Error as KeyError, HashAlg, PublicKey};

use crate::error::{CoreError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyStatus {
    /// Key matches a recorded entry.
    Known,
    /// No entry for this host/algorithm.
    Unknown,
    /// An entry exists for the same algorithm but with a different key.
    Changed {
        line: usize,
        old_fingerprint: String,
    },
}

/// SHA-256 fingerprint in OpenSSH form (`SHA256:...`).
pub fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

pub fn default_path() -> Result<PathBuf> {
    dirs::home_dir()
        .map(|h| h.join(".ssh").join("known_hosts"))
        .ok_or_else(|| CoreError::KnownHosts("no home directory".into()))
}

pub fn check(path: &Path, host: &str, port: u16, key: &PublicKey) -> Result<HostKeyStatus> {
    match check_known_hosts_path(host, port, key, path) {
        Ok(true) => Ok(HostKeyStatus::Known),
        Ok(false) => Ok(HostKeyStatus::Unknown),
        Err(KeyError::KeyChanged { line }) => {
            let old = known_host_keys_path(host, port, path)
                .ok()
                .and_then(|v| {
                    v.into_iter()
                        .find(|(l, k)| *l == line && k.algorithm() == key.algorithm())
                })
                .map(|(_, k)| fingerprint(&k))
                .unwrap_or_else(|| "unknown".into());
            Ok(HostKeyStatus::Changed {
                line,
                old_fingerprint: old,
            })
        }
        Err(e) => Err(CoreError::KnownHosts(e.to_string())),
    }
}

/// Append an entry in plain OpenSSH format. (Own implementation: russh's writes a
/// spurious blank first line into an empty file.)
pub fn learn(path: &Path, host: &str, port: u16, key: &PublicKey) -> Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let io = |e: std::io::Error| CoreError::KnownHosts(e.to_string());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(path)
        .map_err(io)?;
    let mut prefix = "";
    let len = f.metadata().map_err(io)?.len();
    if len > 0 {
        let mut last = [0u8; 1];
        f.seek(SeekFrom::End(-1)).map_err(io)?;
        f.read_exact(&mut last).map_err(io)?;
        if last[0] != b'\n' {
            prefix = "\n";
        }
    }
    let name = if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    };
    let line = key
        .to_openssh()
        .map_err(|e| CoreError::KnownHosts(e.to_string()))?;
    f.write_all(format!("{prefix}{name} {line}\n").as_bytes())
        .map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::parse_public_key_base64;

    const K1: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIGhPlo6SQtGS4SukSpASgE0cgIBpYm0X4V/7MmjW7GX6";
    const K2: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIKuGzXLR0bKzn3f+4hqQVGaVIaoNQjErV9CSpYPKzFqY";

    fn key(b64: &str) -> PublicKey {
        parse_public_key_base64(b64).unwrap()
    }

    #[test]
    fn unknown_then_learn_then_known() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("known_hosts");
        let k = key(K1);
        assert_eq!(
            check(&p, "example.com", 22, &k).unwrap(),
            HostKeyStatus::Unknown
        );
        learn(&p, "example.com", 22, &k).unwrap();
        assert_eq!(
            check(&p, "example.com", 22, &k).unwrap(),
            HostKeyStatus::Known
        );
        // other port is a different host entry
        assert_eq!(
            check(&p, "example.com", 2222, &k).unwrap(),
            HostKeyStatus::Unknown
        );
    }

    #[test]
    fn non_default_port_is_bracketed() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("known_hosts");
        let k = key(K1);
        learn(&p, "h", 2222, &k).unwrap();
        let s = std::fs::read_to_string(&p).unwrap();
        assert!(s.starts_with("[h]:2222 ssh-ed25519 "), "{s}");
        assert_eq!(check(&p, "h", 2222, &k).unwrap(), HostKeyStatus::Known);
    }

    #[test]
    fn changed_key_is_detected_with_old_fingerprint() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("known_hosts");
        let (old, new) = (key(K1), key(K2));
        learn(&p, "h", 22, &old).unwrap();
        match check(&p, "h", 22, &new).unwrap() {
            HostKeyStatus::Changed {
                line,
                old_fingerprint,
            } => {
                assert_eq!(line, 1);
                assert_eq!(old_fingerprint, fingerprint(&old));
            }
            other => panic!("expected Changed, got {other:?}"),
        }
    }

    #[test]
    fn missing_file_is_unknown() {
        let d = tempfile::tempdir().unwrap();
        let k = key(K1);
        assert_eq!(
            check(&d.path().join("nope"), "h", 22, &k).unwrap(),
            HostKeyStatus::Unknown
        );
    }
}
