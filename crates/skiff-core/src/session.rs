//! SSH session: one tokio task per session, driven through a command channel.
//!
//! Flow: connect -> host key verification (known_hosts, with UI interaction)
//! -> authentication (password / key / agent, keyboard-interactive fallback)
//! -> PTY shell. Output and status are delivered as [`SessionEvent`]s.

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, Handler, KeyboardInteractiveAuthResponse};
use russh::keys::agent::client::AgentClient;
use russh::keys::{self, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{ChannelMsg, Disconnect, MethodKind};
use tokio::sync::mpsc;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{CoreError, Result};
use crate::known_hosts::{self, HostKeyStatus};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionId(pub Uuid);

impl SessionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

/// Secret string: zeroized on drop, Debug output redacted.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Self(Zeroizing::new(s.into()))
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

#[derive(Debug, Clone)]
pub enum AuthMethod {
    Password(Secret),
    Key {
        path: PathBuf,
        passphrase: Option<Secret>,
    },
    Agent,
}

#[derive(Debug, Clone)]
pub struct ConnectParams {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth: AuthMethod,
    pub cols: u16,
    pub rows: u16,
    /// Override for tests; `None` = `~/.ssh/known_hosts`.
    pub known_hosts: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct HostKeyInfo {
    pub host: String,
    pub port: u16,
    pub key_type: String,
    pub fingerprint_sha256: String,
    pub is_changed: bool,
    pub old_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct HostKeyDecision {
    pub accept: bool,
    /// Ignored for changed keys: a mismatch is never persisted automatically.
    pub persist: bool,
}

#[derive(Debug, Clone)]
pub struct KbdPrompt {
    pub text: String,
    pub echo: bool,
}

/// User interaction hooks (implemented by the UI adapter).
pub trait Interaction: Send + Sync {
    fn host_key(&self, info: HostKeyInfo) -> BoxFuture<HostKeyDecision>;
    /// `None` = user cancelled.
    fn keyboard_interactive(
        &self,
        name: String,
        instructions: String,
        prompts: Vec<KbdPrompt>,
    ) -> BoxFuture<Option<Vec<String>>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Authenticating,
    Connected,
    Disconnected { reason: Option<String> },
}

#[derive(Debug)]
pub enum SessionEvent {
    Status(Status),
    Data(Vec<u8>),
}

enum Cmd {
    Write(Vec<u8>),
    Resize(u16, u16),
    Close,
}

/// Handle to a running session. Cheap to clone.
#[derive(Clone)]
pub struct SessionHandle {
    pub id: SessionId,
    tx: mpsc::UnboundedSender<Cmd>,
    ssh: Arc<Handle>,
}

impl SessionHandle {
    pub fn write(&self, data: Vec<u8>) -> Result<()> {
        self.tx
            .send(Cmd::Write(data))
            .map_err(|_| CoreError::Closed)
    }
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.tx
            .send(Cmd::Resize(cols, rows))
            .map_err(|_| CoreError::Closed)
    }
    pub fn close(&self) {
        let _ = self.tx.send(Cmd::Close);
    }

    /// Best-effort operating system detection over a short-lived exec channel (`/etc/os-release`, `uname -s`).
    /// Returns an id from [`parse_os`]; any failure, an exec-disabled server or a slow reply gives `None`.
    pub async fn detect_os(&self) -> Option<String> {
        let probe = async {
            let mut ch = self.ssh.channel_open_session().await.ok()?;
            ch.exec(
                true,
                "cat /etc/os-release 2>/dev/null; echo; uname -s 2>/dev/null",
            )
            .await
            .ok()?;
            let mut out = Vec::new();
            while let Some(msg) = ch.wait().await {
                match msg {
                    ChannelMsg::Data { data } if out.len() < 8192 => out.extend_from_slice(&data),
                    ChannelMsg::Eof | ChannelMsg::Close => break,
                    _ => {}
                }
            }
            Some(String::from_utf8_lossy(&out).into_owned())
        };
        let text = tokio::time::timeout(Duration::from_secs(4), probe)
            .await
            .ok()??;
        parse_os(&text)
    }

    /// Open an SFTP subsystem on a new channel of this connection.
    pub async fn open_sftp(&self) -> Result<russh_sftp::client::SftpSession> {
        let channel = self.ssh.channel_open_session().await?;
        channel.request_subsystem(true, "sftp").await?;
        russh_sftp::client::SftpSession::new_with_config(
            channel.into_stream(),
            russh_sftp::client::Config {
                max_write_packet_len: 120 * 1024,
                max_concurrent_writes: 32,
                request_timeout_secs: 30,
                ..Default::default()
            },
        )
        .await
        .map_err(|e| CoreError::Sftp(e.to_string()))
    }
}

struct Client {
    host: String,
    port: u16,
    known_hosts: Option<PathBuf>,
    interaction: Arc<dyn Interaction>,
    /// Why we refused the key (surfaced as the connect error).
    rejection: Arc<Mutex<Option<CoreError>>>,
}

impl Client {
    fn reject(&self, e: CoreError) -> std::result::Result<bool, russh::Error> {
        *self.rejection.lock().unwrap() = Some(e);
        Ok(false)
    }
}

impl Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            return self.reject(CoreError::KnownHosts(
                "host certificates are not supported yet".into(),
            ));
        };
        let path = match self
            .known_hosts
            .clone()
            .map(Ok)
            .unwrap_or_else(known_hosts::default_path)
        {
            Ok(p) => p,
            Err(e) => return self.reject(e),
        };
        let status = match known_hosts::check(&path, &self.host, self.port, key) {
            Ok(s) => s,
            Err(e) => return self.reject(e),
        };
        let (is_changed, old, line) = match &status {
            HostKeyStatus::Known => return Ok(true),
            HostKeyStatus::Unknown => (false, None, 0),
            HostKeyStatus::Changed {
                old_fingerprint,
                line,
            } => (true, Some(old_fingerprint.clone()), *line),
        };
        let decision = self
            .interaction
            .host_key(HostKeyInfo {
                host: self.host.clone(),
                port: self.port,
                key_type: key.algorithm().to_string(),
                fingerprint_sha256: known_hosts::fingerprint(key),
                is_changed,
                old_fingerprint: old,
            })
            .await;
        if !decision.accept {
            return self.reject(if is_changed {
                CoreError::HostKeyChanged {
                    host: self.host.clone(),
                    line,
                }
            } else {
                CoreError::HostKeyRejected
            });
        }
        if decision.persist && !is_changed {
            if let Err(e) = known_hosts::learn(&path, &self.host, self.port, key) {
                return self.reject(e);
            }
        }
        Ok(true)
    }
}

fn map_connect_err(e: russh::Error, host: &str, port: u16) -> CoreError {
    if let russh::Error::IO(io) = &e {
        let msg = io.to_string();
        if io.kind() == std::io::ErrorKind::ConnectionRefused {
            return CoreError::ConnectionRefused(format!("{host}:{port}"));
        }
        if msg.contains("lookup") || msg.contains("Name or service") || msg.contains("resolve") {
            return CoreError::Dns(host.to_string());
        }
        if io.kind() == std::io::ErrorKind::TimedOut {
            return CoreError::Timeout(format!("{host}:{port}"));
        }
        return CoreError::Connect(msg);
    }
    CoreError::Ssh(e)
}

type Handle = client::Handle<Client>;

async fn auth_keyboard_interactive(
    handle: &mut Handle,
    user: &str,
    interaction: &dyn Interaction,
    auto_password: Option<&Secret>,
) -> Result<bool> {
    let mut resp = handle
        .authenticate_keyboard_interactive_start(user, None)
        .await?;
    for _ in 0..8 {
        match resp {
            KeyboardInteractiveAuthResponse::Success => return Ok(true),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
            KeyboardInteractiveAuthResponse::InfoRequest {
                name,
                instructions,
                prompts,
            } => {
                let answers = if prompts.is_empty() {
                    vec![]
                } else if let (Some(pw), 1, false) = (
                    auto_password,
                    prompts.len(),
                    prompts.first().is_some_and(|p| p.echo),
                ) {
                    // Common PAM case: a single hidden "Password:" prompt.
                    vec![pw.expose().to_string()]
                } else {
                    let ps = prompts
                        .into_iter()
                        .map(|p| KbdPrompt {
                            text: p.prompt,
                            echo: p.echo,
                        })
                        .collect();
                    interaction
                        .keyboard_interactive(name, instructions, ps)
                        .await
                        .ok_or(CoreError::Cancelled)?
                };
                resp = handle
                    .authenticate_keyboard_interactive_respond(answers)
                    .await?;
            }
        }
    }
    Ok(false)
}

async fn authenticate(
    handle: &mut Handle,
    p: &ConnectParams,
    interaction: &dyn Interaction,
) -> Result<()> {
    let user = p.username.as_str();
    match &p.auth {
        AuthMethod::Password(pw) => {
            let r = handle.authenticate_password(user, pw.expose()).await?;
            if r.success() {
                return Ok(());
            }
            let kbd_offered = match &r {
                client::AuthResult::Failure {
                    remaining_methods, ..
                } => remaining_methods.contains(&MethodKind::KeyboardInteractive),
                _ => false,
            };
            if kbd_offered && auth_keyboard_interactive(handle, user, interaction, Some(pw)).await?
            {
                return Ok(());
            }
            Err(CoreError::AuthFailed)
        }
        AuthMethod::Key { path, passphrase } => {
            let key = keys::load_secret_key(path, passphrase.as_ref().map(|s| s.expose()))
                .map_err(|e| match (&e, passphrase) {
                    (keys::Error::KeyIsEncrypted, None) => CoreError::PassphraseRequired,
                    (_, Some(_))
                        if matches!(e, keys::Error::KeyIsEncrypted | keys::Error::SshKey(_)) =>
                    {
                        CoreError::BadPassphrase
                    }
                    _ => CoreError::BadKey(e.to_string()),
                })?;
            let hash = handle.best_supported_rsa_hash().await?.flatten();
            let r = handle
                .authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
                .await?;
            if r.success() {
                Ok(())
            } else {
                Err(CoreError::AuthFailed)
            }
        }
        AuthMethod::Agent => {
            let mut agent = AgentClient::connect_env()
                .await
                .map_err(|e| CoreError::AgentUnavailable(e.to_string()))?;
            let ids = agent
                .request_identities()
                .await
                .map_err(|e| CoreError::AgentUnavailable(e.to_string()))?;
            let hash = handle.best_supported_rsa_hash().await?.flatten();
            let mut tried = false;
            for id in ids {
                let russh::keys::agent::AgentIdentity::PublicKey { key, .. } = id else {
                    continue;
                };
                tried = true;
                let r = handle
                    .authenticate_publickey_with(user, key, hash, &mut agent)
                    .await
                    .map_err(|e| CoreError::AgentUnavailable(e.to_string()))?;
                if r.success() {
                    return Ok(());
                }
            }
            Err(if tried {
                CoreError::AuthFailed
            } else {
                CoreError::AgentEmpty
            })
        }
    }
}

async fn send_status(events: &mpsc::Sender<SessionEvent>, s: Status) {
    let _ = events.send(SessionEvent::Status(s)).await;
}

/// Connect, verify host key, authenticate, open a PTY shell.
/// Events are sent on `events`; a `Disconnected` status is always the last event
/// of a session that reached `Connected`.
pub async fn open(
    params: ConnectParams,
    interaction: Arc<dyn Interaction>,
    events: mpsc::Sender<SessionEvent>,
) -> Result<SessionHandle> {
    send_status(&events, Status::Connecting).await;

    let config = Arc::new(client::Config {
        inactivity_timeout: None,
        keepalive_interval: Some(Duration::from_secs(30)),
        preferred: russh::Preferred {
            // AES-GCM first: hardware accelerated on common CPUs, noticeably faster bulk transfers.
            cipher: std::borrow::Cow::Borrowed(&[
                russh::cipher::AES_256_GCM,
                russh::cipher::AES_128_GCM,
                russh::cipher::CHACHA20_POLY1305,
                // Fallbacks for older servers (still considered safe; CBC/3DES stay disabled).
                russh::cipher::AES_256_CTR,
                russh::cipher::AES_192_CTR,
                russh::cipher::AES_128_CTR,
            ]),
            ..russh::Preferred::DEFAULT
        },
        ..Default::default()
    });
    let rejection = Arc::new(Mutex::new(None));
    let handler = Client {
        host: params.host.clone(),
        port: params.port,
        known_hosts: params.known_hosts.clone(),
        interaction: interaction.clone(),
        rejection: rejection.clone(),
    };

    let connected = tokio::time::timeout(
        CONNECT_TIMEOUT,
        client::connect(config, (params.host.as_str(), params.port), handler),
    )
    .await
    .map_err(|_| CoreError::Timeout(format!("{}:{}", params.host, params.port)))?;
    let mut handle = match connected {
        Ok(h) => h,
        Err(e) => {
            if let Some(r) = rejection.lock().unwrap().take() {
                return Err(r);
            }
            return Err(map_connect_err(e, &params.host, params.port));
        }
    };

    send_status(&events, Status::Authenticating).await;
    authenticate(&mut handle, &params, interaction.as_ref()).await?;

    let mut channel = handle.channel_open_session().await?;
    channel
        .request_pty(
            false,
            "xterm-256color",
            params.cols as u32,
            params.rows as u32,
            0,
            0,
            &[],
        )
        .await?;
    channel.request_shell(false).await?;
    send_status(&events, Status::Connected).await;

    let (tx, mut rx) = mpsc::unbounded_channel::<Cmd>();
    let id = SessionId::new();
    let ssh = Arc::new(handle);
    let task_ssh = ssh.clone();

    tokio::spawn(async move {
        let mut reason: Option<String> = None;
        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(Cmd::Write(d)) => {
                        if channel.data(&d[..]).await.is_err() {
                            reason = Some("connection lost".into());
                            break;
                        }
                    }
                    Some(Cmd::Resize(c, r)) => { let _ = channel.window_change(c as u32, r as u32, 0, 0).await; }
                    Some(Cmd::Close) | None => break,
                },
                msg = channel.wait() => match msg {
                    Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                        if events.send(SessionEvent::Data(data.to_vec())).await.is_err() { break; }
                    }
                    Some(ChannelMsg::ExitStatus { exit_status }) => {
                        reason = Some(format!("remote shell exited with status {exit_status}"));
                    }
                    Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) => {
                        reason.get_or_insert_with(|| "closed by remote host".into());
                        break;
                    }
                    None => {
                        reason.get_or_insert_with(|| "connection lost".into());
                        break;
                    }
                    _ => {}
                },
            }
        }
        let _ = task_ssh
            .disconnect(Disconnect::ByApplication, "", "en")
            .await;
        send_status(&events, Status::Disconnected { reason }).await;
    });

    Ok(SessionHandle { id, tx, ssh })
}

/// Map `os-release` / `uname -s` output to an OS id used by the UI icons
/// (`ubuntu`, `debian`, `centos`, `fedora`, `rhel`, `rocky`, `alma`, `arch`, `opensuse`, `alpine`, `mint`,
/// `freebsd`, `macos`, or the generic `linux`). `None` when nothing recognisable was printed.
pub fn parse_os(text: &str) -> Option<String> {
    let field = |key: &str| -> Option<String> {
        text.lines().find_map(|l| {
            let v = l.strip_prefix(key)?.strip_prefix('=')?;
            Some(v.trim().trim_matches('"').trim_matches('\'').to_lowercase())
        })
    };
    let from_id = |id: &str| -> Option<&'static str> {
        Some(match id {
            "ubuntu" => "ubuntu",
            "debian" | "raspbian" => "debian",
            "centos" => "centos",
            "fedora" => "fedora",
            "rhel" | "ol" | "amzn" => "rhel",
            "rocky" => "rocky",
            "almalinux" => "alma",
            "arch" | "archarm" | "manjaro" | "endeavouros" => "arch",
            "alpine" => "alpine",
            "linuxmint" => "mint",
            "freebsd" => "freebsd",
            id if id.starts_with("opensuse") || id == "sles" || id == "sled" => "opensuse",
            _ => return None,
        })
    };
    if let Some(id) = field("ID") {
        if let Some(os) = from_id(&id) {
            return Some(os.into());
        }
    }
    if let Some(like) = field("ID_LIKE") {
        if let Some(os) = like.split_whitespace().find_map(from_id) {
            return Some(os.into());
        }
    }
    if field("ID").is_some() {
        return Some("linux".into());
    }
    match text.lines().map(str::trim).rfind(|l| !l.is_empty())? {
        "Darwin" => Some("macos".into()),
        "FreeBSD" => Some("freebsd".into()),
        "Linux" => Some("linux".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_detection_maps_common_distros() {
        let os = |t: &str| parse_os(t);
        assert_eq!(
            os("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n\nLinux").as_deref(),
            Some("ubuntu")
        );
        assert_eq!(
            os("ID=\"centos\"\nID_LIKE=\"rhel fedora\"\n").as_deref(),
            Some("centos")
        );
        assert_eq!(
            os("ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"").as_deref(),
            Some("rocky")
        );
        assert_eq!(
            os("ID=linuxmint\nID_LIKE=\"ubuntu debian\"").as_deref(),
            Some("mint")
        );
        assert_eq!(
            os("ID=pop\nID_LIKE=\"ubuntu debian\"").as_deref(),
            Some("ubuntu")
        );
        assert_eq!(
            os("ID=opensuse-leap\nID_LIKE=\"suse opensuse\"").as_deref(),
            Some("opensuse")
        );
        assert_eq!(os("ID=alpine").as_deref(), Some("alpine"));
        assert_eq!(os("ID=somethingnew\n\nLinux").as_deref(), Some("linux"));
        assert_eq!(os("\nDarwin\n").as_deref(), Some("macos"));
        assert_eq!(os("\nFreeBSD\n").as_deref(), Some("freebsd"));
        assert_eq!(os("garbage"), None);
        assert_eq!(os(""), None);
    }

    #[test]
    fn secret_debug_is_redacted() {
        let p = ConnectParams {
            host: "h".into(),
            port: 22,
            username: "u".into(),
            auth: AuthMethod::Key {
                path: "/k".into(),
                passphrase: Some(Secret::new("hunter2")),
            },
            cols: 80,
            rows: 24,
            known_hosts: None,
        };
        let s = format!("{p:?}");
        assert!(!s.contains("hunter2"));
        assert!(s.contains("redacted"));
        let p2 = AuthMethod::Password(Secret::new("hunter3"));
        assert!(!format!("{p2:?}").contains("hunter3"));
    }
}
