use crate::AppState;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::modules::nodes::contracts::{
    CreateNodeReq, DeleteNodeResponse, NodeMutationResponse, NodeView, UpdateNodeReq,
    UpdateNodeUsersReq,
};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::{is_integrated_quic_protocol, is_supported_protocol};
use serde_json::Value;

pub async fn list_nodes(state: &AppState, machine_id: Option<&str>) -> AppResult<Vec<NodeView>> {
    let rows = state.nodes.list(machine_id)?;
    let online = state.hub.online_machines().await;
    Ok(rows
        .into_iter()
        .map(|row| {
            let is_online = online.contains(&row.machine_id);
            let mut v = NodeView::from(row);
            if !v.enabled {
                v.runtime_status = "disabled".to_string();
                v.active_conns = 0;
            } else if !is_online && v.runtime_status == "running" {
                v.runtime_status = "offline".to_string();
                v.active_conns = 0;
            }
            v
        })
        .collect())
}

pub fn get_node(state: &AppState, id: u64) -> AppResult<NodeView> {
    Ok(NodeView::from(state.nodes.require(id)?))
}

pub async fn create_node(state: &AppState, req: CreateNodeReq) -> AppResult<NodeMutationResponse> {
    let machine_id = req.machine_id.trim().to_string();
    let _ = state.machines.require(&machine_id)?;

    let protocol = req.protocol.trim().to_ascii_lowercase();
    let listen = normalize_listen(&req.listen);
    validate_node_fields(&req.name, &protocol, req.port, &req.config, &req.users)?;

    let tag = req
        .tag
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| format!("{}-{}", protocol, req.port));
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
        dispatch_sync_nodes(state, &machine_id, &format!("node '{}' created", row.tag)).await?;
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
        node: NodeView::from(row),
        dispatch,
    })
}

pub async fn update_node(
    state: &AppState,
    id: u64,
    req: UpdateNodeReq,
) -> AppResult<NodeMutationResponse> {
    let existing = state.nodes.require(id)?;
    let protocol = req.protocol.trim().to_ascii_lowercase();
    let listen = normalize_listen(&req.listen);
    let tag = req.tag.trim().to_string();
    if tag.is_empty() {
        return Err(AppError::bad_request("node tag must not be empty"));
    }
    validate_node_fields(&req.name, &protocol, req.port, &req.config, &req.users)?;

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
    Ok(NodeMutationResponse {
        node: NodeView::from(row),
        dispatch,
    })
}

pub async fn toggle_node(
    state: &AppState,
    id: u64,
    enabled: Option<bool>,
) -> AppResult<NodeMutationResponse> {
    let existing = state.nodes.require(id)?;
    let next_enabled = enabled.unwrap_or(!existing.enabled);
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
    Ok(NodeMutationResponse {
        node: NodeView::from(row),
        dispatch,
    })
}

pub async fn update_node_users(
    state: &AppState,
    id: u64,
    req: UpdateNodeUsersReq,
) -> AppResult<NodeMutationResponse> {
    let existing = state.nodes.require(id)?;
    for (i, u) in req.users.iter().enumerate() {
        if !u.is_object() {
            return Err(AppError::bad_request(format!(
                "users[{i}] must be a JSON object"
            )));
        }
    }
    let user_count = req.users.len();
    let users_json =
        serde_json::to_string(&req.users).map_err(|e| AppError::bad_request(e.to_string()))?;

    let (row, _rev) =
        state
            .nodes
            .update_users_and_bump_revision(id, &existing.machine_id, &users_json)?;
    let dispatch = dispatch_sync_nodes(
        state,
        &existing.machine_id,
        &format!("node '{}' users updated ({user_count} user(s))", row.tag),
    )
    .await?;
    Ok(NodeMutationResponse {
        node: NodeView::from(row),
        dispatch,
    })
}

pub async fn delete_node(state: &AppState, id: u64) -> AppResult<DeleteNodeResponse> {
    let existing = state.nodes.require(id)?;
    let _rev = state
        .nodes
        .delete_and_bump_revision(id, &existing.machine_id)?;
    let dispatch =
        dispatch_sync_nodes(state, &existing.machine_id, &format!("node #{id} deleted")).await?;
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

fn normalize_listen(listen: &str) -> String {
    let t = listen.trim();
    if t.is_empty() {
        "0.0.0.0".to_string()
    } else {
        t.to_string()
    }
}

fn validate_node_fields(
    name: &str,
    protocol: &str,
    port: u16,
    config: &Value,
    users: &[Value],
) -> AppResult<()> {
    if name.trim().is_empty() {
        return Err(AppError::bad_request("node name must not be empty"));
    }
    if !is_supported_protocol(protocol) {
        return Err(AppError::bad_request(format!(
            "unsupported Rose protocol '{protocol}'"
        )));
    }
    if port == 0 {
        return Err(AppError::bad_request("port must be between 1 and 65535"));
    }
    let obj = config
        .as_object()
        .ok_or_else(|| AppError::bad_request("config must be a JSON object"))?;
    let has_tls = obj.get("tls").is_some_and(|v| !v.is_null());
    let has_reality = obj.get("reality").is_some_and(|v| !v.is_null());
    if has_tls && has_reality {
        return Err(AppError::bad_request(
            "cannot enable both 'tls' and 'reality' on the same node",
        ));
    }
    if is_integrated_quic_protocol(protocol) && obj.get("transport").is_some_and(|v| !v.is_null()) {
        return Err(AppError::bad_request(format!(
            "protocol '{protocol}' uses built-in QUIC transport and does not accept 'transport'"
        )));
    }
    for (i, u) in users.iter().enumerate() {
        if !u.is_object() {
            return Err(AppError::bad_request(format!(
                "users[{i}] must be a JSON object"
            )));
        }
    }
    Ok(())
}
