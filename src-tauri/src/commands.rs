//! Thin Tauri adapter over skiff-core.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use skiff_core::session::{self, ConnectParams, Secret, SessionHandle};
use skiff_core::CoreError;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::State;
use tokio::sync::{mpsc, Notify};

const FLUSH_BYTES: usize = 16 * 1024;
/// Max bytes sent to the UI but not yet acknowledged as rendered.
const HIGH_WATER: usize = 2 * 1024 * 1024;
const FLUSH_INTERVAL: Duration = Duration::from_millis(8);

#[derive(Default)]
pub struct AppState {
    sessions: Mutex<HashMap<String, Entry>>,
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
        let code = match &e {
            CoreError::Connect(_) => "connect",
            CoreError::AuthFailed => "auth_failed",
            CoreError::Ssh(_) => "ssh",
            CoreError::Closed => "closed",
        };
        Self {
            code,
            message: e.to_string(),
        }
    }
}

fn not_found() -> AppError {
    AppError {
        code: "not_found",
        message: "no such session".into(),
    }
}

#[derive(Deserialize)]
pub struct OpenParams {
    host: String,
    port: u16,
    username: String,
    password: String,
    cols: u16,
    rows: u16,
}

#[tauri::command]
pub async fn session_open(
    state: State<'_, AppState>,
    params: OpenParams,
    output: Channel<InvokeResponseBody>,
) -> Result<String, AppError> {
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(64);
    let handle = session::open(
        ConnectParams {
            host: params.host,
            port: params.port,
            username: params.username,
            password: Secret::new(params.password),
            cols: params.cols,
            rows: params.rows,
        },
        tx,
    )
    .await?;
    let id = handle.id.0.to_string();
    let flow = Arc::new(Flow::default());
    state.sessions.lock().unwrap().insert(
        id.clone(),
        Entry {
            handle,
            flow: flow.clone(),
        },
    );

    // Coalesce PTY output into frames: flush at 16 KiB or every ~8 ms.
    tokio::spawn(async move {
        let mut buf: Vec<u8> = Vec::with_capacity(FLUSH_BYTES * 2);
        loop {
            if buf.is_empty() {
                match rx.recv().await {
                    Some(d) => buf.extend_from_slice(&d),
                    None => break,
                }
            }
            let deadline = tokio::time::sleep(FLUSH_INTERVAL);
            tokio::pin!(deadline);
            let mut closed = false;
            while buf.len() < FLUSH_BYTES {
                tokio::select! {
                    _ = &mut deadline => break,
                    d = rx.recv() => match d {
                        Some(d) => buf.extend_from_slice(&d),
                        None => { closed = true; break; }
                    },
                }
            }
            // Backpressure: wait until the UI has rendered enough of what we sent.
            while flow.inflight.load(Ordering::Acquire) >= HIGH_WATER {
                flow.notify.notified().await;
            }
            let frame = std::mem::take(&mut buf);
            flow.inflight.fetch_add(frame.len(), Ordering::AcqRel);
            if output.send(InvokeResponseBody::Raw(frame)).is_err() || closed {
                break;
            }
        }
    });
    Ok(id)
}

fn get(state: &State<'_, AppState>, id: &str) -> Result<SessionHandle, AppError> {
    state
        .sessions
        .lock()
        .unwrap()
        .get(id)
        .map(|e| e.handle.clone())
        .ok_or_else(not_found)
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

/// Spike-only (M0): benchmark config comes from `SKIFF_BENCH` (JSON). Removed after M0.
#[tauri::command]
pub fn bench_config() -> Option<String> {
    std::env::var("SKIFF_BENCH").ok()
}

#[tauri::command]
pub fn bench_report(text: String) {
    eprintln!("{text}");
    std::process::exit(0);
}

#[tauri::command]
pub fn bench_log(text: String) {
    eprintln!("[ui] {text}");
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
