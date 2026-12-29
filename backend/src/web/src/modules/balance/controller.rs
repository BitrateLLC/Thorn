use super::contracts::*;
use super::{features, topups};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/portal/balance", get(mine))
        .route(
            "/api/v1/portal/balance/topups",
            get(my_topups).post(create_topup),
        )
        .route(
            "/api/v1/portal/balance/topups/{order_no}/cancel",
            post(my_cancel),
        )
        .route("/api/v1/balance/topups", get(all_topups))
        .route("/api/v1/balance/topups/{order_no}/confirm", post(confirm))
        .route("/api/v1/balance/topups/{order_no}/cancel", post(cancel))
        .route("/api/v1/balance/users/{id}", get(of_user).post(adjust))
}

fn may(principal: &AuthPrincipal, action: &str) -> AppResult<()> {
    principal.require_admin(action, "orders")
}

async fn mine(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<BalanceView>> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(features::view(&state, principal.user.id, false)?))
}

async fn my_topups(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<TopupView>>> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(topups::list(&state, Some(principal.user.id))?))
}

async fn create_topup(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<TopupReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    let order = topups::create(&state, &principal.user, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn my_cancel(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
) -> AppResult<Json<TopupView>> {
    principal.require_portal("portal:read", "portal")?;
    let owner = Some(principal.user.id);
    Ok(Json(topups::cancel(&state, &order_no, owner)?))
}

async fn all_topups(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<TopupView>>> {
    may(&principal, "orders:read")?;
    Ok(Json(topups::list(&state, None)?))
}

async fn confirm(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
    Json(req): Json<ConfirmTopupReq>,
) -> AppResult<Json<TopupView>> {
    may(&principal, "orders:update")?;
    Ok(Json(topups::confirm(&state, &order_no, req)?))
}

async fn cancel(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
) -> AppResult<Json<TopupView>> {
    may(&principal, "orders:update")?;
    Ok(Json(topups::cancel(&state, &order_no, None)?))
}

async fn of_user(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<BalanceView>> {
    may(&principal, "orders:read")?;
    Ok(Json(features::view(&state, id, true)?))
}

async fn adjust(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<AdjustReq>,
) -> AppResult<Json<BalanceView>> {
    may(&principal, "orders:update")?;
    features::adjust(&state, id, req, &principal.user.username)?;
    Ok(Json(features::view(&state, id, true)?))
}
