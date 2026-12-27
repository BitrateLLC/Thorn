use super::contracts::{
    NotificationSettingsView, TestMailReq, TestTelegramReq, UpdateNotificationSettingsReq,
};
use super::features;
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/system/notifications",
            get(get_settings).put(update_settings),
        )
        .route("/api/v1/system/notifications/test-mail", post(test_mail))
        .route(
            "/api/v1/system/notifications/test-telegram",
            post(test_telegram),
        )
}

async fn get_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<NotificationSettingsView>> {
    principal.require_admin("system:read", "system")?;
    Ok(Json(features::get_settings(&state)?))
}

async fn update_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(body): Json<UpdateNotificationSettingsReq>,
) -> AppResult<Json<NotificationSettingsView>> {
    principal.require_admin("system:update", "system")?;
    Ok(Json(features::update_settings(&state, body)?))
}

async fn test_mail(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(body): Json<TestMailReq>,
) -> AppResult<Json<Value>> {
    principal.require_admin("system:update", "system")?;
    features::send_test_mail(&state, body).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn test_telegram(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(body): Json<TestTelegramReq>,
) -> AppResult<Json<Value>> {
    principal.require_admin("system:update", "system")?;
    features::send_test_telegram(&state, body).await?;
    Ok(Json(json!({ "ok": true })))
}
