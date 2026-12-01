use crate::AppState;
use crate::modules::nodes::contracts::NodeView;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::{is_integrated_quic_protocol, is_supported_protocol};
use serde_json::Value;
use thorn_data::entities::NodeEntity;

pub(super) fn project_node_view(row: NodeEntity, is_online: bool) -> NodeView {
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

pub(super) fn normalize_listen(listen: &str) -> String {
    let t = listen.trim();
    if t.is_empty() {
        "0.0.0.0".to_string()
    } else {
        t.to_string()
    }
}

fn transport_layers(protocol: &str, config: &Value) -> (bool, bool) {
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
        && config.get("udp").and_then(Value::as_bool).unwrap_or(false);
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

pub(super) fn check_listen_conflict(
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

pub(super) fn validate_node_fields(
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
