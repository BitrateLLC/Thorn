use super::common::project_node_view;
use crate::AppState;
use crate::modules::nodes::contracts::{NodeManagerView, NodeView};
use crate::modules::subscriptions::forward;
use crate::shared::errors::AppResult;
use std::collections::HashMap;

pub async fn list_nodes(state: &AppState, machine_id: Option<&str>) -> AppResult<Vec<NodeView>> {
    let rows = state.nodes.list(machine_id)?;
    let online = state.hub.online_machines().await;
    let managers: HashMap<i64, NodeManagerView> = state
        .subscriptions
        .list_endpoints()?
        .into_iter()
        .filter(|e| e.mode == forward::MODE)
        .filter_map(|e| {
            let node_id = e.relay_node_id?;
            Some((
                node_id,
                NodeManagerView {
                    endpoint_id: e.id,
                    endpoint_name: e.name,
                },
            ))
        })
        .collect();
    Ok(rows
        .into_iter()
        .map(|row| {
            let is_online = online.contains(&row.machine_id);
            let managed_by = managers.get(&row.id).cloned();
            let mut view = project_node_view(row, is_online);
            view.managed_by = managed_by;
            view
        })
        .collect())
}
