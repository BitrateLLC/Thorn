use crate::shared::rose_protocol::SyncErrorReport;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct MachineView {
    pub id: i64,
    pub machine_id: String,
    pub name: String,
    /// The agent's credential: only for those who may edit the machine, since whoever
    /// has it can connect as this machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    pub remark: String,
    pub region: Option<String>,
    pub public_host: Option<String>,
    pub traffic_limit_bytes: Option<u64>,
    pub expires_at: Option<i64>,
    pub online: bool,
    /// `offline`, `synced`, `pending` (agent behind `desired_revision`) or `failed`
    /// (the agent reports `sync_errors`).
    pub sync_status: String,
    pub desired_revision: u64,
    pub applied_revision: u64,
    /// Panel commands the agent last reported it could not apply.
    pub sync_errors: Vec<SyncErrorReport>,
    pub routing: Option<Value>,
    pub agent_version: Option<String>,
    pub os: Option<String>,
    pub arch: Option<String>,
    pub os_name: Option<String>,
    pub kernel_version: Option<String>,
    pub cpu_model: Option<String>,
    pub cpu_cores: Option<u32>,
    pub virtualization: Option<String>,
    pub tcp_cc: Option<String>,
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub supported_protocols: Vec<String>,
    pub supported_transports: Vec<String>,
    pub uptime_secs: Option<u64>,
    pub host_uptime_secs: Option<u64>,
    pub cpu_percent: Option<f64>,
    /// Compatibility alias for `cpu_percent`.
    pub cpu_pct: Option<f64>,
    pub load_1m: Option<f64>,
    pub load_5m: Option<f64>,
    pub load_15m: Option<f64>,
    pub processes: Option<u32>,
    pub mem_total_kb: Option<u64>,
    pub mem_avail_kb: Option<u64>,
    pub mem_total_bytes: Option<u64>,
    pub mem_used_bytes: Option<u64>,
    pub swap_total_bytes: Option<u64>,
    pub swap_used_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
    pub disk_used_bytes: Option<u64>,
    /// Compatibility KiB projection of `disk_total_bytes`.
    pub disk_total_kb: Option<u64>,
    /// Compatibility KiB projection of `disk_used_bytes`.
    pub disk_used_kb: Option<u64>,
    pub net_rx_bps: Option<u64>,
    pub net_tx_bps: Option<u64>,
    pub net_total_rx_bytes: Option<u64>,
    pub net_total_tx_bytes: Option<u64>,
    pub tcp_conns: Option<u64>,
    pub udp_conns: Option<u64>,
    pub remote_addr: Option<String>,
    pub last_seen_at: Option<i64>,
    pub node_count: usize,
    pub enabled_node_count: usize,
    pub running_node_count: usize,
    pub active_conns: u64,
    pub total_up: u64,
    pub total_down: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DispatchResult {
    pub machine_id: String,
    pub revision: u64,
    pub pushed: bool,
    pub node_count: usize,
    /// The agent is too old for part of what was saved, which waits for its upgrade.
    pub needs_upgrade: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateMachineReq {
    /// Left empty by the panel UI: the ID is then derived from the display name.
    #[serde(default)]
    pub machine_id: String,
    pub name: String,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub remark: String,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub public_host: Option<String>,
    #[serde(default)]
    pub traffic_limit_bytes: Option<u64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateMachineReq {
    pub name: String,
    #[serde(default)]
    pub remark: String,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub public_host: Option<String>,
    #[serde(default)]
    pub traffic_limit_bytes: Option<u64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRoutingReq {
    pub routing: Option<Value>,
}
