use crate::AppState;
use crate::shared::errors::AppResult;
use crate::shared::rose_protocol::PanelMessage;

pub async fn force_report(state: &AppState, machine_id: &str) -> AppResult<bool> {
    let _ = state.machines.require(machine_id)?;
    let pushed = state.hub.send(machine_id, PanelMessage::ForceReport).await;
    state.logs.append(
        machine_id,
        "force_report",
        None,
        if pushed {
            "requested immediate metrics report"
        } else {
            "agent offline"
        },
    );
    Ok(pushed)
}
