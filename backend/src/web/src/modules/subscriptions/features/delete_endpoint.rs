use crate::AppState;
use crate::modules::subscriptions::forward;
use crate::shared::errors::AppResult;

pub async fn delete_endpoint(state: &AppState, id: i64) -> AppResult<()> {
    let ep = state.subscriptions.require_endpoint(id)?;
    state.subscriptions.delete_endpoint(id)?;
    if ep.mode == forward::MODE {
        forward::remove(state, &ep, false)?;
    }
    state.sync.changed("endpoint deleted");
    Ok(())
}
