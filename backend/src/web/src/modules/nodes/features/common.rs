use crate::AppState;
use crate::modules::nodes::contracts::NodeView;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::{is_integrated_quic_protocol, is_supported_protocol};
use crate::shared::rose_schema;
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

/// Tags are unique per machine, and a node keeps its tag when its port changes, so
/// `protocol-port` may already be taken.
pub(super) fn unused_tag(
    state: &AppState,
    machine_id: &str,
    protocol: &str,
    port: u16,
) -> AppResult<String> {
    let nodes = state.nodes.list(Some(machine_id))?;
    let base = format!("{protocol}-{port}");
    let mut tag = base.clone();
    let mut n = 2;
    while nodes.iter().any(|node| node.tag == tag) {
        tag = format!("{base}-{n}");
        n += 1;
    }
    Ok(tag)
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

pub(crate) fn check_listen_conflict(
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
                peer.name, peer.id, peer.listen, peer.port
            )));
        }
    }
    Ok(())
}

/// Refuses a config that trusts any source for client addresses. Nodes saved that way before
/// this was checked (`before`) can still be edited; they work as they did.
pub(crate) fn check_client_ip_trust(config: &Value, before: Option<&str>) -> AppResult<()> {
    let was_open = before
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .is_some_and(|old| rose_schema::trusts_any_source(&old));
    if was_open || !rose_schema::trusts_any_source(config) {
        return Ok(());
    }
    Err(AppError::bad_request(
        "接受 PROXY protocol 或真实 IP 请求头时必须填写可信代理 trusted_proxies，否则客户端可以伪造来源 IP。确实要信任任何来源时，填 0.0.0.0/0 和 ::/0",
    ))
}

pub(crate) fn validate_node_fields(
    name: &str,
    protocol: &str,
    listen: &str,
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
    rose_schema::validate_node(protocol, listen, config, users).map_err(AppError::bad_request)
}
