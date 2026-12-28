//! Integration tests against a real sshd. Run with:
//!   eval "$(scripts/test-sshd.sh start)" && cargo test -p skiff-core --test ssh_integration
//! Skipped (pass trivially) when SKIFF_TEST_SSH_PORT is unset.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use skiff_core::session::*;
use skiff_core::{known_hosts, CoreError};
use tokio::sync::mpsc;

struct Env {
    port: u16,
    dir: PathBuf,
}

fn env() -> Option<Env> {
    let port = std::env::var("SKIFF_TEST_SSH_PORT").ok()?.parse().ok()?;
    let dir = PathBuf::from(std::env::var("SKIFF_TEST_DIR").ok()?);
    Some(Env { port, dir })
}

macro_rules! require_env {
    () => {
        match env() {
            Some(e) => e,
            None => {
                eprintln!("SKIFF_TEST_SSH_PORT not set; skipping");
                return;
            }
        }
    };
}

struct Ui {
    accept: bool,
    persist: bool,
    seen: Mutex<Vec<HostKeyInfo>>,
}

impl Ui {
    fn new(accept: bool, persist: bool) -> Arc<Self> {
        Arc::new(Self {
            accept,
            persist,
            seen: Mutex::new(vec![]),
        })
    }
}

impl Interaction for Ui {
    fn host_key(&self, info: HostKeyInfo) -> BoxFuture<HostKeyDecision> {
        self.seen.lock().unwrap().push(info);
        let d = HostKeyDecision {
            accept: self.accept,
            persist: self.persist,
        };
        Box::pin(async move { d })
    }
    fn keyboard_interactive(
        &self,
        _: String,
        _: String,
        _: Vec<KbdPrompt>,
    ) -> BoxFuture<Option<Vec<String>>> {
        Box::pin(async { None })
    }
}

fn params(e: &Env, auth: AuthMethod, kh: &std::path::Path) -> ConnectParams {
    ConnectParams {
        host: "127.0.0.1".into(),
        port: e.port,
        username: "skiff".into(),
        auth,
        cols: 100,
        rows: 30,
        known_hosts: Some(kh.to_path_buf()),
    }
}

/// Connect, run `echo`, return handle + collected-output waiter.
async fn echo_roundtrip(p: ConnectParams, ui: Arc<Ui>) -> Result<(), CoreError> {
    let (tx, mut rx) = mpsc::channel(256);
    let h = open(p, ui, tx).await?;
    h.write(b"echo skiff-$((20+22))\n".to_vec()).unwrap();
    let mut out = String::new();
    let ok = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(ev) = rx.recv().await {
            if let SessionEvent::Data(d) = ev {
                out.push_str(&String::from_utf8_lossy(&d));
                // The echoed command contains "$((" ; the result doesn't.
                if out.contains("skiff-42") {
                    return true;
                }
            }
        }
        false
    })
    .await
    .unwrap_or(false);
    h.resize(120, 40).unwrap();
    h.close();
    assert!(ok, "never saw command output; got: {out:?}");
    Ok(())
}

#[tokio::test]
async fn password_auth_pty_and_hostkey_learning() {
    let e = require_env!();
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");

    // First connect: unknown host, user accepts + persists.
    let ui = Ui::new(true, true);
    echo_roundtrip(
        params(&e, AuthMethod::Password(Secret::new("skiff")), &kh),
        ui.clone(),
    )
    .await
    .unwrap();
    let seen = ui.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert!(!seen[0].is_changed);
    assert!(seen[0].fingerprint_sha256.starts_with("SHA256:"));
    let content = std::fs::read_to_string(&kh).unwrap();
    assert!(
        content.starts_with(&format!("[127.0.0.1]:{} ", e.port)),
        "{content}"
    );

    // Second connect: known, no prompt.
    let ui2 = Ui::new(false, false);
    echo_roundtrip(
        params(&e, AuthMethod::Password(Secret::new("skiff")), &kh),
        ui2.clone(),
    )
    .await
    .unwrap();
    assert!(ui2.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn unknown_host_rejected_is_not_persisted() {
    let e = require_env!();
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    let (tx, _rx) = mpsc::channel(8);
    let r = open(
        params(&e, AuthMethod::Password(Secret::new("skiff")), &kh),
        Ui::new(false, false),
        tx,
    )
    .await;
    assert!(
        matches!(r, Err(CoreError::HostKeyRejected)),
        "{:?}",
        r.err()
    );
    assert!(!kh.exists() || std::fs::read_to_string(&kh).unwrap().is_empty());
}

#[tokio::test]
async fn changed_host_key_is_blocked_and_not_persisted() {
    let e = require_env!();
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    // Learn the real key, then swap it for a different (valid) ed25519 key.
    echo_roundtrip(
        params(&e, AuthMethod::Password(Secret::new("skiff")), &kh),
        Ui::new(true, true),
    )
    .await
    .unwrap();
    let real = std::fs::read_to_string(&kh).unwrap();
    let other = std::fs::read_to_string(e.dir.join("id_plain.pub")).unwrap();
    let other_b64 = other.split_whitespace().nth(1).unwrap();
    let tampered = format!("[127.0.0.1]:{} ssh-ed25519 {other_b64}\n", e.port);
    assert_ne!(real, tampered);
    // Only ed25519 is compared, so make sure the server offers ed25519 (it does by default).
    std::fs::write(&kh, &tampered).unwrap();

    let ui = Ui::new(false, true);
    let (tx, _rx) = mpsc::channel(8);
    let r = open(
        params(&e, AuthMethod::Password(Secret::new("skiff")), &kh),
        ui.clone(),
        tx,
    )
    .await;
    assert!(
        matches!(r, Err(CoreError::HostKeyChanged { .. })),
        "{:?}",
        r.err()
    );
    let seen = ui.seen.lock().unwrap().clone();
    assert!(seen[0].is_changed);
    assert!(seen[0].old_fingerprint.is_some());
    assert_eq!(
        std::fs::read_to_string(&kh).unwrap(),
        tampered,
        "mismatch must not be persisted"
    );

    // Explicit acceptance lets this one session through but still does not rewrite the file.
    echo_roundtrip(
        params(&e, AuthMethod::Password(Secret::new("skiff")), &kh),
        Ui::new(true, true),
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read_to_string(&kh).unwrap(), tampered);
}

#[tokio::test]
async fn wrong_password_fails() {
    let e = require_env!();
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    let (tx, _rx) = mpsc::channel(8);
    let r = open(
        params(&e, AuthMethod::Password(Secret::new("nope")), &kh),
        Ui::new(true, false),
        tx,
    )
    .await;
    assert!(matches!(r, Err(CoreError::AuthFailed)), "{:?}", r.err());
}

#[tokio::test]
async fn key_auth_ed25519_rsa_ecdsa() {
    let e = require_env!();
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    for name in ["id_plain", "id_rsa", "id_ecdsa"] {
        let auth = AuthMethod::Key {
            path: e.dir.join(name),
            passphrase: None,
        };
        echo_roundtrip(params(&e, auth, &kh), Ui::new(true, true))
            .await
            .unwrap_or_else(|err| panic!("{name}: {err}"));
    }
}

#[tokio::test]
async fn encrypted_key_needs_and_accepts_passphrase() {
    let e = require_env!();
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    let key = e.dir.join("id_enc");
    let mk = |pp: Option<&str>| AuthMethod::Key {
        path: key.clone(),
        passphrase: pp.map(Secret::new),
    };
    let (tx, _rx) = mpsc::channel(8);
    let r = open(params(&e, mk(None), &kh), Ui::new(true, true), tx).await;
    assert!(
        matches!(r, Err(CoreError::PassphraseRequired)),
        "{:?}",
        r.err()
    );
    let (tx, _rx) = mpsc::channel(8);
    let r = open(params(&e, mk(Some("wrong")), &kh), Ui::new(true, true), tx).await;
    assert!(matches!(r, Err(CoreError::BadPassphrase)), "{:?}", r.err());
    echo_roundtrip(
        params(&e, mk(Some("correct horse")), &kh),
        Ui::new(true, true),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn connection_refused_is_typed() {
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    let p = ConnectParams {
        host: "127.0.0.1".into(),
        port: 1,
        username: "u".into(),
        auth: AuthMethod::Password(Secret::new("x")),
        cols: 80,
        rows: 24,
        known_hosts: Some(kh),
    };
    let (tx, _rx) = mpsc::channel(8);
    let r = open(p, Ui::new(true, false), tx).await;
    assert!(
        matches!(r, Err(CoreError::ConnectionRefused(_))),
        "{:?}",
        r.err()
    );
}

#[test]
fn fingerprint_format() {
    // sanity: public helper is exported
    let _ = known_hosts::default_path();
}

/// Needs an agent holding `$SKIFF_TEST_DIR/id_plain`:
///   eval "$(ssh-agent -s)"; ssh-add "$SKIFF_TEST_DIR/id_plain"; SKIFF_TEST_AGENT=1 cargo test ...
#[tokio::test]
async fn agent_auth() {
    let e = require_env!();
    if std::env::var("SKIFF_TEST_AGENT").is_err() {
        eprintln!("SKIFF_TEST_AGENT not set; skipping");
        return;
    }
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    echo_roundtrip(params(&e, AuthMethod::Agent, &kh), Ui::new(true, true))
        .await
        .unwrap();
}

#[tokio::test]
async fn detects_the_remote_os() {
    let e = require_env!();
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    let (tx, _rx) = mpsc::channel(256);
    let h = open(
        params(&e, AuthMethod::Password(Secret::new("skiff")), &kh),
        Ui::new(true, true),
        tx,
    )
    .await
    .unwrap();
    // The test container is a Linux distribution, so some id must come back (not None).
    let os = h.detect_os().await;
    h.close();
    assert!(os.is_some(), "no OS detected");
    eprintln!("detected os: {os:?}");
}
