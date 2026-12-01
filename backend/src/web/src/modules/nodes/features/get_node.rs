use super::common::project_node_view;
use crate::AppState;
use crate::modules::nodes::contracts::NodeView;
use crate::shared::errors::AppResult;

pub async fn get_node(state: &AppState, id: u64) -> AppResult<NodeView> {
    let row = state.nodes.require(id)?;
    let is_online = state.hub.is_online(&row.machine_id).await;
    Ok(project_node_view(row, is_online))
}
