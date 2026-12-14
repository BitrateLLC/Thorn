use super::common::{
    check_listen_conflict, normalize_listen, project_node_view, validate_node_fields,
};
use crate::AppState;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::modules::nodes::contracts::{NodeMutationResponse, UpdateNodeReq};
use crate::modules::subscriptions::forward;
use crate::shared::errors::{AppError, AppResult};

pub async fn update_node(
    state: &AppState,
    id: u64,
    req: UpdateNodeReq,
) -> AppResult<NodeMutationResponse> {
    let existing = state.nodes.require(id)?;
    forward::ensure_not_managed(state, existing.id)?;
    let protocol = req.protocol.trim().to_ascii_lowercase();
    let listen = normalize_listen(&req.listen);
    let tag = req.tag.trim().to_string();
    if tag.is_empty() {
        return Err(AppError::bad_request("node tag must not be empty"));
    }
    validate_node_fields(
        &req.name,
        &protocol,
        &listen,
        req.port,
        &req.config,
        &req.users,
    )?;
    if req.enabled {
        check_listen_conflict(
            state,
            &existing.machine_id,
            Some(id),
            &protocol,
            &req.config,
            &listen,
            req.port,
        )?;
    }

    let config_json =
        serde_json::to_string(&req.config).map_err(|e| AppError::bad_request(e.to_string()))?;
    let users_json =
        serde_json::to_string(&req.users).map_err(|e| AppError::bad_request(e.to_string()))?;

    let (row, _rev) = state.nodes.update_and_bump_revision(
        id,
        &existing.machine_id,
        req.name.trim(),
        &tag,
        &protocol,
        &listen,
        req.port,
        req.enabled,
        &config_json,
        &users_json,
    )?;

    let dispatch = dispatch_sync_nodes(
        state,
        &existing.machine_id,
        &format!("node '{}' updated", row.tag),
    )
    .await?;
    let _ = forward::reconcile(state, "landing node updated").await;
    let is_online = state.hub.is_online(&existing.machine_id).await;
    Ok(NodeMutationResponse {
        node: project_node_view(row, is_online),
        dispatch,
    })
}
