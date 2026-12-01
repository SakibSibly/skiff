//! Thin Tauri adapter over skiff-core.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use skiff_core::secrets::{KeyringStore, SecretKind, SecretStore};
use skiff_core::session::{
    self, AuthMethod, ConnectParams, HostKeyDecision, Secret, SessionEvent, SessionHandle,
};
use skiff_core::CoreError;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::State;
use tokio::sync::{mpsc, Notify};

use crate::interaction::{Pending, UiEvent, UiInteraction};

const FLUSH_BYTES: usize = 16 * 1024;
/// Max bytes sent to the UI but not yet acknowledged as rendered.
const HIGH_WATER: usize = 2 * 1024 * 1024;
const FLUSH_INTERVAL: Duration = Duration::from_millis(8);

pub struct AppState {
    sessions: Mutex<HashMap<String, Entry>>,
    pending: Arc<Pending>,
    secrets: Arc<dyn SecretStore>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            sessions: Mutex::default(),
            pending: Arc::default(),
            secrets: Arc::new(KeyringStore),
        }
    }
}

/// Output flow control: bytes in flight to the UI, woken by `session_ack`.
#[derive(Default)]
struct Flow {
    inflight: AtomicUsize,
    notify: Notify,
}

struct Entry {
    handle: SessionHandle,
    flow: Arc<Flow>,
}

#[derive(Debug, Serialize)]
pub struct AppError {
    code: &'static str,
    message: String,
}

impl From<CoreError> for AppError {
    fn from(e: CoreError) -> Self {
        Self {
            code: e.code(),
            message: e.to_string(),
        }
    }
}

fn err(code: &'static str, message: &str) -> AppError {
    AppError {
        code,
        message: message.into(),
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AuthDto {
    Password {
        password: Option<String>,
    },
    Key {
        identity_file: String,
        passphrase: Option<String>,
    },
    Agent,
}

#[derive(Deserialize)]
pub struct OpenParams {
    host: String,
    port: u16,
    username: String,
    auth: AuthDto,
    /// Saved host id: used to look up / store keyring secrets.
    host_id: Option<String>,
    /// Store the supplied password/passphrase in the keyring after a successful login.
    save_secret: bool,
    cols: u16,
    rows: u16,
}

fn expand_tilde(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(rest))
            .unwrap_or_else(|| p.into()),
        None => p.into(),
    }
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, CoreError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| err("internal", "task failed"))?
        .map_err(Into::into)
}

/// Resolve the secret to use: explicit value first, then the keyring (if a host id is known).
async fn resolve_secret(
    store: &Arc<dyn SecretStore>,
    host_id: &Option<String>,
    kind: SecretKind,
    given: Option<String>,
) -> Result<Option<(Secret, bool)>, AppError> {
    if let Some(v) = given.filter(|v| !v.is_empty()) {
        return Ok(Some((Secret::new(v), true)));
    }
    let Some(id) = host_id.clone() else {
        return Ok(None);
    };
    let store = store.clone();
    let stored = blocking(move || store.get(&id, kind)).await?;
    Ok(stored.map(|v| (Secret::new(v), false)))
}

#[tauri::command]
pub async fn session_open(
    state: State<'_, AppState>,
    params: OpenParams,
    output: Channel<InvokeResponseBody>,
    events: Channel<UiEvent>,
) -> Result<String, AppError> {
    // (secret kind, value, came-from-user) so we can offer to save after success.
    let mut to_save: Option<(SecretKind, Secret)> = None;
    let auth = match params.auth {
        AuthDto::Password { password } => {
            let (s, fresh) = resolve_secret(
                &state.secrets,
                &params.host_id,
                SecretKind::Password,
                password,
            )
            .await?
            .ok_or(CoreError::PasswordRequired)?;
            if fresh {
                to_save = Some((SecretKind::Password, s.clone()));
            }
            AuthMethod::Password(s)
        }
        AuthDto::Key {
            identity_file,
            passphrase,
        } => {
            let pp = resolve_secret(
                &state.secrets,
                &params.host_id,
                SecretKind::Passphrase,
                passphrase,
            )
            .await?;
            if let Some((s, true)) = &pp {
                to_save = Some((SecretKind::Passphrase, s.clone()));
            }
            AuthMethod::Key {
                path: expand_tilde(&identity_file),
                passphrase: pp.map(|(s, _)| s),
            }
        }
        AuthDto::Agent => AuthMethod::Agent,
    };

    let (tx, mut rx) = mpsc::channel::<SessionEvent>(64);
    let flow = Arc::new(Flow::default());

    // Pump: forwards status immediately; coalesces PTY output into frames
    // (16 KiB or ~8 ms) with backpressure from UI acks.
    let pump_flow = flow.clone();
    let pump_events = events.clone();
    tokio::spawn(async move {
        let mut buf: Vec<u8> = Vec::with_capacity(FLUSH_BYTES * 2);
        let mut deadline: Option<tokio::time::Instant> = None;
        async fn flush(buf: &mut Vec<u8>, flow: &Flow, out: &Channel<InvokeResponseBody>) -> bool {
            if buf.is_empty() {
                return true;
            }
            while flow.inflight.load(Ordering::Acquire) >= HIGH_WATER {
                flow.notify.notified().await;
            }
            let frame = std::mem::take(buf);
            flow.inflight.fetch_add(frame.len(), Ordering::AcqRel);
            out.send(InvokeResponseBody::Raw(frame)).is_ok()
        }
        loop {
            let ev = match deadline {
                Some(d) => match tokio::time::timeout_at(d, rx.recv()).await {
                    Ok(e) => e,
                    Err(_) => {
                        deadline = None;
                        if !flush(&mut buf, &pump_flow, &output).await {
                            break;
                        }
                        continue;
                    }
                },
                None => rx.recv().await,
            };
            match ev {
                None => {
                    flush(&mut buf, &pump_flow, &output).await;
                    break;
                }
                Some(SessionEvent::Data(d)) => {
                    buf.extend_from_slice(&d);
                    if buf.len() >= FLUSH_BYTES {
                        deadline = None;
                        if !flush(&mut buf, &pump_flow, &output).await {
                            break;
                        }
                    } else if deadline.is_none() {
                        deadline = Some(tokio::time::Instant::now() + FLUSH_INTERVAL);
                    }
                }
                Some(SessionEvent::Status(s)) => {
                    deadline = None;
                    flush(&mut buf, &pump_flow, &output).await;
                    let _ = pump_events.send(UiEvent::from_status(s));
                }
            }
        }
    });

    let interaction = Arc::new(UiInteraction {
        events,
        pending: state.pending.clone(),
    });
    let handle = session::open(
        ConnectParams {
            host: params.host,
            port: params.port,
            username: params.username,
            auth,
            cols: params.cols,
            rows: params.rows,
            known_hosts: None,
        },
        interaction,
        tx,
    )
    .await?;

    // Login succeeded: persist the secret only if the user asked for it.
    if let (true, Some(id), Some((kind, secret))) = (params.save_secret, params.host_id, to_save) {
        let store = state.secrets.clone();
        blocking(move || store.set(&id, kind, secret.expose())).await?;
    }

    let id = handle.id.0.to_string();
    state
        .sessions
        .lock()
        .unwrap()
        .insert(id.clone(), Entry { handle, flow });
    Ok(id)
}

fn get(state: &State<'_, AppState>, id: &str) -> Result<SessionHandle, AppError> {
    state
        .sessions
        .lock()
        .unwrap()
        .get(id)
        .map(|e| e.handle.clone())
        .ok_or_else(|| err("not_found", "no such session"))
}

#[tauri::command]
pub fn session_write(
    state: State<'_, AppState>,
    id: String,
    data: Vec<u8>,
) -> Result<(), AppError> {
    Ok(get(&state, &id)?.write(data)?)
}

#[tauri::command]
pub fn session_resize(
    state: State<'_, AppState>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), AppError> {
    Ok(get(&state, &id)?.resize(cols, rows)?)
}

#[tauri::command]
pub fn session_close(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    if let Some(e) = state.sessions.lock().unwrap().remove(&id) {
        e.handle.close();
        e.flow.inflight.store(0, Ordering::Release);
        e.flow.notify.notify_waiters();
    }
    Ok(())
}

/// UI reports `bytes` of output as rendered; releases backpressure.
#[tauri::command]
pub fn session_ack(state: State<'_, AppState>, id: String, bytes: usize) {
    if let Some(e) = state.sessions.lock().unwrap().get(&id) {
        let _ = e
            .flow
            .inflight
            .try_update(Ordering::AcqRel, Ordering::Acquire, |v| {
                Some(v.saturating_sub(bytes))
            });
        e.flow.notify.notify_waiters();
    }
}

#[tauri::command]
pub fn hostkey_respond(state: State<'_, AppState>, prompt_id: u64, accept: bool, persist: bool) {
    state
        .pending
        .answer_hostkey(prompt_id, HostKeyDecision { accept, persist });
}

#[tauri::command]
pub fn kbd_respond(state: State<'_, AppState>, prompt_id: u64, answers: Option<Vec<String>>) {
    state.pending.answer_kbd(prompt_id, answers);
}

fn kind(s: &str) -> Result<SecretKind, AppError> {
    SecretKind::parse(s).ok_or_else(|| err("invalid", "unknown secret kind"))
}

/// Secrets are write-only from the UI's perspective: there is no getter.
#[tauri::command]
pub fn secret_set(
    state: State<'_, AppState>,
    host_id: String,
    secret_kind: String,
    value: String,
) -> Result<(), AppError> {
    Ok(state.secrets.set(&host_id, kind(&secret_kind)?, &value)?)
}

#[tauri::command]
pub fn secret_delete(
    state: State<'_, AppState>,
    host_id: String,
    secret_kind: String,
) -> Result<(), AppError> {
    Ok(state.secrets.delete(&host_id, kind(&secret_kind)?)?)
}

#[tauri::command]
pub fn secret_exists(
    state: State<'_, AppState>,
    host_id: String,
    secret_kind: String,
) -> Result<bool, AppError> {
    Ok(state.secrets.exists(&host_id, kind(&secret_kind)?)?)
}
