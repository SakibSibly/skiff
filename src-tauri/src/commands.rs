//! Thin Tauri adapter over skiff-core.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use skiff_core::hosts::{Group, Host, HostInput, HostStore};
use skiff_core::secrets::{delete_host_secrets, KeyringStore, SecretKind, SecretStore};
use skiff_core::session::{
    self, AuthMethod, ConnectParams, HostKeyDecision, Secret, SessionEvent, SessionHandle,
};
use skiff_core::sftp::{
    Entry as FileEntry, Listing, Resolution, Sftp, TransferEvent, TransferInfo, TransferQueue,
};
use skiff_core::ssh_config::{self, ImportReport};
use skiff_core::CoreError;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::State;
use tokio::sync::{mpsc, Notify};

use crate::interaction::{Pending, UiEvent, UiInteraction};

const FLUSH_BYTES: usize = 32 * 1024;
/// Max bytes sent to the UI but not yet acknowledged as rendered (tuned in M4, see docs/perf.md).
const HIGH_WATER: usize = 4 * 1024 * 1024;
const FLUSH_INTERVAL: Duration = Duration::from_millis(8);

pub struct AppState {
    sessions: Mutex<HashMap<String, Entry>>,
    pending: Arc<Pending>,
    secrets: Arc<dyn SecretStore>,
    store: Arc<HostStore>,
    sftps: Mutex<HashMap<String, SftpEntry>>,
}

struct SftpEntry {
    sftp: Sftp,
    queue: TransferQueue,
}

impl AppState {
    /// Opens (and migrates) the SQLite database at `$XDG_DATA_HOME/skiff/skiff.db`.
    pub fn new() -> Result<Self, CoreError> {
        let path = dirs_path()?;
        Ok(Self {
            sessions: Mutex::default(),
            pending: Arc::default(),
            secrets: Arc::new(KeyringStore),
            store: Arc::new(HostStore::open(&path)?),
            sftps: Mutex::default(),
        })
    }
}

fn dirs_path() -> Result<PathBuf, CoreError> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .ok_or_else(|| CoreError::Invalid("cannot locate the data directory".into()))?;
    Ok(base.join("skiff").join("skiff.db"))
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
    let touch_id = params.host_id.clone();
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

    if let Some(hid) = &touch_id {
        let _ = state.store.touch_connected(hid);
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

#[tauri::command]
pub fn secret_get(
    state: State<'_, AppState>,
    host_id: String,
    secret_kind: String,
) -> Result<Option<String>, AppError> {
    Ok(state.secrets.get(&host_id, kind(&secret_kind)?)?)
}

// ---- hosts, groups, import, settings ----

#[tauri::command]
pub fn hosts_list(
    state: State<'_, AppState>,
    query: Option<String>,
) -> Result<Vec<Host>, AppError> {
    Ok(state.store.list(query.as_deref())?)
}

#[tauri::command]
pub fn host_get(state: State<'_, AppState>, id: String) -> Result<Host, AppError> {
    Ok(state.store.get(&id)?)
}

#[tauri::command]
pub fn host_create(state: State<'_, AppState>, input: HostInput) -> Result<Host, AppError> {
    Ok(state.store.create(&input)?)
}

#[tauri::command]
pub fn host_update(
    state: State<'_, AppState>,
    id: String,
    input: HostInput,
) -> Result<Host, AppError> {
    Ok(state.store.update(&id, &input)?)
}

/// Move hosts into a group, or out of all groups when `group_id` is empty.
#[tauri::command]
pub fn hosts_set_group(
    state: State<'_, AppState>,
    ids: Vec<String>,
    group_id: Option<String>,
) -> Result<(), AppError> {
    Ok(state.store.set_group(&ids, group_id.as_deref())?)
}

/// Detect the remote OS of a live session and remember it on the saved host. Returns the OS id, if known.
/// Does nothing (returns the stored value) when the host already has one, so a user's choice is never overwritten.
#[tauri::command]
pub async fn session_detect_os(
    state: State<'_, AppState>,
    id: String,
    host_id: String,
) -> Result<Option<String>, AppError> {
    if let Ok(h) = state.store.get(&host_id) {
        if h.os.is_some() {
            return Ok(h.os);
        }
    } else {
        return Ok(None);
    }
    let handle = get(&state, &id)?;
    let os = handle.detect_os().await;
    if let Some(os) = &os {
        state.store.set_os(&host_id, Some(os))?;
    }
    Ok(os)
}

/// Deletes the host and its keyring entries.
#[tauri::command]
pub fn host_delete(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    state.store.delete(&id)?;
    delete_host_secrets(state.secrets.as_ref(), &id)?;
    Ok(())
}

#[tauri::command]
pub fn host_duplicate(state: State<'_, AppState>, id: String) -> Result<Host, AppError> {
    Ok(state.store.duplicate(&id)?)
}

#[tauri::command]
pub fn groups_list(state: State<'_, AppState>) -> Result<Vec<Group>, AppError> {
    Ok(state.store.groups()?)
}

#[tauri::command]
pub fn group_create(
    state: State<'_, AppState>,
    name: String,
    parent_id: Option<String>,
) -> Result<Group, AppError> {
    Ok(state.store.group_create(&name, parent_id.as_deref())?)
}

#[tauri::command]
pub fn group_rename(state: State<'_, AppState>, id: String, name: String) -> Result<(), AppError> {
    Ok(state.store.group_rename(&id, &name)?)
}

#[tauri::command]
pub fn group_delete(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(state.store.group_delete(&id)?)
}

#[tauri::command]
pub fn group_move(
    state: State<'_, AppState>,
    id: String,
    parent_id: Option<String>,
    sort_order: i64,
) -> Result<(), AppError> {
    Ok(state
        .store
        .group_move(&id, parent_id.as_deref(), sort_order)?)
}

#[tauri::command]
pub fn ssh_config_import(
    state: State<'_, AppState>,
    path: Option<String>,
) -> Result<ImportReport, AppError> {
    let p = path.map(|p| expand_tilde(&p));
    Ok(ssh_config::import_file(&state.store, p.as_deref())?)
}

#[tauri::command]
pub fn settings_get(
    state: State<'_, AppState>,
) -> Result<HashMap<String, serde_json::Value>, AppError> {
    Ok(state.store.settings_all()?)
}

/// Merge `patch` (key -> JSON value) into the stored settings and return all settings.
#[tauri::command]
pub fn settings_set(
    state: State<'_, AppState>,
    patch: HashMap<String, serde_json::Value>,
) -> Result<HashMap<String, serde_json::Value>, AppError> {
    for (k, v) in &patch {
        if k.is_empty() || k.len() > 64 {
            return Err(err("invalid", "invalid settings key"));
        }
        state.store.setting_set(k, v)?;
    }
    Ok(state.store.settings_all()?)
}

// ---- SFTP ----

fn sftp_of(state: &State<'_, AppState>, id: &str) -> Result<(Sftp, TransferQueue), AppError> {
    state
        .sftps
        .lock()
        .unwrap()
        .get(id)
        .map(|e| (e.sftp.clone(), e.queue.clone()))
        .ok_or_else(|| err("not_found", "no such sftp session"))
}

/// Open an SFTP channel on an existing SSH session. Transfer events arrive on `events`.
#[tauri::command]
pub async fn sftp_open(
    state: State<'_, AppState>,
    session_id: String,
    events: Channel<TransferEvent>,
) -> Result<String, AppError> {
    let session = get(&state, &session_id)?;
    let sftp = Sftp::new(session.open_sftp().await?);
    let (tx, mut rx) = mpsc::unbounded_channel::<TransferEvent>();
    tokio::spawn(async move {
        while let Some(e) = rx.recv().await {
            if events.send(e).is_err() {
                break;
            }
        }
    });
    let queue = TransferQueue::new(sftp.clone(), tx);
    let id = format!("sftp-{session_id}");
    // Re-opening replaces (and cancels) any previous SFTP session for this SSH session.
    let old = state
        .sftps
        .lock()
        .unwrap()
        .insert(id.clone(), SftpEntry { sftp, queue });
    if let Some(o) = old {
        o.queue.cancel_all();
    }
    Ok(id)
}

#[tauri::command]
pub async fn sftp_close(state: State<'_, AppState>, sftp_id: String) -> Result<(), AppError> {
    let e = state.sftps.lock().unwrap().remove(&sftp_id);
    if let Some(e) = e {
        e.queue.cancel_all();
        e.sftp.close().await;
    }
    Ok(())
}

#[tauri::command]
pub async fn sftp_list(
    state: State<'_, AppState>,
    sftp_id: String,
    path: String,
) -> Result<Listing, AppError> {
    Ok(sftp_of(&state, &sftp_id)?.0.list(&path).await?)
}

#[tauri::command]
pub async fn sftp_stat(
    state: State<'_, AppState>,
    sftp_id: String,
    path: String,
) -> Result<FileEntry, AppError> {
    Ok(sftp_of(&state, &sftp_id)?.0.stat(&path).await?)
}

#[tauri::command]
pub async fn sftp_mkdir(
    state: State<'_, AppState>,
    sftp_id: String,
    path: String,
) -> Result<(), AppError> {
    Ok(sftp_of(&state, &sftp_id)?.0.mkdir(&path).await?)
}

#[tauri::command]
pub async fn sftp_rename(
    state: State<'_, AppState>,
    sftp_id: String,
    from: String,
    to: String,
) -> Result<(), AppError> {
    Ok(sftp_of(&state, &sftp_id)?.0.rename(&from, &to).await?)
}

#[tauri::command]
pub async fn sftp_delete(
    state: State<'_, AppState>,
    sftp_id: String,
    path: String,
    recursive: bool,
) -> Result<(), AppError> {
    Ok(sftp_of(&state, &sftp_id)?
        .0
        .delete(&path, recursive)
        .await?)
}

#[tauri::command]
pub async fn sftp_chmod(
    state: State<'_, AppState>,
    sftp_id: String,
    path: String,
    mode: u32,
) -> Result<(), AppError> {
    Ok(sftp_of(&state, &sftp_id)?.0.chmod(&path, mode).await?)
}

#[tauri::command]
pub async fn sftp_upload(
    state: State<'_, AppState>,
    sftp_id: String,
    local_paths: Vec<String>,
    remote_dir: String,
) -> Result<Vec<TransferInfo>, AppError> {
    let q = sftp_of(&state, &sftp_id)?.1;
    let paths = local_paths.into_iter().map(PathBuf::from).collect();
    Ok(q.upload(paths, remote_dir).await?)
}

#[tauri::command]
pub async fn sftp_download(
    state: State<'_, AppState>,
    sftp_id: String,
    remote_paths: Vec<String>,
    local_dir: String,
) -> Result<Vec<TransferInfo>, AppError> {
    let q = sftp_of(&state, &sftp_id)?.1;
    Ok(q.download(remote_paths, PathBuf::from(local_dir)).await?)
}

#[tauri::command]
pub fn transfer_cancel(
    state: State<'_, AppState>,
    sftp_id: String,
    id: u64,
) -> Result<(), AppError> {
    sftp_of(&state, &sftp_id)?.1.cancel(id);
    Ok(())
}

#[tauri::command]
pub fn transfer_resolve(
    state: State<'_, AppState>,
    sftp_id: String,
    conflict_id: u64,
    resolution: Resolution,
    apply_to_all: bool,
) -> Result<(), AppError> {
    sftp_of(&state, &sftp_id)?
        .1
        .resolve_conflict(conflict_id, resolution, apply_to_all);
    Ok(())
}
