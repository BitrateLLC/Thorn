//! Collects changes and delivers the difference to each connected agent.

use super::desired::{DesiredState, Fleet};
use crate::AppState;
use crate::modules::subscriptions::forward;
use crate::shared::agent_hub::{ConnectedSession, Delivery, SentState};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::PanelMessage;
use crate::shared::rose_schema::is_allow_rule;
use crate::shared::sync_queue::PendingSync;
use serde_json::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

/// Changes made together (saving a route also touches its relay and plans) go out as one.
const DEBOUNCE: Duration = Duration::from_millis(100);
/// Pause between two rounds, so a stream of changes cannot keep every agent busy.
const COOLDOWN: Duration = Duration::from_millis(500);
const RETRY_DELAY: Duration = Duration::from_secs(5);

/// Starts the worker; later calls for the same state do nothing.
pub fn spawn_worker(state: &AppState) {
    if !state.sync.claim_worker() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        loop {
            state.sync.wait().await;
            tokio::time::sleep(DEBOUNCE).await;
            let pause = match deliver_pending(&state).await {
                Ok(()) => COOLDOWN,
                Err(err) => {
                    tracing::error!(event = "delivery.failed", error = %err, "could not work out what agents need; trying again");
                    RETRY_DELAY
                }
            };
            tokio::time::sleep(pause).await;
        }
    });
}

/// Delivers what is pending now. On an error the changes stay pending.
pub async fn deliver_pending(state: &AppState) -> AppResult<()> {
    let _one_at_a_time = state.sync.delivering().await;
    let pending = state.sync.take();
    if pending.is_empty() {
        return Ok(());
    }
    let sessions = state.hub.connected().await;
    let worker_state = state.clone();
    let planned = tokio::task::spawn_blocking(move || {
        let result = plan(&worker_state, &pending, sessions);
        (pending, result)
    })
    .await;
    let (pending, deliveries) = match planned {
        Ok((pending, Ok(deliveries))) => (pending, deliveries),
        Ok((pending, Err(err))) => {
            state.sync.restore(pending);
            return Err(err);
        }
        // It panicked on this data and would again: keep the worker alive for the next change.
        Err(err) => {
            return Err(AppError::internal(format!(
                "delivery planning failed: {err}"
            )));
        }
    };
    for (session, delivery) in deliveries {
        let machine_id = session.machine_id;
        let full = delivery.full.is_some();
        let revision = delivery.sent.revision;
        let nodes = if full {
            delivery.sent.users.len()
        } else {
            delivery.users.len()
        };
        if !state
            .hub
            .deliver(&machine_id, session.session_id, delivery)
            .await
        {
            // Gone or replaced meanwhile; a new session asks for its state itself.
            continue;
        }
        let reason = pending.reason_for(&machine_id);
        tracing::info!(
            event = "machine.sync_dispatched",
            machine_id = %machine_id,
            revision,
            full,
            nodes,
            reason = %reason,
            "sent new state to agent"
        );
        if full {
            state.logs.append(
                &machine_id,
                "sync_nodes",
                Some(revision),
                format!("{reason}: {nodes} enabled node(s), pushed to live agent"),
            );
        } else {
            state.logs.append(
                &machine_id,
                "update_users",
                None,
                format!("users of {nodes} node(s) updated ({reason})"),
            );
        }
    }
    Ok(())
}

fn plan(
    state: &AppState,
    pending: &PendingSync,
    sessions: Vec<ConnectedSession>,
) -> AppResult<Vec<(ConnectedSession, Delivery)>> {
    // Relay listeners follow their landings. When one was behind, its machine needs an update
    // even if all that was asked for is one machine's state.
    let relays_changed = forward::reconcile(state).unwrap_or_else(|err| {
        tracing::error!(error = %err, "could not bring relay listeners in line with their landings");
        true
    });
    let compare_all = pending.changed || relays_changed;
    let fleet = Fleet::load(state)?;
    let mut out = Vec::new();
    for session in sessions {
        let resend = pending.resend.contains_key(&session.machine_id);
        // Before its first state an agent has not said hello, and gets everything when it does.
        if !resend && !(compare_all && session.sent.is_some()) {
            continue;
        }
        let Some(mut desired) = fleet.desired(&session.machine_id) else {
            continue;
        };
        // An older agent would refuse the whole state because of such a rule.
        if !session.allow_rules
            && let Some(rules) = desired.routing.get_mut("rules")
            && let Some(rules) = rules.as_array_mut()
        {
            rules.retain(|rule| !is_allow_rule(rule));
        }
        let (structure, users) = fingerprints(&desired);
        if let Some(sent) = &session.sent
            && sent.structure != structure
            && sent.revision == desired.revision
        {
            // Changed through another machine (a relay in front of it moved): the panel must
            // see this state as a new revision that the agent has yet to apply.
            state.machines.bump_revision(&session.machine_id)?;
            desired.revision = state
                .machines
                .require(&session.machine_id)?
                .desired_revision;
        }
        if let Some(delivery) =
            difference(session.sent.as_deref(), desired, structure, users, resend)
        {
            out.push((session, delivery));
        }
    }
    Ok(out)
}

/// What a session still needs, or `None` when it already has this state.
fn difference(
    sent: Option<&SentState>,
    desired: DesiredState,
    structure: u64,
    users: HashMap<u64, u64>,
    resend: bool,
) -> Option<Delivery> {
    let unchanged = sent
        .filter(|s| !resend && s.revision == desired.revision && s.structure == structure)
        .map(|s| &s.users);
    let next = SentState {
        revision: desired.revision,
        structure,
        users,
    };
    let Some(sent_users) = unchanged else {
        return Some(Delivery {
            full: Some(PanelMessage::SyncNodes {
                revision: desired.revision,
                routing: Some(desired.routing),
                nodes: desired.nodes,
            }),
            users: Vec::new(),
            sent: next,
        });
    };
    let changed: Vec<(u64, Vec<Value>)> = desired
        .nodes
        .into_iter()
        .filter_map(|mut node| {
            let id = node["node_id"].as_u64()?;
            (sent_users.get(&id) != next.users.get(&id)).then(|| match node["users"].take() {
                Value::Array(list) => (id, list),
                _ => (id, Vec::new()),
            })
        })
        .collect();
    (!changed.is_empty()).then_some(Delivery {
        full: None,
        users: changed,
        sent: next,
    })
}

fn fingerprints(desired: &DesiredState) -> (u64, HashMap<u64, u64>) {
    let mut structure = DefaultHasher::new();
    desired.routing.to_string().hash(&mut structure);
    let mut users = HashMap::new();
    for node in &desired.nodes {
        for (key, value) in node.as_object().into_iter().flatten() {
            if key == "users" {
                let mut list = DefaultHasher::new();
                value.to_string().hash(&mut list);
                users.insert(node["node_id"].as_u64().unwrap_or(0), list.finish());
            } else {
                (key, value.to_string()).hash(&mut structure);
            }
        }
    }
    (structure.finish(), users)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state(revision: u64, port: u16, users: [&str; 2]) -> DesiredState {
        DesiredState {
            revision,
            routing: json!({ "rules": [] }),
            nodes: vec![
                json!({ "node_id": 1, "port": port, "users": [users[0]] }),
                json!({ "node_id": 2, "port": 2, "users": [users[1]] }),
            ],
        }
    }

    fn diff(sent: Option<&SentState>, desired: DesiredState, resend: bool) -> Option<Delivery> {
        let (structure, users) = fingerprints(&desired);
        difference(sent, desired, structure, users, resend)
    }

    #[test]
    fn only_the_difference_is_sent() {
        let first = diff(None, state(1, 1, ["a", "b"]), false).unwrap();
        assert!(first.full.is_some());
        let sent = first.sent;

        assert!(diff(Some(&sent), state(1, 1, ["a", "b"]), false).is_none());
        assert!(
            diff(Some(&sent), state(1, 1, ["a", "b"]), true)
                .unwrap()
                .full
                .is_some()
        );

        let one_list = diff(Some(&sent), state(1, 1, ["a", "c"]), false).unwrap();
        assert!(one_list.full.is_none());
        assert_eq!(one_list.users, [(2, vec![json!("c")])]);

        // A new port, or a new revision the agent has to confirm, takes the whole state.
        for next in [state(1, 9, ["a", "b"]), state(2, 1, ["a", "b"])] {
            let full = diff(Some(&sent), next, false).unwrap();
            assert!(full.full.is_some() && full.users.is_empty());
        }
    }
}
