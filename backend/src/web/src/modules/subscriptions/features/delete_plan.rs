use crate::AppState;
use crate::shared::errors::AppResult;

pub async fn delete_plan(state: &AppState, id: i64) -> AppResult<()> {
    state.subscriptions.delete_plan(id)?;
    state.sync.changed("plan deleted");
    Ok(())
}
