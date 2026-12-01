//! SSH session: one tokio task per session, driven through a command channel.
//!
//! M0 spike: password auth only, host keys are NOT verified yet (M1 adds known_hosts).

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use russh::client::{self, Handler};
use russh::keys::PublicKeyOrCertificate;
use russh::{ChannelMsg, Disconnect};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::error::{CoreError, Result};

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

/// Password wrapper whose Debug output is redacted.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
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
pub struct ConnectParams {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: Secret,
    pub cols: u16,
    pub rows: u16,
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
}

struct Client;

impl Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _key: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        // TODO(M1): verify against known_hosts. Spike only.
        Ok(true)
    }
}

/// Connect, authenticate, open a PTY shell. PTY output is sent on `output`;
/// the sender is dropped when the session ends.
pub async fn open(params: ConnectParams, output: mpsc::Sender<Vec<u8>>) -> Result<SessionHandle> {
    let config = Arc::new(client::Config {
        inactivity_timeout: None,
        keepalive_interval: Some(Duration::from_secs(30)),
        ..Default::default()
    });
    let mut handle = client::connect(config, (params.host.as_str(), params.port), Client)
        .await
        .map_err(|e| CoreError::Connect(e.to_string()))?;

    let auth = handle
        .authenticate_password(&params.username, params.password.expose())
        .await?;
    if !auth.success() {
        return Err(CoreError::AuthFailed);
    }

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

    let (tx, mut rx) = mpsc::unbounded_channel::<Cmd>();
    let id = SessionId::new();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(Cmd::Write(d)) => { if channel.data(&d[..]).await.is_err() { break; } }
                    Some(Cmd::Resize(c, r)) => { let _ = channel.window_change(c as u32, r as u32, 0, 0).await; }
                    Some(Cmd::Close) | None => break,
                },
                msg = channel.wait() => match msg {
                    Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                        if output.send(data.to_vec()).await.is_err() { break; }
                    }
                    Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => break,
                    _ => {}
                },
            }
        }
        let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
    });

    Ok(SessionHandle { id, tx })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_debug_is_redacted() {
        let p = ConnectParams {
            host: "h".into(),
            port: 22,
            username: "u".into(),
            password: Secret::new("hunter2"),
            cols: 80,
            rows: 24,
        };
        let s = format!("{p:?}");
        assert!(!s.contains("hunter2"));
        assert!(s.contains("redacted"));
    }
}
