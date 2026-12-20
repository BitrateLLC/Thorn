use crate::modules::machines::contracts::MachineView;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::SyncErrorReport;
use serde_json::Value;
use std::collections::HashSet;
use thorn_data::entities::{MachineEntity, NodeEntity};

pub(super) fn validate_machine_id(machine_id: &str) -> AppResult<()> {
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

/// Builds a machine ID from the display name: lowercase ASCII letters and digits,
/// with every other run of characters turned into one '-'. A name with nothing usable
/// (for example all Chinese) becomes "machine". A taken ID gets "-2", "-3", ... appended.
pub(super) fn derive_machine_id(
    name: &str,
    taken: &mut dyn FnMut(&str) -> AppResult<bool>,
) -> AppResult<String> {
    let mut base = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            base.push(c.to_ascii_lowercase());
        } else if !base.is_empty() && !base.ends_with('-') {
            base.push('-');
        }
    }
    let mut base = base.trim_matches(['-', '.', '_']).to_string();
    base.truncate(48);
    let base = match base.trim_end_matches(['-', '.', '_']) {
        "" => "machine".to_string(),
        b => b.to_string(),
    };
    if !taken(&base)? {
        return Ok(base);
    }
    for n in 2..10_000 {
        let candidate = format!("{base}-{n}");
        if !taken(&candidate)? {
            return Ok(candidate);
        }
    }
    Err(AppError::conflict("could not find a free machine ID"))
}

pub(super) fn validate_region(region: Option<String>) -> AppResult<Option<String>> {
    let Some(raw) = region else {
        return Ok(None);
    };
    let normalized = raw.trim().to_ascii_uppercase();
    if normalized.is_empty() {
        return Ok(None);
    }
    if normalized.len() > 8 {
        return Err(AppError::bad_request("region must be at most 8 characters"));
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

pub(super) fn validate_public_host(host: Option<String>) -> AppResult<Option<String>> {
    let Some(raw) = host else {
        return Ok(None);
    };
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 255 || trimmed.chars().any(char::is_whitespace) {
        return Err(AppError::bad_request(
            "public_host must be a valid hostname or IP without whitespace",
        ));
    }
    Ok(Some(trimmed))
}

pub(super) fn validate_traffic_limit(limit: Option<u64>) -> AppResult<Option<u64>> {
    match limit {
        None | Some(0) => Ok(None),
        Some(v) if v > i64::MAX as u64 => Err(AppError::bad_request(
            "traffic_limit_bytes exceeds maximum allowed value",
        )),
        Some(v) => Ok(Some(v)),
    }
}

pub(super) fn to_view(
    m: MachineEntity,
    nodes: &[&NodeEntity],
    online_set: &HashSet<String>,
) -> MachineView {
    let online = online_set.contains(&m.machine_id);
    let sync_errors: Vec<SyncErrorReport> =
        serde_json::from_str(&m.sync_errors_json).unwrap_or_default();
    let sync_status = if !online {
        "offline".to_string()
    } else if !sync_errors.is_empty() {
        "failed".to_string()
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

    let mem_total_kb = m.mem_total_bytes.map(|b| b / 1024).or(m.mem_total_kb);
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
        token: Some(m.token),
        remark: m.remark,
        region: m.region,
        public_host: m.public_host,
        traffic_limit_bytes: m.traffic_limit_bytes,
        expires_at: m.expires_at,
        online,
        sync_status,
        desired_revision: m.desired_revision,
        applied_revision: m.applied_revision,
        sync_errors,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_id_follows_the_display_name() {
        let mut none = |_: &str| Ok(false);
        assert_eq!(
            derive_machine_id("MoonVM.HKT", &mut none).unwrap(),
            "moonvm.hkt"
        );
        assert_eq!(
            derive_machine_id("香港 BGP-01", &mut none).unwrap(),
            "bgp-01"
        );
        assert_eq!(
            derive_machine_id("  Tokyo  #3 ", &mut none).unwrap(),
            "tokyo-3"
        );
        assert_eq!(derive_machine_id("香港机器", &mut none).unwrap(), "machine");

        let mut taken = |id: &str| Ok(id == "hk" || id == "hk-2");
        assert_eq!(derive_machine_id("HK", &mut taken).unwrap(), "hk-3");
    }
}
