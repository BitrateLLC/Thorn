use crate::AppState;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::modules::nodes::contracts::DeleteNodeResponse;
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn delete_node(state: &AppState, id: u64) -> AppResult<DeleteNodeResponse> {
    let existing = state.nodes.require(id)?;
    forward::ensure_not_managed(state, existing.id)?;
    let _rev = state
        .nodes
        .delete_and_bump_revision(id, &existing.machine_id)?;
    if state
        .subscriptions
        .cleanup_deleted_node(id as i64)
        .unwrap_or(0)
        > 0
    {
        let _ = sync_online_node_users(state, None, "node deleted cleanup").await;
    }
    let dispatch =
        dispatch_sync_nodes(state, &existing.machine_id, &format!("node #{id} deleted")).await?;
    let _ = forward::reconcile(state, "landing node deleted").await;
    tracing::info!(
        event = "node.deleted",
        node_id = id,
        machine_id = %existing.machine_id,
        tag = %existing.tag,
        revision = dispatch.revision,
        pushed = dispatch.pushed,
        "deleted node"
    );
    Ok(DeleteNodeResponse {
        deleted: true,
        dispatch,
    })
}
