use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::constant_time_eq;

/// Checks the token an agent connects with.
///
/// Anyone can get here, and logs are kept: refused connections are written down for
/// machines that exist only, and only a few a minute.
pub fn authenticate_agent(
    state: &AppState,
    machine_id: &str,
    bearer_token: Option<&str>,
    remote_addr: &str,
) -> AppResult<()> {
    let machine = state.machines.get(machine_id)?;
    let reason = match (&machine, bearer_token) {
        (None, _) => "unknown machine_id",
        (Some(_), None) => "missing Bearer token",
        (Some(m), Some(token)) if constant_time_eq(m.token.as_bytes(), token.as_bytes()) => {
            return Ok(());
        }
        (Some(_), Some(_)) => "invalid token",
    };
    if machine.is_some() && state.agent_log_limiter.attempt(machine_id) {
        let detail = match bearer_token {
            Some(_) => format!("{reason} from {remote_addr}"),
            None => reason.to_string(),
        };
        state.logs.append(machine_id, "auth_failed", None, detail);
    }
    tracing::warn!(
        event = "agent.auth_failed",
        machine_id = %machine_id,
        remote_addr = %remote_addr,
        reason,
        "rejected agent WebSocket authentication"
    );
    Err(AppError::unauthorized(reason))
}
