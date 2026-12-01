use crate::AppState;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn delete_subscription(state: &AppState, user_id: i64) -> AppResult<()> {
    state.subscriptions.delete_subscription(user_id)?;
    let _ = sync_online_node_users(state, None, "subscription deleted").await;
    Ok(())
}
