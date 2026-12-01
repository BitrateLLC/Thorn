use super::dispatch_sync_nodes::dispatch_sync_nodes;
use crate::AppState;
use crate::modules::machines::contracts::{DispatchResult, UpdateRoutingReq};
use crate::shared::errors::{AppError, AppResult};

pub async fn update_routing(
    state: &AppState,
    machine_id: &str,
    req: UpdateRoutingReq,
) -> AppResult<DispatchResult> {
    let _ = state.machines.require(machine_id)?;
    if let Some(ref val) = req.routing {
        if !val.is_object() {
            return Err(AppError::bad_request("routing must be a JSON object"));
        }
    }
    let routing_str = req
        .routing
        .map(|v| serde_json::to_string(&v).unwrap_or_default());
    let _ = state.machines.update_routing(machine_id, routing_str)?;
    dispatch_sync_nodes(state, machine_id, "routing updated").await
}
