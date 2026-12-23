use crate::modules::machines::contracts::DispatchResult;
use crate::shared::rose_protocol::UserMetricsDelta;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thorn_data::entities::NodeEntity;

#[derive(Debug, Clone, Serialize)]
pub struct NodeView {
    pub id: u64,
    /// Set on a forward route's entry listener: the route that keeps it, by id and name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub managed_by: Option<NodeManagerView>,
    pub machine_id: String,
    pub name: String,
    pub tag: String,
    pub protocol: String,
    pub listen: String,
    pub port: u16,
    pub enabled: bool,
    pub config: Value,
    pub users: Vec<Value>,
    pub runtime_status: String,
    pub runtime_error: Option<String>,
    pub active_conns: u64,
    pub total_conns: u64,
    pub total_up: u64,
    pub total_down: u64,
    pub online_users: Vec<UserMetricsDelta>,
    pub last_report_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct NodeManagerView {
    pub endpoint_id: i64,
    pub endpoint_name: String,
}

impl From<NodeEntity> for NodeView {
    fn from(e: NodeEntity) -> Self {
        let config = serde_json::from_str(&e.config_json)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        let users = serde_json::from_str(&e.users_json).unwrap_or_default();
        let online_users = serde_json::from_str(&e.online_users_json).unwrap_or_default();
        Self {
            id: e.id as u64,
            managed_by: None,
            machine_id: e.machine_id,
            name: e.name,
            tag: e.tag,
            protocol: e.protocol,
            listen: e.listen,
            port: e.port,
            enabled: e.enabled,
            config,
            users,
            runtime_status: e.runtime_status,
            runtime_error: e.runtime_error,
            active_conns: e.active_conns,
            total_conns: e.total_conns,
            total_up: e.total_up,
            total_down: e.total_down,
            online_users,
            last_report_at: e.last_report_at,
            created_at: e.created_at,
            updated_at: e.updated_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct NodeListQuery {
    pub machine_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateNodeReq {
    pub machine_id: String,
    pub name: String,
    #[serde(default)]
    pub tag: Option<String>,
    pub protocol: String,
    #[serde(default = "default_listen")]
    pub listen: String,
    pub port: u16,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default = "default_empty_object")]
    pub config: Value,
    #[serde(default)]
    pub users: Vec<Value>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateNodeReq {
    pub name: String,
    /// Empty keeps the current tag.
    #[serde(default)]
    pub tag: String,
    pub protocol: String,
    #[serde(default = "default_listen")]
    pub listen: String,
    pub port: u16,
    pub enabled: bool,
    #[serde(default = "default_empty_object")]
    pub config: Value,
    #[serde(default)]
    pub users: Vec<Value>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ToggleNodeReq {
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateNodeUsersReq {
    pub users: Vec<Value>,
}

#[derive(Debug, Serialize)]
pub struct NodeMutationResponse {
    pub node: NodeView,
    pub dispatch: DispatchResult,
}

#[derive(Debug, Serialize)]
pub struct DeleteNodeResponse {
    pub deleted: bool,
    pub dispatch: DispatchResult,
}

fn default_listen() -> String {
    "0.0.0.0".to_string()
}

fn default_enabled() -> bool {
    true
}

fn default_empty_object() -> Value {
    Value::Object(Default::default())
}
