use crate::AppState;
use crate::modules::system::contracts::SyncLogView;
use crate::shared::errors::AppResult;

pub fn list_logs(
    state: &AppState,
    machine_id: Option<&str>,
    limit: usize,
) -> AppResult<Vec<SyncLogView>> {
    let rows = state.logs.list(machine_id, limit)?;
    Ok(rows.into_iter().map(SyncLogView::from).collect())
}
