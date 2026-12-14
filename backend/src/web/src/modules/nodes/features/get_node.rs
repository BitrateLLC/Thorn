use super::common::project_node_view;
use crate::AppState;
use crate::modules::nodes::contracts::{NodeManagerView, NodeView};
use crate::modules::subscriptions::forward;
use crate::shared::errors::AppResult;

pub async fn get_node(state: &AppState, id: u64) -> AppResult<NodeView> {
    let row = state.nodes.require(id)?;
    let is_online = state.hub.is_online(&row.machine_id).await;
    let managed_by = forward::managing_route(state, row.id)?.map(|e| NodeManagerView {
        endpoint_id: e.id,
        endpoint_name: e.name,
    });
    let mut view = project_node_view(row, is_online);
    view.managed_by = managed_by;
    Ok(view)
}
