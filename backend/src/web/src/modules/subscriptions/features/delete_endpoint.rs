use crate::AppState;
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn delete_endpoint(state: &AppState, id: i64) -> AppResult<()> {
    let ep = state.subscriptions.require_endpoint(id)?;
    state.subscriptions.delete_endpoint(id)?;
    if ep.relay_node_id.is_some() {
        forward::remove(state, &ep, false).await?;
    }
    let _ = sync_online_node_users(state, None, "endpoint deleted").await;
    Ok(())
}
