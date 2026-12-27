use super::contracts::{PaymentSettingsView, UpdatePaymentSettingsReq};
use super::features;
use super::gateway::{WebhookReply, WebhookRequest};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, Method, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/system/payments",
            get(get_settings).put(update_settings),
        )
        // 支付平台的异步通知；易支付等用 GET，其余用 POST
        .route(
            "/api/v1/payments/webhook/{channel}",
            get(webhook).post(webhook),
        )
}

async fn get_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<PaymentSettingsView>> {
    principal.require_admin("system:read", "system")?;
    Ok(Json(features::get_settings(&state)?))
}

async fn update_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(body): Json<UpdatePaymentSettingsReq>,
) -> AppResult<Json<PaymentSettingsView>> {
    principal.require_admin("system:update", "system")?;
    Ok(Json(features::update_settings(&state, body)?))
}

async fn webhook(
    State(state): State<AppState>,
    Path(channel): Path<String>,
    method: Method,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Response> {
    let request = WebhookRequest {
        method: method.to_string(),
        query: query.unwrap_or_default(),
        headers: headers
            .iter()
            .filter_map(|(k, v)| {
                v.to_str()
                    .ok()
                    .map(|v| (k.as_str().to_ascii_lowercase(), v.to_string()))
            })
            .collect(),
        body: body.to_vec(),
    };
    Ok(
        match features::handle_webhook(&state, &channel, request).await? {
            WebhookReply::Json(v) => axum::Json(v).into_response(),
            WebhookReply::Text(t) => {
                ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], t).into_response()
            }
        },
    )
}
