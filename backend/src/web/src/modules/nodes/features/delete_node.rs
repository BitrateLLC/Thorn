use crate::AppState;
use crate::modules::delivery;
use crate::modules::nodes::contracts::DeleteNodeResponse;
use crate::modules::subscriptions::forward;
use crate::shared::errors::AppResult;

pub async fn delete_node(state: &AppState, id: u64) -> AppResult<DeleteNodeResponse> {
    let existing = state.nodes.require(id)?;
    forward::ensure_not_managed(state, existing.id)?;
    let _rev = state
        .nodes
        .delete_and_bump_revision(id, &existing.machine_id)?;
    if let Err(err) = state.subscriptions.cleanup_deleted_node(id as i64) {
        tracing::warn!(node_id = id, error = %err, "could not remove the deleted node from its routes");
    }
    let dispatch = delivery::machine_state_changed(
        state,
        &existing.machine_id,
        &format!("node #{id} deleted"),
    )
    .await?;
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
