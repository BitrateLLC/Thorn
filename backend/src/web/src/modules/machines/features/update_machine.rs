use super::common::{to_view, validate_public_host, validate_region, validate_traffic_limit};
use crate::AppState;
use crate::modules::machines::contracts::{MachineView, UpdateMachineReq};
use crate::modules::subscriptions::forward;
use crate::shared::errors::{AppError, AppResult};
use thorn_data::entities::NodeEntity;

pub async fn update_machine(
    state: &AppState,
    machine_id: &str,
    req: UpdateMachineReq,
) -> AppResult<MachineView> {
    let _ = state.machines.require(machine_id)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("machine name must not be empty"));
    }
    let region = validate_region(req.region)?;
    let public_host = validate_public_host(req.public_host)?;
    let traffic_limit_bytes = validate_traffic_limit(req.traffic_limit_bytes)?;
    let expires_at = req.expires_at.filter(|&v| v > 0);
    // Token changes are strictly isolated to `rotate_token` so stale edit forms can never revert a rotation.
    let machine = state.machines.update(
        machine_id,
        &name,
        req.remark.trim(),
        region.as_deref(),
        public_host.as_deref(),
        traffic_limit_bytes,
        expires_at,
    )?;
    let _ = forward::reconcile(state, "landing machine updated").await;
    let nodes = state.nodes.list(Some(machine_id))?;
    let online = state.hub.online_machines().await;
    let refs: Vec<&NodeEntity> = nodes.iter().collect();
    Ok(to_view(machine, &refs, &online))
}
