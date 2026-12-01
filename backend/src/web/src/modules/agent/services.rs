//! Live WebSocket session registry for connected Rose Agents.
//!
//! Uses bounded per-session outbound queues and explicit shutdown signals so:
//! - Slow or stalled agents cannot grow memory without bound.
//! - Replacing an old session, rotating a machine token, or deleting a machine
//!   immediately terminates both read and write halves of the old WebSocket.
//! - ACKs are delivered only to the exact session that submitted the report.

use crate::shared::rose_protocol::PanelMessage;
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{RwLock, mpsc, watch};

const OUTBOUND_QUEUE_CAPACITY: usize = 64;

#[derive(Clone)]
struct AgentSession {
    session_id: u64,
    tx: mpsc::Sender<PanelMessage>,
    shutdown_tx: watch::Sender<bool>,
    _connected_at: i64,
}

#[derive(Clone, Default)]
pub struct AgentHub {
    next_session_id: Arc<AtomicU64>,
    sessions: Arc<RwLock<HashMap<String, AgentSession>>>,
}

impl AgentHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn register(
        &self,
        machine_id: String,
    ) -> (u64, mpsc::Receiver<PanelMessage>, watch::Receiver<bool>) {
        let session_id = self.next_session_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = mpsc::channel(OUTBOUND_QUEUE_CAPACITY);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let mut map = self.sessions.write().await;
        if let Some(prev) = map.insert(
            machine_id,
            AgentSession {
                session_id,
                tx,
                shutdown_tx,
                _connected_at: Utc::now().timestamp(),
            },
        ) {
            let _ = prev.shutdown_tx.send(true);
        }
        (session_id, rx, shutdown_rx)
    }

    pub async fn unregister(&self, machine_id: &str, session_id: u64) {
        let mut map = self.sessions.write().await;
        if let Some(existing) = map.get(machine_id) {
            if existing.session_id == session_id {
                if let Some(removed) = map.remove(machine_id) {
                    let _ = removed.shutdown_tx.send(true);
                }
            }
        }
    }

    /// Forcefully disconnects the currently active session for `machine_id` (e.g. token rotation or deletion).
    pub async fn disconnect(&self, machine_id: &str) -> bool {
        let mut map = self.sessions.write().await;
        if let Some(removed) = map.remove(machine_id) {
            let _ = removed.shutdown_tx.send(true);
            true
        } else {
            false
        }
    }

    pub async fn is_online(&self, machine_id: &str) -> bool {
        let map = self.sessions.read().await;
        map.get(machine_id).is_some_and(|s| !s.tx.is_closed())
    }

    pub async fn online_machines(&self) -> HashSet<String> {
        let map = self.sessions.read().await;
        map.iter()
            .filter(|(_, s)| !s.tx.is_closed())
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub async fn send(&self, machine_id: &str, msg: PanelMessage) -> bool {
        let session = {
            let map = self.sessions.read().await;
            map.get(machine_id).cloned()
        };
        let Some(session) = session else {
            return false;
        };
        match session.tx.try_send(msg) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                tracing::warn!(
                    machine_id = %machine_id,
                    session_id = session.session_id,
                    "agent outbound queue full; disconnecting stalled session"
                );
                self.unregister(machine_id, session.session_id).await;
                let _ = session.shutdown_tx.send(true);
                false
            }
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    }

    /// Sends a message strictly to the specific `session_id` (never to a newer replacing session).
    pub async fn send_to_session(
        &self,
        machine_id: &str,
        session_id: u64,
        msg: PanelMessage,
    ) -> bool {
        let session = {
            let map = self.sessions.read().await;
            map.get(machine_id)
                .filter(|s| s.session_id == session_id)
                .cloned()
        };
        let Some(session) = session else {
            return false;
        };
        match session.tx.try_send(msg) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                tracing::warn!(
                    machine_id = %machine_id,
                    session_id,
                    "agent outbound queue full during session reply; disconnecting stalled session"
                );
                self.unregister(machine_id, session_id).await;
                let _ = session.shutdown_tx.send(true);
                false
            }
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    }
}
