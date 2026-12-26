use super::contracts::{TurnstileReq, TurnstileView};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/v1/system/turnstile",
        get(get_settings).put(update_settings),
    )
}

async fn get_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<TurnstileView>> {
    principal.require_admin("system:read", "system")?;
    Ok(Json(state.turnstile.view()?))
}

async fn update_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<TurnstileReq>,
) -> AppResult<Json<TurnstileView>> {
    principal.require_admin("system:update", "system")?;
    Ok(Json(state.turnstile.update(req).await?))
}
