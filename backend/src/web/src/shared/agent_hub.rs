//! Live WebSocket session registry for connected Rose Agents.
//!
//! Each session has an outbox that keeps only the newest state per machine and node instead
//! of a queue of messages:
//! - A burst of changes replaces what has not been sent yet, so it can neither grow memory
//!   without bound nor overflow and cost a healthy agent its connection.
//! - Replacing an old session, rotating a machine token, or deleting a machine
//!   immediately terminates both read and write halves of the old WebSocket.
//! - ACKs are delivered only to the exact session that submitted the report.

use crate::shared::live::{Live, Topic};
use crate::shared::rose_protocol::PanelMessage;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{Notify, RwLock, watch};

/// Fingerprints of the state a session was last given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SentState {
    pub revision: u64,
    /// Routing and nodes without their users.
    pub structure: u64,
    /// Users by node id.
    pub users: HashMap<u64, u64>,
}

/// A state change for one session.
pub struct Delivery {
    /// The whole state (`sync_nodes`), when more than user lists changed.
    pub full: Option<PanelMessage>,
    /// New user lists by node id, when only those changed.
    pub users: Vec<(u64, Vec<Value>)>,
    /// What the agent has once this delivery is applied.
    pub sent: SentState,
}

#[derive(Default)]
struct OutboxState {
    acks: VecDeque<u64>,
    force_report: bool,
    /// Id and version of a requested upgrade.
    upgrade: Option<(String, String)>,
    full: Option<PanelMessage>,
    users: BTreeMap<u64, Vec<Value>>,
    sent: Option<Arc<SentState>>,
    /// The agent takes `allow` routing rules, as its hello said.
    allow_rules: bool,
}

#[derive(Default)]
struct Outbox {
    state: Mutex<OutboxState>,
    wake: Notify,
}

impl Outbox {
    fn lock(&self) -> MutexGuard<'_, OutboxState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, change: impl FnOnce(&mut OutboxState)) {
        change(&mut self.lock());
        self.wake.notify_one();
    }

    fn pop(&self) -> Option<PanelMessage> {
        let mut state = self.lock();
        if let Some(batch_id) = state.acks.pop_front() {
            return Some(PanelMessage::Ack { batch_id });
        }
        if std::mem::take(&mut state.force_report) {
            return Some(PanelMessage::ForceReport);
        }
        if let Some((id, version)) = state.upgrade.take() {
            return Some(PanelMessage::Upgrade { id, version });
        }
        if let Some(full) = state.full.take() {
            return Some(full);
        }
        state
            .users
            .pop_first()
            .map(|(node_id, users)| PanelMessage::UpdateUsers { node_id, users })
    }
}

/// The sending half of a session's connection takes its messages from here.
pub struct OutboxReader {
    outbox: Arc<Outbox>,
}

impl OutboxReader {
    /// The next message; waits while there is none. Safe to drop while waiting.
    pub async fn next(&mut self) -> PanelMessage {
        loop {
            if let Some(msg) = self.outbox.pop() {
                return msg;
            }
            self.outbox.wake.notified().await;
        }
    }
}

#[derive(Clone)]
struct AgentSession {
    session_id: u64,
    outbox: Arc<Outbox>,
    shutdown_tx: watch::Sender<bool>,
}

impl AgentSession {
    /// The connection's tasks hold the shutdown receivers for as long as they run.
    fn is_open(&self) -> bool {
        !self.shutdown_tx.is_closed()
    }
}

/// A connected machine and what it was last given (`None` until its first state).
pub struct ConnectedSession {
    pub machine_id: String,
    pub session_id: u64,
    pub sent: Option<Arc<SentState>>,
    pub allow_rules: bool,
}

#[derive(Clone, Default)]
pub struct AgentHub {
    next_session_id: Arc<AtomicU64>,
    sessions: Arc<RwLock<HashMap<String, AgentSession>>>,
    live: Live,
}

impl AgentHub {
    pub fn new(live: Live) -> Self {
        Self {
            live,
            ..Self::default()
        }
    }

    pub async fn register(&self, machine_id: String) -> (u64, OutboxReader, watch::Receiver<bool>) {
        let session_id = self.next_session_id.fetch_add(1, Ordering::Relaxed) + 1;
        let outbox = Arc::<Outbox>::default();
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let mut map = self.sessions.write().await;
        if let Some(prev) = map.insert(
            machine_id,
            AgentSession {
                session_id,
                outbox: outbox.clone(),
                shutdown_tx,
            },
        ) {
            let _ = prev.shutdown_tx.send(true);
        }
        self.live.changed(Topic::Machines);
        (session_id, OutboxReader { outbox }, shutdown_rx)
    }

    pub async fn unregister(&self, machine_id: &str, session_id: u64) {
        let mut map = self.sessions.write().await;
        if map
            .get(machine_id)
            .is_some_and(|s| s.session_id == session_id)
            && let Some(removed) = map.remove(machine_id)
        {
            let _ = removed.shutdown_tx.send(true);
            self.live.changed(Topic::Machines);
        }
    }

    /// Forcefully disconnects the currently active session for `machine_id` (e.g. token rotation or deletion).
    pub async fn disconnect(&self, machine_id: &str) -> bool {
        let mut map = self.sessions.write().await;
        if let Some(removed) = map.remove(machine_id) {
            let _ = removed.shutdown_tx.send(true);
            self.live.changed(Topic::Machines);
            true
        } else {
            false
        }
    }

    pub async fn is_online(&self, machine_id: &str) -> bool {
        let map = self.sessions.read().await;
        map.get(machine_id).is_some_and(AgentSession::is_open)
    }

    pub async fn online_machines(&self) -> HashSet<String> {
        let map = self.sessions.read().await;
        map.iter()
            .filter(|(_, s)| s.is_open())
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// Every open session and what it was last given.
    pub async fn connected(&self) -> Vec<ConnectedSession> {
        let map = self.sessions.read().await;
        map.iter()
            .filter(|(_, s)| s.is_open())
            .map(|(machine_id, s)| {
                let outbox = s.outbox.lock();
                ConnectedSession {
                    machine_id: machine_id.clone(),
                    session_id: s.session_id,
                    sent: outbox.sent.clone(),
                    allow_rules: outbox.allow_rules,
                }
            })
            .collect()
    }

    /// Records that the agent of this session takes `allow` routing rules.
    pub async fn set_allow_rules(&self, machine_id: &str, session_id: u64) {
        if let Some(outbox) = self.outbox(machine_id, session_id).await {
            outbox.lock().allow_rules = true;
        }
    }

    /// Whether the connected agent takes `allow` routing rules; `None` while offline.
    pub async fn takes_allow_rules(&self, machine_id: &str) -> Option<bool> {
        let map = self.sessions.read().await;
        let session = map.get(machine_id).filter(|s| s.is_open())?;
        Some(session.outbox.lock().allow_rules)
    }

    /// The outbox of exactly this session, never of a newer one that replaced it.
    async fn outbox(&self, machine_id: &str, session_id: u64) -> Option<Arc<Outbox>> {
        let map = self.sessions.read().await;
        map.get(machine_id)
            .filter(|s| s.session_id == session_id && s.is_open())
            .map(|s| s.outbox.clone())
    }

    /// Hands a state change to a session. It replaces whatever older state is still unsent.
    pub async fn deliver(&self, machine_id: &str, session_id: u64, delivery: Delivery) -> bool {
        let Some(outbox) = self.outbox(machine_id, session_id).await else {
            return false;
        };
        outbox.put(|state| {
            if delivery.full.is_some() {
                state.full = delivery.full;
                state.users.clear();
            }
            state.users.extend(delivery.users);
            state.sent = Some(Arc::new(delivery.sent));
        });
        true
    }

    /// Confirms a metrics batch to the session that sent it.
    pub async fn ack(&self, machine_id: &str, session_id: u64, batch_id: u64) -> bool {
        let Some(outbox) = self.outbox(machine_id, session_id).await else {
            return false;
        };
        outbox.put(|state| state.acks.push_back(batch_id));
        true
    }

    /// Asks the machine's agent for a report right away.
    pub async fn force_report(&self, machine_id: &str) -> bool {
        self.put(machine_id, |state| state.force_report = true)
            .await
    }

    /// Asks the machine to upgrade to `version`; `id` names the request.
    pub async fn upgrade(&self, machine_id: &str, id: &str, version: &str) -> bool {
        let request = (id.to_string(), version.to_string());
        self.put(machine_id, |state| state.upgrade = Some(request))
            .await
    }

    /// Changes the outbox of the machine's session, if it has one.
    async fn put(&self, machine_id: &str, change: impl FnOnce(&mut OutboxState)) -> bool {
        let session = self.sessions.read().await.get(machine_id).cloned();
        let Some(session) = session.filter(AgentSession::is_open) else {
            return false;
        };
        session.outbox.put(change);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn users(name: &str) -> Vec<Value> {
        vec![Value::from(name)]
    }

    #[tokio::test]
    async fn unsent_state_is_replaced_by_newer_state() {
        let hub = AgentHub::default();
        let (sid, mut outbox, _shutdown) = hub.register("m".into()).await;
        let deliver = |full: Option<u64>, lists: Vec<(u64, Vec<Value>)>| {
            hub.deliver(
                "m",
                sid,
                Delivery {
                    full: full.map(|revision| PanelMessage::SyncNodes {
                        revision,
                        routing: None,
                        nodes: vec![],
                    }),
                    users: lists,
                    sent: SentState::default(),
                },
            )
        };
        for i in 0..1000 {
            assert!(deliver(None, vec![(1, users(&i.to_string())), (2, users("x"))]).await);
        }
        assert!(deliver(Some(7), vec![]).await);
        assert!(deliver(None, vec![(1, users("last"))]).await);
        assert!(hub.ack("m", sid, 5).await);

        // The ACK first, then one full state, then only the list that is newer than it.
        assert!(matches!(
            outbox.next().await,
            PanelMessage::Ack { batch_id: 5 }
        ));
        assert!(matches!(
            outbox.next().await,
            PanelMessage::SyncNodes { revision: 7, .. }
        ));
        match outbox.next().await {
            PanelMessage::UpdateUsers { node_id: 1, users } => assert_eq!(users, ["last"]),
            other => panic!("{other:?}"),
        }
        assert!(outbox.outbox.pop().is_none());
    }

    #[tokio::test]
    async fn a_replaced_session_gets_nothing_more() {
        let hub = AgentHub::default();
        let (old, _old_outbox, old_shutdown) = hub.register("m".into()).await;
        let (new, _new_outbox, new_shutdown) = hub.register("m".into()).await;
        assert!(*old_shutdown.borrow());
        assert!(!hub.ack("m", old, 1).await);
        assert!(hub.ack("m", new, 1).await);
        // Its tasks ended without cleaning up (a panic): no longer online.
        drop(new_shutdown);
        assert!(!hub.is_online("m").await);
        assert!(hub.connected().await.is_empty());
    }
}
