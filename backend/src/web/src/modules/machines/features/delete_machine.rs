use crate::AppState;
use crate::shared::errors::AppResult;

pub async fn delete_machine(state: &AppState, machine_id: &str) -> AppResult<()> {
    state.machines.delete(machine_id)?;
    let _ = state.hub.disconnect(machine_id).await;
    state.sync.changed("machine deleted");
    Ok(())
}
