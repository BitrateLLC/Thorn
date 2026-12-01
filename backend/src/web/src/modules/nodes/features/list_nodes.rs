use super::common::project_node_view;
use crate::AppState;
use crate::modules::nodes::contracts::NodeView;
use crate::shared::errors::AppResult;

pub async fn list_nodes(state: &AppState, machine_id: Option<&str>) -> AppResult<Vec<NodeView>> {
    let rows = state.nodes.list(machine_id)?;
    let online = state.hub.online_machines().await;
    Ok(rows
        .into_iter()
        .map(|row| {
            let is_online = online.contains(&row.machine_id);
            project_node_view(row, is_online)
        })
        .collect())
}
