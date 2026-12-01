use crate::AppState;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn delete_endpoint(state: &AppState, id: i64) -> AppResult<()> {
    state.subscriptions.delete_endpoint(id)?;
    let _ = sync_online_node_users(state, None, "endpoint deleted").await;
    Ok(())
}
