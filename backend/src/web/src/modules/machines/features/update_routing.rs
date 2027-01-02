use crate::AppState;
use crate::modules::delivery;
use crate::modules::machines::contracts::{DispatchResult, UpdateRoutingReq};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_schema;

pub async fn update_routing(
    state: &AppState,
    machine_id: &str,
    req: UpdateRoutingReq,
) -> AppResult<DispatchResult> {
    let _ = state.machines.require(machine_id)?;
    if let Some(ref val) = req.routing {
        rose_schema::validate_routing(val).map_err(AppError::bad_request)?;
    }
    let allows = req
        .routing
        .as_ref()
        .and_then(|routing| routing["rules"].as_array())
        .is_some_and(|rules| rules.iter().any(rose_schema::is_allow_rule));
    let routing_str = req
        .routing
        .map(|v| serde_json::to_string(&v).unwrap_or_default());
    let _ = state.machines.update_routing(machine_id, routing_str)?;
    let mut result = delivery::machine_state_changed(state, machine_id, "routing updated").await?;
    result.needs_upgrade = allows && state.hub.takes_allow_rules(machine_id).await == Some(false);
    Ok(result)
}
