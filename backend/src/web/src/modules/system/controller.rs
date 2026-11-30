use crate::AppState;
use crate::modules::system::contracts::{LogListQuery, OverviewResponse, SyncLogView};
use crate::modules::system::features;
use crate::shared::errors::AppResult;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::Value;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/system/migrations", get(migrations))
        .route("/api/v1/overview", get(overview))
        .route("/api/v1/logs", get(logs))
}

async fn health(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(features::get_health(&state)?))
}

async fn migrations(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(features::get_migrations(&state)?))
}

async fn overview(State(state): State<AppState>) -> AppResult<Json<OverviewResponse>> {
    Ok(Json(features::get_overview(&state).await?))
}

async fn logs(
    State(state): State<AppState>,
    Query(query): Query<LogListQuery>,
) -> AppResult<Json<Vec<SyncLogView>>> {
    Ok(Json(features::list_logs(
        &state,
        query.machine_id.as_deref(),
        query.limit.unwrap_or(50),
    )?))
}
