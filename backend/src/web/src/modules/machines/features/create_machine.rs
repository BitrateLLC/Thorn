use super::common::{
    derive_machine_id, to_view, validate_machine_id, validate_public_host, validate_region,
    validate_traffic_limit,
};
use crate::AppState;
use crate::modules::machines::contracts::{CreateMachineReq, MachineView};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_machine_token;

pub async fn create_machine(state: &AppState, req: CreateMachineReq) -> AppResult<MachineView> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("machine name must not be empty"));
    }
    let machine_id = match req.machine_id.trim() {
        "" => {
            let mut taken = |id: &str| state.machines.get(id).map(|m| m.is_some());
            derive_machine_id(&name, &mut taken)?
        }
        given => given.to_string(),
    };
    validate_machine_id(&machine_id)?;
    if state.machines.get(&machine_id)?.is_some() {
        return Err(AppError::conflict(format!(
            "machine_id '{machine_id}' already exists"
        )));
    }
    let token = req
        .token
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(generate_machine_token);
    let region = validate_region(req.region)?;
    let public_host = validate_public_host(req.public_host)?;
    let traffic_limit_bytes = validate_traffic_limit(req.traffic_limit_bytes)?;
    let expires_at = req.expires_at.filter(|&v| v > 0);

    let machine = state.machines.insert(
        &machine_id,
        &name,
        &token,
        req.remark.trim(),
        region.as_deref(),
        public_host.as_deref(),
        traffic_limit_bytes,
        expires_at,
    )?;
    state.logs.append(
        &machine.machine_id,
        "machine_created",
        Some(0),
        format!("registered machine '{}'", machine.name),
    );
    tracing::info!(
        event = "machine.created",
        machine_id = %machine.machine_id,
        name = %machine.name,
        "registered machine"
    );
    let online = state.hub.online_machines().await;
    Ok(to_view(machine, &[], &online))
}
