//! Live WebSocket session registry for connected Rose Agents.

use crate::shared::rose_protocol::PanelMessage;
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{RwLock, mpsc};

#[derive(Clone)]
struct AgentSession {
    session_id: u64,
    tx: mpsc::UnboundedSender<PanelMessage>,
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
    ) -> (u64, mpsc::UnboundedReceiver<PanelMessage>) {
        let session_id = self.next_session_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = mpsc::unbounded_channel();
        let mut map = self.sessions.write().await;
        map.insert(
            machine_id,
            AgentSession {
                session_id,
                tx,
                _connected_at: Utc::now().timestamp(),
            },
        );
        (session_id, rx)
    }

    pub async fn unregister(&self, machine_id: &str, session_id: u64) {
        let mut map = self.sessions.write().await;
        if let Some(existing) = map.get(machine_id) {
            if existing.session_id == session_id {
                map.remove(machine_id);
            }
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
        let map = self.sessions.read().await;
        if let Some(session) = map.get(machine_id) {
            session.tx.send(msg).is_ok()
        } else {
            false
        }
    }
}
