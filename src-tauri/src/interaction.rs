//! Bridges skiff-core's `Interaction` trait to the UI: prompts are sent as
//! events on a Tauri channel and answered through `hostkey_respond` / `kbd_respond`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use skiff_core::session::{
    BoxFuture, HostKeyDecision, HostKeyInfo, Interaction, KbdPrompt, Status,
};
use tauri::ipc::Channel;
use tokio::sync::oneshot;

#[derive(Serialize, Clone)]
pub struct PromptDto {
    pub text: String,
    pub echo: bool,
}

/// Events pushed to the UI for one session.
#[derive(Serialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiEvent {
    Status {
        state: &'static str,
        reason: Option<String>,
    },
    HostkeyPrompt {
        prompt_id: u64,
        host: String,
        port: u16,
        key_type: String,
        fingerprint_sha256: String,
        is_changed: bool,
        old_fingerprint: Option<String>,
    },
    KbdPrompt {
        prompt_id: u64,
        name: String,
        instructions: String,
        prompts: Vec<PromptDto>,
    },
}

impl UiEvent {
    pub fn from_status(s: Status) -> Self {
        let (state, reason) = match s {
            Status::Connecting => ("connecting", None),
            Status::Authenticating => ("authenticating", None),
            Status::Connected => ("connected", None),
            Status::Disconnected { reason } => ("disconnected", reason),
        };
        UiEvent::Status { state, reason }
    }
}

#[derive(Default)]
pub struct Pending {
    next: AtomicU64,
    hostkey: Mutex<HashMap<u64, oneshot::Sender<HostKeyDecision>>>,
    kbd: Mutex<HashMap<u64, oneshot::Sender<Option<Vec<String>>>>>,
}

impl Pending {
    pub fn answer_hostkey(&self, id: u64, d: HostKeyDecision) {
        if let Some(tx) = self.hostkey.lock().unwrap().remove(&id) {
            let _ = tx.send(d);
        }
    }
    pub fn answer_kbd(&self, id: u64, answers: Option<Vec<String>>) {
        if let Some(tx) = self.kbd.lock().unwrap().remove(&id) {
            let _ = tx.send(answers);
        }
    }
}

pub struct UiInteraction {
    pub events: Channel<UiEvent>,
    pub pending: Arc<Pending>,
}

impl Interaction for UiInteraction {
    fn host_key(&self, info: HostKeyInfo) -> BoxFuture<HostKeyDecision> {
        let id = self.pending.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.hostkey.lock().unwrap().insert(id, tx);
        let sent = self.events.send(UiEvent::HostkeyPrompt {
            prompt_id: id,
            host: info.host,
            port: info.port,
            key_type: info.key_type,
            fingerprint_sha256: info.fingerprint_sha256,
            is_changed: info.is_changed,
            old_fingerprint: info.old_fingerprint,
        });
        Box::pin(async move {
            // No UI / dropped prompt => reject (fail closed).
            let deny = HostKeyDecision {
                accept: false,
                persist: false,
            };
            if sent.is_err() {
                return deny;
            }
            rx.await.unwrap_or(deny)
        })
    }

    fn keyboard_interactive(
        &self,
        name: String,
        instructions: String,
        prompts: Vec<KbdPrompt>,
    ) -> BoxFuture<Option<Vec<String>>> {
        let id = self.pending.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.kbd.lock().unwrap().insert(id, tx);
        let sent = self.events.send(UiEvent::KbdPrompt {
            prompt_id: id,
            name,
            instructions,
            prompts: prompts
                .into_iter()
                .map(|p| PromptDto {
                    text: p.text,
                    echo: p.echo,
                })
                .collect(),
        });
        Box::pin(async move {
            if sent.is_err() {
                return None;
            }
            rx.await.unwrap_or(None)
        })
    }
}
