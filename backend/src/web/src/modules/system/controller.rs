use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::iam::features::ACCESS_TTL_SECS;
use crate::modules::system::contracts::{
    DashboardQuery, DashboardView, LogListQuery, OverviewResponse, SiteSettingsView, SyncLogView,
};
use crate::modules::system::features;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::get;
use futures_util::{StreamExt, stream};
use serde_json::Value;
use std::time::Duration;
use tokio::time::{Instant, timeout_at};

/// Proxies drop connections that stay silent, and the page takes silence for a lost one.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/system/migrations", get(migrations))
        .route("/api/v1/overview", get(overview))
        .route("/api/v1/dashboard", get(dashboard))
        .route("/api/v1/logs", get(logs))
        .route("/api/v1/events", get(events))
        .route(
            "/api/v1/system/site",
            get(site_settings).put(update_site_settings),
        )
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

/// Server-sent events: the kinds of things that changed, as a JSON list, for as long as an
/// access token lasts. The page then connects again with a new one.
async fn events(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    let shown = [
        ("nodes:read", "nodes"),
        ("logs:read", "logs"),
        ("machines:read", "machines"),
        ("idc:read", "idc"),
    ];
    let mut allowed = Ok(());
    for (action, resource) in shown {
        allowed = principal.require_scoped_admin(action, resource);
        if allowed.is_ok() {
            break;
        }
    }
    allowed?;

    let end = Instant::now() + Duration::from_secs(ACCESS_TTL_SECS as u64);
    // Lets the page know that it hears of every change from here on.
    let open = stream::iter([Ok(Event::default().event("open").data("open"))]);
    let changes = stream::unfold(state.live.subscribe(), move |mut changes| async move {
        let topics = timeout_at(end, changes.next()).await.ok()??;
        Some((Event::default().json_data(topics), changes))
    });
    let events = Sse::new(open.chain(changes)).keep_alive(KeepAlive::new().interval(KEEP_ALIVE));
    // Nginx would hold the messages back otherwise.
    Ok(([("x-accel-buffering", "no")], events))
}

async fn dashboard(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Query(query): Query<DashboardQuery>,
) -> AppResult<Json<DashboardView>> {
    // The dashboard shows aggregates only, so it has its own permission instead of
    // borrowing the data permissions of users, orders and machines.
    principal.require_admin("dashboard:read", "dashboard")?;
    let view = tokio::task::spawn_blocking(move || {
        features::get_dashboard(&state, &query, chrono::Local::now())
    })
    .await
    .map_err(|e| {
        crate::shared::errors::AppError::internal(format!("dashboard worker failed: {e}"))
    })??;
    Ok(Json(view))
}

async fn site_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<SiteSettingsView>> {
    principal.require_admin("system:read", "system")?;
    Ok(Json(features::get_site_settings(&state)?))
}

async fn update_site_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(body): Json<SiteSettingsView>,
) -> AppResult<Json<SiteSettingsView>> {
    principal.require_admin("system:update", "system")?;
    Ok(Json(features::update_site_settings(&state, body)?))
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
