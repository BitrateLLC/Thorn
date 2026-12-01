use super::common::to_endpoint_view;
use crate::AppState;
use crate::modules::subscriptions::contracts::SubEndpointView;
use crate::shared::errors::AppResult;
use std::collections::HashMap;
use thorn_data::entities::{MachineEntity, NodeEntity};

pub async fn list_endpoints(state: &AppState) -> AppResult<Vec<SubEndpointView>> {
    let endpoints = state.subscriptions.list_endpoints()?;
    let nodes = state.nodes.list(None)?;
    let machines = state.machines.list()?;
    let online = state.hub.online_machines().await;

    let nodes_by_id: HashMap<i64, NodeEntity> = nodes.into_iter().map(|n| (n.id, n)).collect();
    let machines_by_id: HashMap<String, MachineEntity> = machines
        .into_iter()
        .map(|m| (m.machine_id.clone(), m))
        .collect();

    Ok(endpoints
        .into_iter()
        .map(|ep| to_endpoint_view(ep, &nodes_by_id, &machines_by_id, &online))
        .collect())
}
