use super::common::{
    check_client_ip_trust, check_listen_conflict, normalize_listen, project_node_view, unused_tag,
    validate_node_fields,
};
use crate::AppState;
use crate::modules::delivery;
use crate::modules::nodes::contracts::{CreateNodeReq, NodeMutationResponse};
use crate::shared::errors::{AppError, AppResult};

pub async fn create_node(state: &AppState, req: CreateNodeReq) -> AppResult<NodeMutationResponse> {
    let machine_id = req.machine_id.trim().to_string();
    let _ = state.machines.require(&machine_id)?;

    let protocol = req.protocol.trim().to_ascii_lowercase();
    let listen = normalize_listen(&req.listen);
    validate_node_fields(
        &req.name,
        &protocol,
        &listen,
        req.port,
        &req.config,
        &req.users,
    )?;
    check_client_ip_trust(&req.config, None)?;
    if req.enabled {
        check_listen_conflict(
            state,
            &machine_id,
            None,
            &protocol,
            &req.config,
            &listen,
            req.port,
        )?;
    }

    let tag = match req.tag.as_deref().map(str::trim) {
        Some(tag) if !tag.is_empty() => tag.to_string(),
        _ => unused_tag(state, &machine_id, &protocol, req.port)?,
    };
    let config_json =
        serde_json::to_string(&req.config).map_err(|e| AppError::bad_request(e.to_string()))?;
    let users_json =
        serde_json::to_string(&req.users).map_err(|e| AppError::bad_request(e.to_string()))?;

    let (row, _rev) = state.nodes.insert_and_bump_revision(
        &machine_id,
        req.name.trim(),
        &tag,
        &protocol,
        &listen,
        req.port,
        req.enabled,
        &config_json,
        &users_json,
    )?;

    let dispatch =
        delivery::machine_state_changed(state, &machine_id, &format!("node '{}' created", row.tag))
            .await?;
    let is_online = state.hub.is_online(&machine_id).await;
    tracing::info!(
        event = "node.created",
        node_id = row.id,
        machine_id = %machine_id,
        tag = %row.tag,
        protocol = %row.protocol,
        port = row.port,
        enabled = row.enabled,
        revision = dispatch.revision,
        pushed = dispatch.pushed,
        "created node"
    );
    Ok(NodeMutationResponse {
        node: project_node_view(row, is_online),
        dispatch,
    })
}
