//! Layer-4 forward routes (中转). The entry machine runs no proxy node of its own: the panel
//! keeps a Dokodemo-door listener there (the route's `relay_node_id`) that forwards raw TCP, and
//! UDP when the landing needs it, to the landing node. Clients get the entry address and the
//! landing's credentials. When the landing can take it, the relay announces each client with a
//! PROXY protocol v2 header and the landing detects it (`detect_proxy_protocol`), trusting only
//! the entry machine's addresses, so device limits and online IPs still see real clients.

use crate::AppState;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::modules::nodes::features::{check_listen_conflict, validate_node_fields};
use crate::modules::subscriptions::projection::should_use_vless_vision;
use crate::modules::subscriptions::renderer::resolve_machine_host;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::is_integrated_quic_protocol;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};
use std::net::IpAddr;
use thorn_data::entities::{MachineEntity, NodeEntity, SubEndpointEntity};

pub const MODE: &str = "forward";
/// Where the automatic port search starts when the landing's own port is taken on the entry.
const AUTO_PORT_FROM: u16 = 20000;

fn node_config(node: &NodeEntity) -> Value {
    serde_json::from_str(&node.config_json).unwrap_or_else(|_| Value::Object(Map::new()))
}

fn transport_kind(config: &Value) -> String {
    config
        .get("transport")
        .and_then(|t| t.get("type"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".to_string())
}

/// Whether the landing listens on plain TCP where Rose can detect a PROXY header. Vision cannot
/// be combined with PROXY protocol, so a Vision landing keeps Vision and skips the real IP.
pub fn landing_takes_proxy_protocol(landing: &NodeEntity) -> bool {
    let config = node_config(landing);
    !is_integrated_quic_protocol(&landing.protocol)
        && landing.protocol != "dokodemo"
        && transport_kind(&config) == "tcp"
        && !(landing.protocol == "vless" && should_use_vless_vision(&config))
}

/// Whether clients reach the landing over UDP, so the relay must forward UDP as well.
pub fn landing_needs_udp(landing: &NodeEntity) -> bool {
    let config = node_config(landing);
    is_integrated_quic_protocol(&landing.protocol)
        || matches!(transport_kind(&config).as_str(), "quic" | "mkcp")
        || (landing.protocol == "shadowsocks"
            && config.get("udp").and_then(Value::as_bool).unwrap_or(false))
}

/// Addresses the entry machine may connect from: what the panel saw it connect from, what the
/// agent reported, and the configured public host when it is an IP.
pub fn entry_addresses(machine: &MachineEntity) -> Vec<String> {
    let remote = machine.remote_addr.as_deref().and_then(|a| {
        a.parse::<std::net::SocketAddr>()
            .map(|s| s.ip())
            .ok()
            .or_else(|| a.parse::<IpAddr>().ok())
    });
    let mut out = BTreeSet::new();
    let reported = [&machine.ipv4, &machine.ipv6, &machine.public_host]
        .into_iter()
        .filter_map(|v| v.as_deref()?.trim().parse::<IpAddr>().ok());
    for ip in remote.into_iter().chain(reported) {
        let ip = ip.to_canonical();
        if !ip.is_unspecified() && !ip.is_loopback() {
            out.insert(ip.to_string());
        }
    }
    out.into_iter().collect()
}

fn format_target(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// The Dokodemo-door config that forwards to the landing, or why there is none.
pub fn relay_config(
    landing: &NodeEntity,
    landing_machine: &MachineEntity,
    entry_machine: &MachineEntity,
    proxy_protocol: bool,
) -> Result<Value, String> {
    let host = resolve_machine_host(landing_machine).ok_or_else(|| {
        format!(
            "落地机器「{}」没有可用地址：Agent 从未上线，也没有填写客户端连接域名 / 公网 IP",
            landing_machine.name
        )
    })?;
    // The landing only trusts headers from known entry addresses; without any, sending one
    // would make it drop every forwarded connection.
    let announce = proxy_protocol
        && landing_takes_proxy_protocol(landing)
        && !entry_addresses(entry_machine).is_empty();
    Ok(json!({
        "target": format_target(&host, landing.port),
        "udp": landing_needs_udp(landing),
        "send_proxy_protocol": announce,
    }))
}

fn relay_name(ep_name: &str) -> String {
    let name: String = ep_name.chars().take(60).collect();
    format!("中转 · {name}")
}

fn relay_announces(relay: &NodeEntity) -> bool {
    node_config(relay)
        .get("send_proxy_protocol")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Source addresses an external entry's PROXY headers come from.
pub fn external_trusted_ips(ep: &SubEndpointEntity) -> Vec<String> {
    serde_json::from_str(&ep.relay_trusted_ips_json).unwrap_or_default()
}

/// Checks the external entry's source addresses (IP or CIDR) and drops blanks and repeats.
pub fn normalize_trusted_ips(list: &[String]) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for raw in list {
        let spec = raw.trim();
        if spec.is_empty() {
            continue;
        }
        let (ip, prefix) = match spec.split_once('/') {
            Some((ip, prefix)) => (ip.trim(), Some(prefix.trim())),
            None => (spec, None),
        };
        let ip: IpAddr = ip
            .parse()
            .map_err(|_| AppError::bad_request(format!("「{spec}」不是有效的 IP 或 CIDR")))?;
        let max = if ip.is_ipv4() { 32 } else { 128 };
        let spec = match prefix {
            None => ip.to_string(),
            Some(p) => match p.parse::<u8>() {
                Ok(p) if p <= max => format!("{ip}/{p}"),
                _ => {
                    return Err(AppError::bad_request(format!(
                        "「{spec}」不是有效的 IP 或 CIDR"
                    )));
                }
            },
        };
        if !out.contains(&spec) {
            out.push(spec);
        }
    }
    if out.len() > 32 {
        return Err(AppError::bad_request("入口来源 IP 最多填写 32 条"));
    }
    Ok(out)
}

/// For each landing node, the addresses whose PROXY headers it should accept: the entry
/// machines of enabled relays that announce clients, and the sources of external entries that
/// send headers.
pub fn landing_trust(
    endpoints: &[SubEndpointEntity],
    nodes_by_id: &HashMap<i64, NodeEntity>,
    machines_by_id: &HashMap<String, MachineEntity>,
) -> HashMap<i64, Vec<String>> {
    let mut out: HashMap<i64, BTreeSet<String>> = HashMap::new();
    for ep in endpoints.iter().filter(|e| e.mode == MODE) {
        if ep.relay_external {
            let landing = ep.node_id.and_then(|id| nodes_by_id.get(&id));
            if ep.enabled
                && ep.relay_proxy_protocol
                && let Some(landing) = landing
                && landing.enabled
                && landing_takes_proxy_protocol(landing)
            {
                out.entry(landing.id)
                    .or_default()
                    .extend(external_trusted_ips(ep));
            }
            continue;
        }
        let (Some(landing_id), Some(relay)) = (
            ep.node_id,
            ep.relay_node_id.and_then(|id| nodes_by_id.get(&id)),
        ) else {
            continue;
        };
        if !relay.enabled || !relay_announces(relay) {
            continue;
        }
        let Some(entry) = machines_by_id.get(&relay.machine_id) else {
            continue;
        };
        out.entry(landing_id)
            .or_default()
            .extend(entry_addresses(entry));
    }
    out.into_iter()
        .filter(|(_, ips)| !ips.is_empty())
        .map(|(id, ips)| (id, ips.into_iter().collect()))
        .collect()
}

/// Lets a landing node take PROXY headers from its relays while still serving direct clients.
pub fn accept_relay_headers(config: &mut Value, trusted: &[String]) {
    let Some(obj) = config.as_object_mut() else {
        return;
    };
    let transport = obj
        .entry("transport")
        .or_insert_with(|| json!({ "type": "tcp" }));
    if transport.is_null() {
        *transport = json!({ "type": "tcp" });
    }
    let Some(t) = transport.as_object_mut() else {
        return;
    };
    let requires = t
        .get("accept_proxy_protocol")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut list: Vec<String> = t
        .get("trusted_proxies")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    // A landing that already requires PROXY protocol (behind a load balancer) keeps doing so;
    // the relay only has to be trusted there when the list restricts who may send headers.
    if requires && list.is_empty() {
        return;
    }
    for ip in trusted {
        if !list.contains(ip) {
            list.push(ip.clone());
        }
    }
    if !requires {
        t.insert("detect_proxy_protocol".into(), Value::Bool(true));
    }
    t.insert("trusted_proxies".into(), json!(list));
}

/// The route that keeps `node_id` as its relay listener, if any.
pub fn managing_route(state: &AppState, node_id: i64) -> AppResult<Option<SubEndpointEntity>> {
    Ok(state
        .subscriptions
        .list_endpoints()?
        .into_iter()
        .find(|e| e.mode == MODE && e.relay_node_id == Some(node_id)))
}

/// Refuses direct edits of a relay listener: the route owns it.
pub fn ensure_not_managed(state: &AppState, node_id: i64) -> AppResult<()> {
    match managing_route(state, node_id)? {
        Some(ep) => Err(AppError::bad_request(format!(
            "该节点是线路「{}」的中转入口，由面板自动维护，请到线路管理中修改",
            ep.name
        ))),
        None => Ok(()),
    }
}

/// Picks the entry port: the requested one, else the current relay port, the landing's own
/// port, or the first free port from 20000.
pub fn choose_port(
    state: &AppState,
    entry_machine_id: &str,
    current: Option<&NodeEntity>,
    requested: Option<u16>,
    landing: &NodeEntity,
) -> AppResult<u16> {
    let probe = json!({ "udp": landing_needs_udp(landing) });
    let exclude = current
        .filter(|n| n.machine_id == entry_machine_id)
        .map(|n| n.id as u64);
    let free = |port: u16| {
        check_listen_conflict(
            state,
            entry_machine_id,
            exclude,
            "dokodemo",
            &probe,
            "0.0.0.0",
            port,
        )
    };
    if let Some(port) = requested {
        if port == 0 {
            return Err(AppError::bad_request("入口端口必须为 1~65535"));
        }
        free(port)?;
        return Ok(port);
    }
    let preferred = current
        .filter(|n| n.machine_id == entry_machine_id)
        .map(|n| n.port)
        .into_iter()
        .chain([landing.port]);
    preferred
        .chain(AUTO_PORT_FROM..=u16::MAX)
        .find(|&p| free(p).is_ok())
        .ok_or_else(|| AppError::conflict("入口机器上没有可用端口"))
}

/// What a forward route asks for on its entry machine.
pub struct RelayRequest<'a> {
    pub entry_machine_id: &'a str,
    pub port: u16,
    pub proxy_protocol: bool,
}

/// Creates, moves or updates the relay listener of a forward route and pushes the new state to
/// every machine it touches (old and new entry, old and new landing).
pub async fn apply(
    state: &AppState,
    ep: SubEndpointEntity,
    before: Option<&SubEndpointEntity>,
    req: RelayRequest<'_>,
) -> AppResult<SubEndpointEntity> {
    let landing_id = ep
        .node_id
        .ok_or_else(|| AppError::bad_request("中转线路必须选择 1 个落地节点"))?;
    let landing = state.nodes.require(landing_id as u64)?;
    let landing_machine = state.machines.require(&landing.machine_id)?;
    let entry_machine = state.machines.require(req.entry_machine_id)?;
    let config = relay_config(
        &landing,
        &landing_machine,
        &entry_machine,
        req.proxy_protocol,
    )
    .map_err(AppError::bad_request)?;
    let enabled = ep.enabled && landing.enabled;
    let name = relay_name(&ep.name);
    let tag = format!("relay-{}", ep.id);
    validate_node_fields(&name, "dokodemo", "0.0.0.0", req.port, &config, &[])?;
    let config_json = config.to_string();

    let mut touched: BTreeSet<String> = BTreeSet::new();
    touched.insert(entry_machine.machine_id.clone());
    touched.insert(landing.machine_id.clone());
    if let Some(prev) = before {
        touched.extend(landing_machine_of(state, prev.node_id));
    }

    let current = ep
        .relay_node_id
        .map(|id| state.nodes.get(id as u64))
        .transpose()?
        .flatten();
    let relay = match current {
        Some(node) if node.machine_id == entry_machine.machine_id => {
            let (row, _) = state.nodes.update_and_bump_revision(
                node.id as u64,
                &node.machine_id,
                &name,
                &tag,
                "dokodemo",
                "0.0.0.0",
                req.port,
                enabled,
                &config_json,
                "[]",
            )?;
            row
        }
        other => {
            if let Some(old) = other {
                state
                    .nodes
                    .delete_and_bump_revision(old.id as u64, &old.machine_id)?;
                touched.insert(old.machine_id);
            }
            let (row, _) = state.nodes.insert_and_bump_revision(
                &entry_machine.machine_id,
                &name,
                &tag,
                "dokodemo",
                "0.0.0.0",
                req.port,
                enabled,
                &config_json,
                "[]",
            )?;
            row
        }
    };
    let ep = state.subscriptions.set_endpoint_relay(
        ep.id,
        Some(relay.id),
        req.proxy_protocol,
        false,
        "[]",
    )?;
    push(state, touched, "forward route updated").await;
    Ok(ep)
}

/// Switches a forward route to an external entry: any relay listener it had goes away, and the
/// landing learns which sources may announce clients.
pub async fn apply_external(
    state: &AppState,
    ep: SubEndpointEntity,
    before: Option<&SubEndpointEntity>,
    proxy_protocol: bool,
    trusted_ips: &[String],
) -> AppResult<SubEndpointEntity> {
    let mut touched: BTreeSet<String> = landing_machine_of(state, ep.node_id).into_iter().collect();
    touched.extend(before.and_then(|b| landing_machine_of(state, b.node_id)));
    if let Some(relay) = ep
        .relay_node_id
        .map(|id| state.nodes.get(id as u64))
        .transpose()?
        .flatten()
    {
        state
            .nodes
            .delete_and_bump_revision(relay.id as u64, &relay.machine_id)?;
        touched.insert(relay.machine_id);
    }
    let trusted = serde_json::to_string(trusted_ips).unwrap_or_else(|_| "[]".into());
    let ep = state
        .subscriptions
        .set_endpoint_relay(ep.id, None, proxy_protocol, true, &trusted)?;
    push(state, touched, "forward route updated").await;
    Ok(ep)
}

/// Removes the relay listener of a route that is deleted or no longer a forward route, and stops
/// its landing from expecting relay headers.
pub async fn remove(state: &AppState, ep: &SubEndpointEntity, still_exists: bool) -> AppResult<()> {
    let mut touched: BTreeSet<String> = landing_machine_of(state, ep.node_id).into_iter().collect();
    if let Some(relay) = ep
        .relay_node_id
        .map(|id| state.nodes.get(id as u64))
        .transpose()?
        .flatten()
    {
        state
            .nodes
            .delete_and_bump_revision(relay.id as u64, &relay.machine_id)?;
        touched.insert(relay.machine_id);
    }
    if still_exists {
        state
            .subscriptions
            .set_endpoint_relay(ep.id, None, true, false, "[]")?;
    }
    push(state, touched, "forward route removed").await;
    Ok(())
}

fn landing_machine_of(state: &AppState, node_id: Option<i64>) -> Option<String> {
    let id = node_id?;
    state
        .nodes
        .get(id as u64)
        .ok()
        .flatten()
        .map(|n| n.machine_id)
}

/// Brings every relay listener in line with its landing after nodes or machines changed: a new
/// landing address or port, a landing turned off or deleted, a route turned off.
pub async fn reconcile(state: &AppState, reason: &str) -> AppResult<()> {
    let endpoints = state.subscriptions.list_endpoints()?;
    if !endpoints.iter().any(|e| e.mode == MODE) {
        return Ok(());
    }
    let nodes: HashMap<i64, NodeEntity> = state
        .nodes
        .list(None)?
        .into_iter()
        .map(|n| (n.id, n))
        .collect();
    let machines: HashMap<String, MachineEntity> = state
        .machines
        .list()?
        .into_iter()
        .map(|m| (m.machine_id.clone(), m))
        .collect();
    let mut touched = BTreeSet::new();
    for ep in endpoints.iter().filter(|e| e.mode == MODE) {
        let Some(relay) = ep.relay_node_id.and_then(|id| nodes.get(&id)) else {
            continue;
        };
        let landing = ep.node_id.and_then(|id| nodes.get(&id));
        let enabled = ep.enabled && landing.is_some_and(|l| l.enabled);
        let config = landing
            .and_then(|l| {
                let lm = machines.get(&l.machine_id)?;
                let em = machines.get(&relay.machine_id)?;
                relay_config(l, lm, em, ep.relay_proxy_protocol).ok()
            })
            .unwrap_or_else(|| node_config(relay));
        let name = relay_name(&ep.name);
        if relay.enabled == enabled && node_config(relay) == config && relay.name == name {
            continue;
        }
        state.nodes.update_and_bump_revision(
            relay.id as u64,
            &relay.machine_id,
            &name,
            &relay.tag,
            &relay.protocol,
            &relay.listen,
            relay.port,
            enabled,
            &config.to_string(),
            "[]",
        )?;
        touched.insert(relay.machine_id.clone());
        touched.extend(landing.map(|l| l.machine_id.clone()));
    }
    push(state, touched, reason).await;
    Ok(())
}

async fn push(state: &AppState, machines: BTreeSet<String>, reason: &str) {
    for machine_id in machines {
        if state.machines.bump_revision(&machine_id).is_err() {
            continue;
        }
        if let Err(e) = dispatch_sync_nodes(state, &machine_id, reason).await {
            tracing::warn!(machine_id = %machine_id, error = %e, "forward route sync failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landings_accept_relay_headers_without_losing_their_own_settings() {
        let mut bare = json!({ "method": "aes-128-gcm" });
        accept_relay_headers(&mut bare, &["203.0.113.9".into()]);
        assert_eq!(
            bare["transport"],
            json!({ "type": "tcp", "detect_proxy_protocol": true, "trusted_proxies": ["203.0.113.9"] })
        );

        // Behind a load balancer that requires headers from anyone: nothing to change.
        let mut open = json!({ "transport": { "type": "tcp", "accept_proxy_protocol": true } });
        let before = open.clone();
        accept_relay_headers(&mut open, &["203.0.113.9".into()]);
        assert_eq!(open, before);

        // Restricted to the balancer: the relay joins the list, headers stay required.
        let mut lb = json!({ "transport": { "type": "tcp", "accept_proxy_protocol": true, "trusted_proxies": ["10.0.0.0/8"] } });
        accept_relay_headers(&mut lb, &["203.0.113.9".into()]);
        assert_eq!(
            lb["transport"]["trusted_proxies"],
            json!(["10.0.0.0/8", "203.0.113.9"])
        );
        assert!(lb["transport"].get("detect_proxy_protocol").is_none());
    }

    #[test]
    fn targets_bracket_ipv6_hosts() {
        assert_eq!(format_target("2001:db8::1", 443), "[2001:db8::1]:443");
        assert_eq!(format_target("hk.example.com", 8443), "hk.example.com:8443");
    }
}
