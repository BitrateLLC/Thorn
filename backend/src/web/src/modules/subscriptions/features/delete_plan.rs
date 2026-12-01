use crate::AppState;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn delete_plan(state: &AppState, id: i64) -> AppResult<()> {
    state.subscriptions.delete_plan(id)?;
    let _ = sync_online_node_users(state, None, "plan deleted").await;
    Ok(())
}
