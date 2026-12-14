use super::common::project_node_view;
use crate::AppState;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::modules::nodes::contracts::{NodeMutationResponse, UpdateNodeUsersReq};
use crate::modules::subscriptions::forward;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_schema;
use serde_json::Value;

pub async fn update_node_users(
    state: &AppState,
    id: u64,
    req: UpdateNodeUsersReq,
) -> AppResult<NodeMutationResponse> {
    let existing = state.nodes.require(id)?;
    forward::ensure_not_managed(state, existing.id)?;
    let config: Value = serde_json::from_str(&existing.config_json)
        .unwrap_or_else(|_| Value::Object(Default::default()));
    rose_schema::validate_users(&existing.protocol, &config, &req.users)
        .map_err(AppError::bad_request)?;
    let user_count = req.users.len();
    let users_json =
        serde_json::to_string(&req.users).map_err(|e| AppError::bad_request(e.to_string()))?;

    let (row, _rev) =
        state
            .nodes
            .update_users_and_bump_revision(id, &existing.machine_id, &users_json)?;
    let dispatch = dispatch_sync_nodes(
        state,
        &existing.machine_id,
        &format!("node '{}' users updated ({user_count} user(s))", row.tag),
    )
    .await?;
    let is_online = state.hub.is_online(&existing.machine_id).await;
    Ok(NodeMutationResponse {
        node: project_node_view(row, is_online),
        dispatch,
    })
}
