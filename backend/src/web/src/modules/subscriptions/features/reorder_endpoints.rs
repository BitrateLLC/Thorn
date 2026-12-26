use super::list_endpoints;
use crate::AppState;
use crate::modules::subscriptions::contracts::{ReorderEndpointsReq, SubEndpointView};
use crate::shared::errors::{AppError, AppResult};

/// Saves the order routes are listed in, for admins and in every subscription.
pub async fn reorder_endpoints(
    state: &AppState,
    req: ReorderEndpointsReq,
) -> AppResult<Vec<SubEndpointView>> {
    let routes = state.subscriptions.list_endpoints()?;
    let mut current: Vec<i64> = routes.iter().map(|ep| ep.id).collect();
    let mut wanted = req.ids.clone();
    current.sort_unstable();
    wanted.sort_unstable();
    if current != wanted {
        return Err(AppError::conflict("线路列表已变化，请刷新后重试"));
    }
    state.subscriptions.reorder_endpoints(&req.ids)?;
    list_endpoints(state).await
}
