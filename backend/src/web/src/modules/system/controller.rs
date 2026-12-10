use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::system::contracts::{
    DashboardQuery, DashboardView, LogListQuery, OverviewResponse, SyncLogView,
};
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
        .route("/api/v1/dashboard", get(dashboard))
        .route("/api/v1/logs", get(logs))
}

async fn health(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(features::get_health(&state)?))
}

async fn migrations(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Value>> {
    principal.require_admin("logs:read", "logs")?;
    Ok(Json(features::get_migrations(&state)?))
}

async fn overview(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<OverviewResponse>> {
    let has_machines = principal
        .require_scoped_admin("machines:read", "machines")
        .is_ok();
    let has_logs = principal.require_scoped_admin("logs:read", "logs").is_ok();
    if !has_machines && !has_logs {
        principal.require_scoped_admin("machines:read", "machines")?;
    }

    let (action, resource) = if has_machines {
        ("machines:read", "machines")
    } else {
        ("logs:read", "logs")
    };

    let ov = features::get_overview_filtered(&state, |m| {
        principal
            .require_admin_with_ctx(action, resource, m.region.as_deref(), Some(&m.machine_id))
            .is_ok()
    })
    .await?;
    Ok(Json(ov))
}

async fn dashboard(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Query(query): Query<DashboardQuery>,
) -> AppResult<Json<DashboardView>> {
    principal.require_any_admin(&[
        ("subscriptions:read", "subscriptions"),
        ("users:read", "users"),
        ("machines:read", "machines"),
    ])?;
    let access = features::DashboardAccess {
        revenue: principal.has_admin_permission("subscriptions:read", "subscriptions"),
        users: principal.has_admin_permission("users:read", "users"),
        traffic: principal.has_admin_permission("machines:read", "machines"),
    };
    let view = tokio::task::spawn_blocking(move || {
        features::get_dashboard(&state, &query, access, chrono::Local::now())
    })
    .await
    .map_err(|e| {
        crate::shared::errors::AppError::internal(format!("dashboard worker failed: {e}"))
    })??;
    Ok(Json(view))
}

async fn logs(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Query(query): Query<LogListQuery>,
) -> AppResult<Json<Vec<SyncLogView>>> {
    principal.require_admin("logs:read", "logs")?;
    Ok(Json(features::list_logs(
        &state,
        query.machine_id.as_deref(),
        query.limit.unwrap_or(50),
    )?))
}
