use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::constant_time_eq;

pub fn authenticate_agent(
    state: &AppState,
    machine_id: &str,
    bearer_token: &str,
    remote_addr: &str,
) -> AppResult<()> {
    let machine = state.machines.get(machine_id)?.ok_or_else(|| {
        tracing::warn!(
            event = "agent.auth_failed",
            machine_id = %machine_id,
            remote_addr = %remote_addr,
            reason = "unknown_machine_id",
            "rejected agent WebSocket authentication"
        );
        state.logs.append(
            machine_id,
            "auth_failed",
            None,
            format!("unregistered machine_id from {remote_addr}"),
        );
        AppError::unauthorized("unknown machine_id")
    })?;

    if !constant_time_eq(machine.token.as_bytes(), bearer_token.as_bytes()) {
        tracing::warn!(
            event = "agent.auth_failed",
            machine_id = %machine_id,
            remote_addr = %remote_addr,
            reason = "invalid_token",
            "rejected agent WebSocket authentication"
        );
        state.logs.append(
            machine_id,
            "auth_failed",
            None,
            format!("invalid token from {remote_addr}"),
        );
        return Err(AppError::unauthorized("invalid machine token"));
    }

    Ok(())
}
