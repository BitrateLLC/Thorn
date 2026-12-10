use super::dispatch_sync_nodes::dispatch_sync_nodes;
use crate::AppState;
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
    let routing_str = req
        .routing
        .map(|v| serde_json::to_string(&v).unwrap_or_default());
    let _ = state.machines.update_routing(machine_id, routing_str)?;
    dispatch_sync_nodes(state, machine_id, "routing updated").await
}
