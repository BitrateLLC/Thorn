use super::common::{
    check_client_ip_trust, check_listen_conflict, normalize_listen, project_node_view,
    validate_node_fields,
};
use crate::AppState;
use crate::modules::delivery;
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
    let tag = match req.tag.trim() {
        "" => existing.tag.clone(),
        tag => tag.to_string(),
    };
    validate_node_fields(
        &req.name,
        &protocol,
        &listen,
        req.port,
        &req.config,
        &req.users,
    )?;
    check_client_ip_trust(&req.config, Some(&existing.config_json))?;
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

    let dispatch = delivery::machine_state_changed(
        state,
        &existing.machine_id,
        &format!("node '{}' updated", row.tag),
    )
    .await?;
    let is_online = state.hub.is_online(&existing.machine_id).await;
    Ok(NodeMutationResponse {
        node: project_node_view(row, is_online),
        dispatch,
    })
}
