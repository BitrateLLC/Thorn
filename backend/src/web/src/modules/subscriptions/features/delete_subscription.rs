use crate::AppState;
use crate::shared::errors::AppResult;

pub async fn delete_subscription(state: &AppState, user_id: i64) -> AppResult<()> {
    state.subscriptions.delete_subscription(user_id)?;
    state.sync.changed("subscription deleted");
    Ok(())
}
