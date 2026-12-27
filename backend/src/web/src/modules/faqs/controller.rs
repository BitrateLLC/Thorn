use super::contracts::{FaqView, PublicFaqView, ReorderFaqsReq, SaveFaqReq};
use super::features;
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use serde_json::json;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/public/faqs", get(public_list))
        .route("/api/v1/faqs", get(list).post(create))
        .route("/api/v1/faqs/order", put(reorder))
        .route("/api/v1/faqs/{id}", put(update).delete(remove))
}

async fn public_list(State(state): State<AppState>) -> AppResult<Json<Vec<PublicFaqView>>> {
    Ok(Json(features::list_public(&state)?))
}

async fn list(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<FaqView>>> {
    principal.require_admin("faqs:read", "faqs")?;
    Ok(Json(features::list(&state)?))
}

async fn create(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveFaqReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("faqs:create", "faqs")?;
    Ok((StatusCode::CREATED, Json(features::create(&state, req)?)))
}

async fn update(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveFaqReq>,
) -> AppResult<Json<FaqView>> {
    principal.require_admin("faqs:update", "faqs")?;
    Ok(Json(features::update(&state, id, req)?))
}

async fn reorder(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<ReorderFaqsReq>,
) -> AppResult<Json<Vec<FaqView>>> {
    principal.require_admin("faqs:update", "faqs")?;
    Ok(Json(features::reorder(&state, req)?))
}

async fn remove(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("faqs:delete", "faqs")?;
    features::delete(&state, id)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}
