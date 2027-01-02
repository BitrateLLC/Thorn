//! Wire protocol matching `rose-agent/src/protocol.rs` 1:1.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const SUPPORTED_PROTOCOLS: &[&str] = &[
    "vless",
    "vmess",
    "trojan",
    "shadowsocks",
    "snell",
    "snell-v6",
    "socks",
    "http",
    "mixed",
    "dokodemo",
    "anytls",
    "naive",
    "hysteria",
    "hysteria2",
    "tuic",
    "masque",
];

pub const SUPPORTED_TRANSPORTS: &[&str] = &[
    "tcp",
    "ws",
    "grpc",
    "xhttp",
    "httpupgrade",
    "h2",
    "quic",
    "mkcp",
    "obfs",
    "shadowtls",
];

pub fn is_supported_protocol(protocol: &str) -> bool {
    SUPPORTED_PROTOCOLS.contains(&protocol)
}

pub fn is_integrated_quic_protocol(protocol: &str) -> bool {
    matches!(protocol, "hysteria" | "hysteria2" | "tuic" | "masque")
}

/// Static host inventory reported in `AgentMessage::Hello.host_info`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostInfo {
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub os_name: Option<String>,
    #[serde(default)]
    pub kernel_version: Option<String>,
    #[serde(default)]
    pub cpu_model: Option<String>,
    #[serde(default)]
    pub cpu_cores: Option<u32>,
    #[serde(default)]
    pub virtualization: Option<String>,
    #[serde(default)]
    pub tcp_cc: Option<String>,
    #[serde(default)]
    pub ipv4: Option<String>,
    #[serde(default)]
    pub ipv6: Option<String>,
    #[serde(default)]
    pub mem_total_bytes: Option<u64>,
    #[serde(default)]
    pub swap_total_bytes: Option<u64>,
    #[serde(default)]
    pub disk_total_bytes: Option<u64>,
}

/// Inbound WebSocket JSON messages sent from Rose Agent -> Thorn Panel.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentMessage {
    Hello {
        machine_id: String,
        #[serde(default)]
        boot_id: Option<String>,
        #[serde(default)]
        version: String,
        #[serde(default)]
        current_revision: u64,
        #[serde(default)]
        os: String,
        #[serde(default)]
        arch: String,
        #[serde(default)]
        host_info: Option<HostInfo>,
        #[serde(default, alias = "supported_protocols")]
        protocols: Vec<String>,
        #[serde(default, alias = "supported_transports")]
        transports: Vec<String>,
        /// Whether the agent acts on `upgrade`; absent from agents that predate it.
        #[serde(default)]
        self_upgrade: bool,
        /// Whether the agent takes `allow` routing rules; absent from agents that predate them.
        #[serde(default)]
        allow_rules: bool,
    },
    ReportMetrics {
        batch_id: u64,
        #[serde(default)]
        boot_id: Option<String>,
        #[serde(default)]
        timestamp: u64,
        #[serde(default)]
        current_revision: u64,
        #[serde(default)]
        system: SystemStats,
        #[serde(default)]
        nodes: Vec<NodeMetricsDelta>,
        /// Panel commands the agent could not apply; absent from agents that predate it.
        #[serde(default)]
        sync_errors: Vec<SyncErrorReport>,
    },
    /// Progress of the `upgrade` with this id. The last outcome is repeated after a
    /// reconnect.
    UpgradeStatus {
        id: String,
        /// `accepted`, `refused`, `failed` or `done`.
        status: String,
        #[serde(default)]
        error: Option<String>,
    },
}

/// One entry of `report_metrics.sync_errors`: a panel command the agent could not apply.
/// The agent keeps reporting it until a later command succeeds (an applied `sync_nodes`
/// clears every entry).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncErrorReport {
    /// `sync_nodes`, `update_users` or `update_routing`.
    pub kind: String,
    /// The rejected `sync_nodes` revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    /// The node of a rejected `update_users`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<u64>,
    #[serde(default)]
    pub error: String,
    /// Unix time of the failure on the agent.
    #[serde(default)]
    pub at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemStats {
    #[serde(default)]
    pub uptime_secs: u64,
    #[serde(default)]
    pub host_uptime_secs: Option<u64>,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub cpu_percent: Option<f64>,
    #[serde(default)]
    pub load_1m: Option<f64>,
    #[serde(default)]
    pub load_5m: Option<f64>,
    #[serde(default)]
    pub load_15m: Option<f64>,
    #[serde(default)]
    pub processes: Option<u32>,
    #[serde(default)]
    pub mem_total_kb: Option<u64>,
    #[serde(default)]
    pub mem_avail_kb: Option<u64>,
    #[serde(default)]
    pub mem_total_bytes: Option<u64>,
    #[serde(default)]
    pub mem_used_bytes: Option<u64>,
    #[serde(default)]
    pub swap_total_bytes: Option<u64>,
    #[serde(default)]
    pub swap_used_bytes: Option<u64>,
    #[serde(default)]
    pub disk_total_bytes: Option<u64>,
    #[serde(default)]
    pub disk_used_bytes: Option<u64>,
    #[serde(default)]
    pub net_rx_bps: Option<u64>,
    #[serde(default)]
    pub net_tx_bps: Option<u64>,
    #[serde(default)]
    pub net_total_rx_bytes: Option<u64>,
    #[serde(default)]
    pub net_total_tx_bytes: Option<u64>,
    #[serde(default)]
    pub tcp_conns: Option<u64>,
    #[serde(default)]
    pub udp_conns: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserMetricsDelta {
    pub user: String,
    #[serde(default)]
    pub up: u64,
    #[serde(default)]
    pub down: u64,
    #[serde(default)]
    pub active_conns: u64,
    #[serde(default)]
    pub online_ips: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeMetricsDelta {
    pub node_id: u64,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub total_up: u64,
    #[serde(default)]
    pub total_down: u64,
    #[serde(default)]
    pub active_conns: u64,
    #[serde(default)]
    pub total_conns: u64,
    #[serde(default)]
    pub users: Vec<UserMetricsDelta>,
}

/// Outbound WebSocket JSON messages sent from Thorn Panel -> Rose Agent.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PanelMessage {
    SyncNodes {
        revision: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        routing: Option<Value>,
        nodes: Vec<Value>,
    },
    UpdateUsers {
        node_id: u64,
        users: Vec<Value>,
    },
    UpdateRouting {
        routing: Value,
    },
    Ack {
        batch_id: u64,
    },
    ForceReport,
    /// Move to official release `version`; answered with `upgrade_status`.
    Upgrade {
        id: String,
        version: String,
    },
}

/// Builds a canonical Rose `NodeSpec` JSON object ready for `sync_nodes`.
pub fn build_node_spec_json(
    node_id: u64,
    tag: &str,
    protocol: &str,
    listen: &str,
    port: u16,
    config: &Value,
    users: &[Value],
) -> Value {
    let mut map = Map::new();
    if let Some(obj) = config.as_object() {
        for (k, v) in obj {
            if !v.is_null() {
                map.insert(k.clone(), v.clone());
            }
        }
    }
    // Integrated QUIC protocols reject a `transport` key in rose-agent.
    if is_integrated_quic_protocol(protocol) {
        map.remove("transport");
    }
    map.insert("node_id".to_string(), Value::from(node_id));
    map.insert("tag".to_string(), Value::from(tag));
    map.insert("type".to_string(), Value::from(protocol));
    map.insert("listen".to_string(), Value::from(listen));
    map.insert("port".to_string(), Value::from(port));
    map.insert("users".to_string(), Value::Array(users.to_vec()));
    Value::Object(map)
}
