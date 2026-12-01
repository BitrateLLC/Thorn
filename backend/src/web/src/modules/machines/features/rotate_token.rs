use super::common::to_view;
use crate::AppState;
use crate::modules::machines::contracts::MachineView;
use crate::shared::errors::AppResult;
use crate::shared::security::generate_machine_token;
use thorn_data::entities::NodeEntity;

pub async fn rotate_token(state: &AppState, machine_id: &str) -> AppResult<MachineView> {
    let _ = state.machines.require(machine_id)?;
    let new_token = generate_machine_token();
    let machine = state.machines.update_token(machine_id, &new_token)?;
    let disconnected = state.hub.disconnect(machine_id).await;
    state.logs.append(
        machine_id,
        "token_rotated",
        None,
        if disconnected {
            "machine auth token rotated; active agent session revoked"
        } else {
            "machine auth token rotated"
        },
    );
    let nodes = state.nodes.list(Some(machine_id))?;
    let online = state.hub.online_machines().await;
    let refs: Vec<&NodeEntity> = nodes.iter().collect();
    Ok(to_view(machine, &refs, &online))
}
