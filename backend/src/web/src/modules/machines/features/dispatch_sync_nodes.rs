use crate::AppState;
use crate::modules::machines::contracts::DispatchResult;
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::SubscriptionProjection;
use crate::shared::errors::AppResult;
use crate::shared::rose_protocol::{PanelMessage, build_node_spec_json};
use serde_json::Value;
use std::collections::HashMap;

pub fn build_desired_state(
    state: &AppState,
    machine_id: &str,
) -> AppResult<(u64, Option<Value>, Vec<Value>)> {
    let machine = state.machines.require(machine_id)?;
    // Always emit an explicit empty rule object when routing is cleared so Rose Agent
    // replaces any previously applied routing rules instead of retaining stale ones.
    let routing = Some(
        machine
            .routing_json
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .unwrap_or_else(|| serde_json::json!({ "rules": [] })),
    );
    let rows = state.nodes.list(Some(machine_id))?;
    let projection = SubscriptionProjection::build(state)?;
    let relay_trust = {
        let nodes: HashMap<_, _> = state
            .nodes
            .list(None)?
            .into_iter()
            .map(|n| (n.id, n))
            .collect();
        let machines: HashMap<_, _> = state
            .machines
            .list()?
            .into_iter()
            .map(|m| (m.machine_id.clone(), m))
            .collect();
        forward::landing_trust(&state.subscriptions.list_endpoints()?, &nodes, &machines)
    };
    let mut specs = Vec::new();
    for row in rows {
        if !row.enabled {
            continue;
        }
        let config: Value = serde_json::from_str(&row.config_json)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        // Mode-A coexistence: merge static manual node users with active projected subscription users.
        let users = projection.merged_users_for_node(&row, &config);
        // Users are projected from the stored config first: relay headers never change them.
        let mut config = config;
        if let Some(trusted) = relay_trust.get(&row.id) {
            forward::accept_relay_headers(&mut config, trusted);
        }
        specs.push(build_node_spec_json(
            row.id as u64,
            &row.tag,
            &row.protocol,
            &row.listen,
            row.port,
            &config,
            &users,
        ));
    }
    Ok((machine.desired_revision, routing, specs))
}

pub async fn dispatch_sync_nodes(
    state: &AppState,
    machine_id: &str,
    reason: &str,
) -> AppResult<DispatchResult> {
    let (revision, routing, nodes) = build_desired_state(state, machine_id)?;
    let node_count = nodes.len();
    let pushed = state
        .hub
        .send(
            machine_id,
            PanelMessage::SyncNodes {
                revision,
                routing,
                nodes,
            },
        )
        .await;
    state.logs.append(
        machine_id,
        "sync_nodes",
        Some(revision),
        format!(
            "{reason}: {node_count} enabled node(s), {}",
            if pushed {
                "pushed to live agent"
            } else {
                "queued (agent offline)"
            }
        ),
    );
    tracing::info!(
        event = "machine.sync_dispatched",
        machine_id = %machine_id,
        revision,
        node_count,
        pushed,
        reason = %reason,
        "dispatched sync_nodes state"
    );
    Ok(DispatchResult {
        machine_id: machine_id.to_string(),
        revision,
        pushed,
        node_count,
    })
}
