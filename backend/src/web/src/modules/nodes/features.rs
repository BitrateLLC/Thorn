use crate::AppState;
use crate::modules::machines::contracts::DispatchResult;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::modules::nodes::contracts::{
    CreateNodeReq, DeleteNodeResponse, NodeMutationResponse, NodeView, UpdateNodeReq,
    UpdateNodeUsersReq,
};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::{is_integrated_quic_protocol, is_supported_protocol};
use serde_json::Value;
use thorn_data::entities::NodeEntity;

fn project_node_view(row: NodeEntity, is_online: bool) -> NodeView {
    let mut v = NodeView::from(row);
    if !v.enabled {
        v.runtime_status = "disabled".to_string();
        v.active_conns = 0;
        v.online_users.clear();
    } else if !is_online && v.runtime_status == "running" {
        v.runtime_status = "offline".to_string();
        v.active_conns = 0;
        v.online_users.clear();
    }
    v
}

pub async fn list_nodes(state: &AppState, machine_id: Option<&str>) -> AppResult<Vec<NodeView>> {
    let rows = state.nodes.list(machine_id)?;
    let online = state.hub.online_machines().await;
    Ok(rows
        .into_iter()
        .map(|row| {
            let is_online = online.contains(&row.machine_id);
            project_node_view(row, is_online)
        })
        .collect())
}

pub async fn get_node(state: &AppState, id: u64) -> AppResult<NodeView> {
    let row = state.nodes.require(id)?;
    let is_online = state.hub.is_online(&row.machine_id).await;
    Ok(project_node_view(row, is_online))
}

pub async fn create_node(state: &AppState, req: CreateNodeReq) -> AppResult<NodeMutationResponse> {
    let machine_id = req.machine_id.trim().to_string();
    let _ = state.machines.require(&machine_id)?;

    let protocol = req.protocol.trim().to_ascii_lowercase();
    let listen = normalize_listen(&req.listen);
    validate_node_fields(&req.name, &protocol, req.port, &req.config, &req.users)?;
    if req.enabled {
        check_listen_conflict(state, &machine_id, None, &protocol, &req.config, &listen, req.port)?;
    }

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
    let is_online = state.hub.is_online(&existing.machine_id).await;
    Ok(NodeMutationResponse {
        node: project_node_view(row, is_online),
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
    let is_online = state.hub.is_online(&existing.machine_id).await;
    Ok(NodeMutationResponse {
        node: project_node_view(row, is_online),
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
    let is_online = state.hub.is_online(&existing.machine_id).await;
    Ok(NodeMutationResponse {
        node: project_node_view(row, is_online),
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

fn transport_layers(protocol: &str, config: &Value) -> (bool, bool) {
    // Returns (uses_tcp, uses_udp)
    if is_integrated_quic_protocol(protocol) {
        return (false, true);
    }
    let tr_type = config
        .get("transport")
        .and_then(|t| t.get("type"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".to_string());
    if matches!(tr_type.as_str(), "quic" | "mkcp") {
        return (false, true);
    }
    let udp_also = matches!(protocol, "shadowsocks" | "dokodemo")
        && config
            .get("udp")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    (true, udp_also)
}

fn listen_addrs_overlap(a: &str, b: &str) -> bool {
    let na = a.trim().trim_matches(|c| c == '[' || c == ']');
    let nb = b.trim().trim_matches(|c| c == '[' || c == ']');
    if na.eq_ignore_ascii_case(nb) {
        return true;
    }
    let is_wild = |s: &str| matches!(s, "0.0.0.0" | "::" | "");
    is_wild(na) || is_wild(nb)
}

fn check_listen_conflict(
    state: &AppState,
    machine_id: &str,
    exclude_id: Option<u64>,
    protocol: &str,
    config: &Value,
    listen: &str,
    port: u16,
) -> AppResult<()> {
    let (new_tcp, new_udp) = transport_layers(protocol, config);
    let peers = state.nodes.list(Some(machine_id))?;
    for peer in peers {
        if !peer.enabled || exclude_id == Some(peer.id as u64) || peer.port != port {
            continue;
        }
        if !listen_addrs_overlap(&peer.listen, listen) {
            continue;
        }
        let peer_cfg: Value = serde_json::from_str(&peer.config_json)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        let (peer_tcp, peer_udp) = transport_layers(&peer.protocol, &peer_cfg);
        if (new_tcp && peer_tcp) || (new_udp && peer_udp) {
            return Err(AppError::conflict(format!(
                "listen conflict on {listen}:{port} with enabled node '{}' (#{}, {}:{})",
                peer.tag, peer.id, peer.listen, peer.port
            )));
        }
    }
    Ok(())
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

    if let Some(tr_val) = obj.get("transport").filter(|v| !v.is_null()) {
        if is_integrated_quic_protocol(protocol) {
            return Err(AppError::bad_request(format!(
                "protocol '{protocol}' uses built-in QUIC transport and does not accept 'transport'"
            )));
        }
        let tr_obj = tr_val
            .as_object()
            .ok_or_else(|| AppError::bad_request("config.transport must be a JSON object"))?;
        if let Some(ty) = tr_obj.get("type") {
            if !ty.is_string() {
                return Err(AppError::bad_request(
                    "config.transport.type must be a string",
                ));
            }
        }
    }

    let has_tls = obj.get("tls").is_some_and(|v| !v.is_null());
    let has_reality = obj.get("reality").is_some_and(|v| !v.is_null());
    if has_tls && has_reality {
        return Err(AppError::bad_request(
            "cannot enable both 'tls' and 'reality' on the same node",
        ));
    }
    if has_tls && !obj["tls"].is_object() {
        return Err(AppError::bad_request("config.tls must be a JSON object"));
    }
    if has_reality && !obj["reality"].is_object() {
        return Err(AppError::bad_request(
            "config.reality must be a JSON object",
        ));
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
