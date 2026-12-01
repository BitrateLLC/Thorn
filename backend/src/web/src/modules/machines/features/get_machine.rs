use super::common::to_view;
use crate::AppState;
use crate::modules::machines::contracts::MachineView;
use crate::shared::errors::AppResult;
use thorn_data::entities::NodeEntity;

pub async fn get_machine(state: &AppState, machine_id: &str) -> AppResult<MachineView> {
    let machine = state.machines.require(machine_id)?;
    let nodes = state.nodes.list(Some(machine_id))?;
    let online = state.hub.online_machines().await;
    let refs: Vec<&NodeEntity> = nodes.iter().collect();
    Ok(to_view(machine, &refs, &online))
}
