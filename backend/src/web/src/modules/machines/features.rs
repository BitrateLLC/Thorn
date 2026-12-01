use crate::AppState;
use crate::modules::machines::contracts::{
    CreateMachineReq, DispatchResult, MachineView, UpdateMachineReq, UpdateRoutingReq,
};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::{PanelMessage, build_node_spec_json};
use crate::shared::security::generate_machine_token;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use thorn_data::entities::{MachineEntity, NodeEntity};

pub async fn list_machines(state: &AppState) -> AppResult<Vec<MachineView>> {
    let machines = state.machines.list()?;
    let nodes = state.nodes.list(None)?;
    let online = state.hub.online_machines().await;

    let mut nodes_by_machine: HashMap<String, Vec<&NodeEntity>> = HashMap::new();
    for n in &nodes {
        nodes_by_machine
            .entry(n.machine_id.clone())
            .or_default()
            .push(n);
    }

    Ok(machines
        .into_iter()
        .map(|m| {
            let m_nodes = nodes_by_machine
                .get(&m.machine_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            to_view(m, m_nodes, &online)
        })
        .collect())
}

pub async fn get_machine(state: &AppState, machine_id: &str) -> AppResult<MachineView> {
    let machine = state.machines.require(machine_id)?;
    let nodes = state.nodes.list(Some(machine_id))?;
    let online = state.hub.online_machines().await;
    let refs: Vec<&NodeEntity> = nodes.iter().collect();
    Ok(to_view(machine, &refs, &online))
}

pub async fn create_machine(state: &AppState, req: CreateMachineReq) -> AppResult<MachineView> {
    let machine_id = req.machine_id.trim().to_string();
    validate_machine_id(&machine_id)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("machine name must not be empty"));
    }
    if state.machines.get(&machine_id)?.is_some() {
        return Err(AppError::conflict(format!(
            "machine_id '{machine_id}' already exists"
        )));
    }
    let token = req
        .token
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(generate_machine_token);
    let region = validate_region(req.region)?;
    let traffic_limit_bytes = validate_traffic_limit(req.traffic_limit_bytes)?;
    let expires_at = req.expires_at.filter(|&v| v > 0);

    let machine = state.machines.insert(
        &machine_id,
        &name,
        &token,
        req.remark.trim(),
        region.as_deref(),
        traffic_limit_bytes,
        expires_at,
    )?;
    state.logs.append(
        &machine.machine_id,
        "machine_created",
        Some(0),
        format!("registered machine '{}'", machine.name),
    );
    tracing::info!(
        event = "machine.created",
        machine_id = %machine.machine_id,
        name = %machine.name,
        "registered machine"
    );
    let online = state.hub.online_machines().await;
    Ok(to_view(machine, &[], &online))
}

pub async fn update_machine(
    state: &AppState,
    machine_id: &str,
    req: UpdateMachineReq,
) -> AppResult<MachineView> {
    let _ = state.machines.require(machine_id)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("machine name must not be empty"));
    }
    let region = validate_region(req.region)?;
    let traffic_limit_bytes = validate_traffic_limit(req.traffic_limit_bytes)?;
    let expires_at = req.expires_at.filter(|&v| v > 0);
    // Token changes are strictly isolated to `rotate_token` so stale edit forms can never revert a rotation.
    let machine = state.machines.update(
        machine_id,
        &name,
        req.remark.trim(),
        region.as_deref(),
        traffic_limit_bytes,
        expires_at,
    )?;
    let nodes = state.nodes.list(Some(machine_id))?;
    let online = state.hub.online_machines().await;
    let refs: Vec<&NodeEntity> = nodes.iter().collect();
    Ok(to_view(machine, &refs, &online))
}

pub async fn rotate_token(state: &AppState, machine_id: &str) -> AppResult<MachineView> {
    let _ = state.machines.require(machine_id)?;
    let new_token = generate_machine_token();
    let machine = state.machines.update_token(machine_id, &new_token)?;
    let disconnected = state.hub.disconnect(machine_id).await;
    state.logs.append(
        machine_id,
        "token_rotated",
        None,
        if disconnected {
            "machine auth token rotated; active agent session revoked"
        } else {
            "machine auth token rotated"
        },
    );
    let nodes = state.nodes.list(Some(machine_id))?;
    let online = state.hub.online_machines().await;
    let refs: Vec<&NodeEntity> = nodes.iter().collect();
    Ok(to_view(machine, &refs, &online))
}

pub async fn update_routing(
    state: &AppState,
    machine_id: &str,
    req: UpdateRoutingReq,
) -> AppResult<DispatchResult> {
    let _ = state.machines.require(machine_id)?;
    if let Some(ref val) = req.routing {
        if !val.is_object() {
            return Err(AppError::bad_request("routing must be a JSON object"));
        }
    }
    let routing_str = req
        .routing
        .map(|v| serde_json::to_string(&v).unwrap_or_default());
    let _ = state.machines.update_routing(machine_id, routing_str)?;
    dispatch_sync_nodes(state, machine_id, "routing updated").await
}

pub async fn delete_machine(state: &AppState, machine_id: &str) -> AppResult<()> {
    state.machines.delete(machine_id)?;
    let _ = state.hub.disconnect(machine_id).await;
    Ok(())
}

pub fn build_desired_state(
    state: &AppState,
    machine_id: &str,
) -> AppResult<(u64, Option<Value>, Vec<Value>)> {
    let machine = state.machines.require(machine_id)?;
    // Always emit an explicit empty rule object when routing is cleared so Rose Agent
    // replaces any previously applied routing rules instead of retaining stale ones.
    let routing = Some(
        machine
            .routing_json
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .unwrap_or_else(|| serde_json::json!({ "rules": [] })),
    );
    let rows = state.nodes.list(Some(machine_id))?;
    let mut specs = Vec::new();
    for row in rows {
        if !row.enabled {
            continue;
        }
        let config: Value = serde_json::from_str(&row.config_json)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        let users: Vec<Value> = serde_json::from_str(&row.users_json).unwrap_or_default();
        specs.push(build_node_spec_json(
            row.id as u64,
            &row.tag,
            &row.protocol,
            &row.listen,
            row.port,
            &config,
            &users,
        ));
    }
    Ok((machine.desired_revision, routing, specs))
}

pub async fn dispatch_sync_nodes(
    state: &AppState,
    machine_id: &str,
    reason: &str,
) -> AppResult<DispatchResult> {
    let (revision, routing, nodes) = build_desired_state(state, machine_id)?;
    let node_count = nodes.len();
    let pushed = state
        .hub
        .send(
            machine_id,
            PanelMessage::SyncNodes {
                revision,
                routing,
                nodes,
            },
        )
        .await;
    state.logs.append(
        machine_id,
        "sync_nodes",
        Some(revision),
        format!(
            "{reason}: {node_count} enabled node(s), {}",
            if pushed {
                "pushed to live agent"
            } else {
                "queued (agent offline)"
            }
        ),
    );
    tracing::info!(
        event = "machine.sync_dispatched",
        machine_id = %machine_id,
        revision,
        node_count,
        pushed,
        reason = %reason,
        "dispatched sync_nodes state"
    );
    Ok(DispatchResult {
        machine_id: machine_id.to_string(),
        revision,
        pushed,
        node_count,
    })
}

pub async fn force_report(state: &AppState, machine_id: &str) -> AppResult<bool> {
    let _ = state.machines.require(machine_id)?;
    let pushed = state.hub.send(machine_id, PanelMessage::ForceReport).await;
    state.logs.append(
        machine_id,
        "force_report",
        None,
        if pushed {
            "requested immediate metrics report"
        } else {
            "agent offline"
        },
    );
    Ok(pushed)
}

fn validate_machine_id(machine_id: &str) -> AppResult<()> {
    if machine_id.is_empty() || machine_id.len() > 64 {
        return Err(AppError::bad_request(
            "machine_id must be 1..=64 characters",
        ));
    }
    if !machine_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    {
        return Err(AppError::bad_request(
            "machine_id may only contain ASCII letters, digits, '-', '_', '.'",
        ));
    }
    Ok(())
}

fn validate_region(region: Option<String>) -> AppResult<Option<String>> {
    let Some(raw) = region else {
        return Ok(None);
    };
    let normalized = raw.trim().to_ascii_uppercase();
    if normalized.is_empty() {
        return Ok(None);
    }
    if normalized.len() > 8 {
        return Err(AppError::bad_request(
            "region must be at most 8 characters",
        ));
    }
    if !normalized
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(AppError::bad_request(
            "region may only contain ASCII letters, digits, or '-'",
        ));
    }
    Ok(Some(normalized))
}

fn validate_traffic_limit(limit: Option<u64>) -> AppResult<Option<u64>> {
    match limit {
        None | Some(0) => Ok(None),
        Some(v) if v > i64::MAX as u64 => Err(AppError::bad_request(
            "traffic_limit_bytes exceeds maximum allowed value",
        )),
        Some(v) => Ok(Some(v)),
    }
}

fn to_view(m: MachineEntity, nodes: &[&NodeEntity], online_set: &HashSet<String>) -> MachineView {
    let online = online_set.contains(&m.machine_id);
    let sync_status = if !online {
        "offline".to_string()
    } else if m.applied_revision == m.desired_revision {
        "synced".to_string()
    } else {
        "pending".to_string()
    };

    let enabled_node_count = nodes.iter().filter(|n| n.enabled).count();
    let running_node_count = if online {
        nodes
            .iter()
            .filter(|n| n.enabled && n.runtime_status == "running")
            .count()
    } else {
        0
    };
    let active_conns = if online {
        nodes
            .iter()
            .filter(|n| n.enabled)
            .map(|n| n.active_conns)
            .sum()
    } else {
        0
    };
    let total_up = m
        .archived_up
        .saturating_add(nodes.iter().map(|n| n.total_up).sum::<u64>());
    let total_down = m
        .archived_down
        .saturating_add(nodes.iter().map(|n| n.total_down).sum::<u64>());

    let routing = m
        .routing_json
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok());
    let supported_protocols = serde_json::from_str(&m.supported_protocols_json).unwrap_or_default();
    let supported_transports =
        serde_json::from_str(&m.supported_transports_json).unwrap_or_default();

    // Prefer fresh byte-granularity telemetry when present so KiB compat fields never show stale values.
    let mem_total_kb = m
        .mem_total_bytes
        .map(|b| b / 1024)
        .or(m.mem_total_kb);
    let mem_avail_kb = match (m.mem_total_bytes, m.mem_used_bytes) {
        (Some(t), Some(u)) => Some(t.saturating_sub(u) / 1024),
        _ => m.mem_avail_kb,
    };
    let disk_total_kb = m.disk_total_bytes.map(|b| b / 1024);
    let disk_used_kb = m.disk_used_bytes.map(|b| b / 1024);

    MachineView {
        id: m.id,
        machine_id: m.machine_id,
        name: m.name,
        token: m.token,
        remark: m.remark,
        region: m.region,
        traffic_limit_bytes: m.traffic_limit_bytes,
        expires_at: m.expires_at,
        online,
        sync_status,
        desired_revision: m.desired_revision,
        applied_revision: m.applied_revision,
        routing,
        agent_version: m.agent_version,
        os: m.os,
        arch: m.arch,
        os_name: m.os_name,
        kernel_version: m.kernel_version,
        cpu_model: m.cpu_model,
        cpu_cores: m.cpu_cores,
        virtualization: m.virtualization,
        tcp_cc: m.tcp_cc,
        ipv4: m.ipv4,
        ipv6: m.ipv6,
        supported_protocols,
        supported_transports,
        uptime_secs: m.uptime_secs,
        host_uptime_secs: m.host_uptime_secs,
        cpu_percent: m.cpu_percent,
        cpu_pct: m.cpu_percent,
        load_1m: m.load_1m,
        load_5m: m.load_5m,
        load_15m: m.load_15m,
        processes: m.processes,
        mem_total_kb,
        mem_avail_kb,
        mem_total_bytes: m.mem_total_bytes,
        mem_used_bytes: m.mem_used_bytes,
        swap_total_bytes: m.swap_total_bytes,
        swap_used_bytes: m.swap_used_bytes,
        disk_total_bytes: m.disk_total_bytes,
        disk_used_bytes: m.disk_used_bytes,
        disk_total_kb,
        disk_used_kb,
        net_rx_bps: if online { m.net_rx_bps } else { None },
        net_tx_bps: if online { m.net_tx_bps } else { None },
        net_total_rx_bytes: m.net_total_rx_bytes,
        net_total_tx_bytes: m.net_total_tx_bytes,
        tcp_conns: m.tcp_conns,
        udp_conns: m.udp_conns,
        remote_addr: m.remote_addr,
        last_seen_at: m.last_seen_at,
        node_count: nodes.len(),
        enabled_node_count,
        running_node_count,
        active_conns,
        total_up,
        total_down,
        created_at: m.created_at,
        updated_at: m.updated_at,
    }
}
