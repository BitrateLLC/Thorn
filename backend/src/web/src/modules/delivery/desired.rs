//! What each machine should be running, according to the database.

use crate::AppState;
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::SubscriptionProjection;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::build_node_spec_json;
use serde_json::Value;
use std::collections::HashMap;
use thorn_data::entities::{MachineEntity, NodeEntity};

/// The content of a `sync_nodes` message.
pub struct DesiredState {
    pub revision: u64,
    pub routing: Value,
    pub nodes: Vec<Value>,
}

/// Everything the desired states are made from, read once for all machines.
pub(super) struct Fleet {
    machines: HashMap<String, MachineEntity>,
    /// Enabled nodes by machine, in listing order.
    nodes: HashMap<String, Vec<NodeEntity>>,
    projection: SubscriptionProjection,
    /// Relay addresses each landing node accepts client addresses from.
    relay_trust: HashMap<i64, Vec<String>>,
}

impl Fleet {
    pub(super) fn load(state: &AppState) -> AppResult<Self> {
        let machines: HashMap<String, MachineEntity> = state
            .machines
            .list()?
            .into_iter()
            .map(|m| (m.machine_id.clone(), m))
            .collect();
        let all_nodes = state.nodes.list(None)?;
        let by_id: HashMap<i64, NodeEntity> = all_nodes.iter().map(|n| (n.id, n.clone())).collect();
        let relay_trust =
            forward::landing_trust(&state.subscriptions.list_endpoints()?, &by_id, &machines);
        let mut nodes: HashMap<String, Vec<NodeEntity>> = HashMap::new();
        for node in all_nodes.into_iter().filter(|n| n.enabled) {
            nodes.entry(node.machine_id.clone()).or_default().push(node);
        }
        Ok(Self {
            machines,
            nodes,
            projection: SubscriptionProjection::build(state)?,
            relay_trust,
        })
    }

    pub(super) fn desired(&self, machine_id: &str) -> Option<DesiredState> {
        let machine = self.machines.get(machine_id)?;
        // Always an explicit rule object when routing is cleared, so the agent replaces
        // previously applied rules instead of retaining stale ones.
        let routing = machine
            .routing_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_else(|| serde_json::json!({ "rules": [] }));
        let nodes = self
            .nodes
            .get(machine_id)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|node| self.node_spec(node))
            .collect();
        Some(DesiredState {
            revision: machine.desired_revision,
            routing,
            nodes,
        })
    }

    fn node_spec(&self, node: &NodeEntity) -> Value {
        let mut config: Value = serde_json::from_str(&node.config_json)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        // Users are projected from the stored config first: relay headers never change them.
        let users = self.projection.merged_users_for_node(node, &config);
        if let Some(trusted) = self.relay_trust.get(&node.id) {
            forward::accept_relay_headers(&mut config, trusted);
        }
        build_node_spec_json(
            node.id as u64,
            &node.tag,
            &node.protocol,
            &node.listen,
            node.port,
            &config,
            &users,
        )
    }
}

pub fn build_desired_state(state: &AppState, machine_id: &str) -> AppResult<DesiredState> {
    Fleet::load(state)?
        .desired(machine_id)
        .ok_or_else(|| AppError::not_found(format!("machine '{machine_id}' not found")))
}
