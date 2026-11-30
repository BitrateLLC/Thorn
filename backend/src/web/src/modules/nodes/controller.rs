use crate::AppState;
use crate::modules::nodes::contracts::{
    CreateNodeReq, DeleteNodeResponse, NodeListQuery, NodeMutationResponse, NodeView,
    ToggleNodeReq, UpdateNodeReq, UpdateNodeUsersReq,
};
use crate::modules::nodes::features;
use crate::shared::errors::AppResult;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};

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

async fn list(
    State(state): State<AppState>,
    Query(query): Query<NodeListQuery>,
) -> AppResult<Json<Vec<NodeView>>> {
    Ok(Json(
        features::list_nodes(&state, query.machine_id.as_deref()).await?,
    ))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<u64>) -> AppResult<Json<NodeView>> {
    Ok(Json(features::get_node(&state, id)?))
}

async fn create(
    State(state): State<AppState>,
    Json(req): Json<CreateNodeReq>,
) -> AppResult<(StatusCode, Json<NodeMutationResponse>)> {
    let created = features::create_node(&state, req).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Json(req): Json<UpdateNodeReq>,
) -> AppResult<Json<NodeMutationResponse>> {
    Ok(Json(features::update_node(&state, id, req).await?))
}

async fn toggle(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    body: Option<Json<ToggleNodeReq>>,
) -> AppResult<Json<NodeMutationResponse>> {
    let enabled = body.and_then(|b| b.0.enabled);
    Ok(Json(features::toggle_node(&state, id, enabled).await?))
}

async fn update_users(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Json(req): Json<UpdateNodeUsersReq>,
) -> AppResult<Json<NodeMutationResponse>> {
    Ok(Json(features::update_node_users(&state, id, req).await?))
}

async fn remove(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> AppResult<Json<DeleteNodeResponse>> {
    Ok(Json(features::delete_node(&state, id).await?))
}
