use super::common::{check_listen_conflict, project_node_view};
use crate::AppState;
use crate::modules::machines::contracts::DispatchResult;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::modules::nodes::contracts::NodeMutationResponse;
use crate::modules::subscriptions::forward;
use crate::shared::errors::AppResult;
use serde_json::Value;

pub async fn toggle_node(
    state: &AppState,
    id: u64,
    enabled: Option<bool>,
) -> AppResult<NodeMutationResponse> {
    let existing = state.nodes.require(id)?;
    forward::ensure_not_managed(state, existing.id)?;
    let next_enabled = enabled.unwrap_or(!existing.enabled);

    // Idempotent no-op when already in the requested state: keep runtime_status & revision untouched.
    if next_enabled == existing.enabled {
        let machine = state.machines.require(&existing.machine_id)?;
        let enabled_count = state
            .nodes
            .list(Some(&existing.machine_id))?
            .into_iter()
            .filter(|n| n.enabled)
            .count();
        let is_online = state.hub.is_online(&existing.machine_id).await;
        return Ok(NodeMutationResponse {
            node: project_node_view(existing, is_online),
            dispatch: DispatchResult {
                machine_id: machine.machine_id,
                revision: machine.desired_revision,
                pushed: false,
                node_count: enabled_count,
            },
        });
    }

    if next_enabled {
        let cfg: Value = serde_json::from_str(&existing.config_json)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        check_listen_conflict(
            state,
            &existing.machine_id,
            Some(id),
            &existing.protocol,
            &cfg,
            &existing.listen,
            existing.port,
        )?;
    }

    let (row, _rev) =
        state
            .nodes
            .toggle_and_bump_revision(id, &existing.machine_id, next_enabled)?;
    let label = if row.enabled { "enabled" } else { "disabled" };
    let dispatch = dispatch_sync_nodes(
        state,
        &existing.machine_id,
        &format!("node '{}' {label}", row.tag),
    )
    .await?;
    let _ = forward::reconcile(state, "landing node toggled").await;
    let is_online = state.hub.is_online(&existing.machine_id).await;
    Ok(NodeMutationResponse {
        node: project_node_view(row, is_online),
        dispatch,
    })
}
