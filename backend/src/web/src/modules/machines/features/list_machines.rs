use super::common::to_view;
use crate::AppState;
use crate::modules::machines::contracts::MachineView;
use crate::shared::errors::AppResult;
use std::collections::HashMap;
use thorn_data::entities::NodeEntity;

pub async fn list_machines(state: &AppState) -> AppResult<Vec<MachineView>> {
    let machines = state.machines.list()?;
    let nodes = state.nodes.list(None)?;
    let online = state.hub.online_machines().await;

    let mut nodes_by_machine: HashMap<String, Vec<&NodeEntity>> = HashMap::new();
    for n in &nodes {
        nodes_by_machine
            .entry(n.machine_id.clone())
            .or_default()
            .push(n);
    }

    Ok(machines
        .into_iter()
        .map(|m| {
            let m_nodes = nodes_by_machine
                .get(&m.machine_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            to_view(m, m_nodes, &online)
        })
        .collect())
}
