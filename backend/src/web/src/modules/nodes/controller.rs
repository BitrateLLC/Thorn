use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::nodes::contracts::{
    CreateNodeReq, DeleteNodeResponse, NodeListQuery, NodeMutationResponse, NodeView,
    ToggleNodeReq, UpdateNodeReq, UpdateNodeUsersReq,
};
use crate::modules::nodes::features;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/nodes", get(list).post(create))
        .route(
            "/api/v1/nodes/{id}",
            get(get_one).put(update).delete(remove),
        )
        .route("/api/v1/nodes/{id}/toggle", post(toggle))
        .route("/api/v1/nodes/{id}/users", put(update_users))
}

fn node_owner_context(state: &AppState, id: u64) -> AppResult<(Option<String>, Option<String>)> {
    let Some(node) = state.nodes.get(id)? else {
        return Ok((None, None));
    };
    let region = state.machines.get(&node.machine_id)?.and_then(|m| m.region);
    Ok((region, Some(node.machine_id)))
}

async fn list(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Query(query): Query<NodeListQuery>,
) -> AppResult<Json<Vec<NodeView>>> {
    if let Some(ref mid) = query.machine_id {
        let region = state.machines.get(mid)?.and_then(|m| m.region);
        principal.require_admin_with_ctx("nodes:read", "nodes", region.as_deref(), Some(mid))?;
        return Ok(Json(features::list_nodes(&state, Some(mid)).await?));
    }

    principal.require_scoped_admin("nodes:read", "nodes")?;
    let region_by_machine: std::collections::HashMap<String, Option<String>> = state
        .machines
        .list()?
        .into_iter()
        .map(|m| (m.machine_id, m.region))
        .collect();
    let all = features::list_nodes(&state, None).await?;
    let filtered = all
        .into_iter()
        .filter(|n| {
            let region = region_by_machine
                .get(&n.machine_id)
                .and_then(|r| r.as_deref());
            principal
                .require_admin_with_ctx("nodes:read", "nodes", region, Some(&n.machine_id))
                .is_ok()
        })
        .collect();
    Ok(Json(filtered))
}

async fn get_one(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<u64>,
) -> AppResult<Json<NodeView>> {
    let (region, machine_id) = node_owner_context(&state, id)?;
    let fallback_id = id.to_string();
    principal.require_admin_with_ctx(
        "nodes:read",
        "nodes",
        region.as_deref(),
        Some(machine_id.as_deref().unwrap_or(&fallback_id)),
    )?;
    Ok(Json(features::get_node(&state, id).await?))
}

async fn create(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CreateNodeReq>,
) -> AppResult<(StatusCode, Json<NodeMutationResponse>)> {
    let region = state
        .machines
        .get(req.machine_id.trim())?
        .and_then(|m| m.region);
    principal.require_admin_with_ctx(
        "nodes:create",
        "nodes",
        region.as_deref(),
        Some(req.machine_id.trim()),
    )?;
    let created = features::create_node(&state, req).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<u64>,
    Json(req): Json<UpdateNodeReq>,
) -> AppResult<Json<NodeMutationResponse>> {
    let (region, machine_id) = node_owner_context(&state, id)?;
    let fallback_id = id.to_string();
    principal.require_admin_with_ctx(
        "nodes:update",
        "nodes",
        region.as_deref(),
        Some(machine_id.as_deref().unwrap_or(&fallback_id)),
    )?;
    Ok(Json(features::update_node(&state, id, req).await?))
}

async fn toggle(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<u64>,
    body: Option<Json<ToggleNodeReq>>,
) -> AppResult<Json<NodeMutationResponse>> {
    let (region, machine_id) = node_owner_context(&state, id)?;
    let fallback_id = id.to_string();
    principal.require_admin_with_ctx(
        "nodes:update",
        "nodes",
        region.as_deref(),
        Some(machine_id.as_deref().unwrap_or(&fallback_id)),
    )?;
    let enabled = body.and_then(|b| b.0.enabled);
    Ok(Json(features::toggle_node(&state, id, enabled).await?))
}

async fn update_users(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<u64>,
    Json(req): Json<UpdateNodeUsersReq>,
) -> AppResult<Json<NodeMutationResponse>> {
    let (region, machine_id) = node_owner_context(&state, id)?;
    let fallback_id = id.to_string();
    principal.require_admin_with_ctx(
        "nodes:update",
        "nodes",
        region.as_deref(),
        Some(machine_id.as_deref().unwrap_or(&fallback_id)),
    )?;
    Ok(Json(features::update_node_users(&state, id, req).await?))
}

async fn remove(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<u64>,
) -> AppResult<Json<DeleteNodeResponse>> {
    let (region, machine_id) = node_owner_context(&state, id)?;
    let fallback_id = id.to_string();
    principal.require_admin_with_ctx(
        "nodes:delete",
        "nodes",
        region.as_deref(),
        Some(machine_id.as_deref().unwrap_or(&fallback_id)),
    )?;
    Ok(Json(features::delete_node(&state, id).await?))
}
