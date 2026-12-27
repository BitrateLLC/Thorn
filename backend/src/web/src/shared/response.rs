//! The one shape of every JSON answer: `{"code": 0, "message": "ok", "data": …}`. Errors
//! keep their HTTP status, repeat it as `code` and have `data: null`.
//!
//! What other programs define stays theirs: subscriptions, payment callbacks and the
//! agent's WebSocket.

use axum::body::{Body, to_bytes};
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, OptionalFromRequest, Request};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Serialize)]
struct Envelope<T> {
    code: u16,
    message: String,
    data: T,
}

/// Use in place of `axum::Json`: reads a plain JSON body, answers with `data`.
pub struct Json<T>(pub T);

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(Envelope {
            code: 0,
            message: "ok".into(),
            data: self.0,
        })
        .into_response()
    }
}

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Json<T> {
    type Rejection = JsonRejection;

    async fn from_request(req: Request, state: &S) -> Result<Self, JsonRejection> {
        let axum::Json(value) = <axum::Json<T> as FromRequest<S>>::from_request(req, state).await?;
        Ok(Self(value))
    }
}

/// `Option<Json<T>>`: `None` without a body.
impl<T: DeserializeOwned, S: Send + Sync> OptionalFromRequest<S> for Json<T> {
    type Rejection = JsonRejection;

    async fn from_request(req: Request, state: &S) -> Result<Option<Self>, JsonRejection> {
        let body = <axum::Json<T> as OptionalFromRequest<S>>::from_request(req, state).await?;
        Ok(body.map(|axum::Json(value)| Self(value)))
    }
}

pub fn error(status: StatusCode, message: impl Into<String>) -> Response {
    let body = Envelope {
        code: status.as_u16(),
        message: message.into(),
        data: (),
    };
    (status, axum::Json(body)).into_response()
}

/// Gives the errors axum answers by itself (unknown route, wrong method, a body or
/// parameter it cannot read) the common shape too.
pub async fn wrap_plain_errors(req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let api = path == "/api" || path.starts_with("/api/");
    let resp = next.run(req).await;
    let status = resp.status();
    if !api || !(status.is_client_error() || status.is_server_error()) {
        return resp;
    }
    let kind = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if kind.starts_with("application/json") {
        return resp;
    }
    let plain = kind.starts_with("text/plain");
    let (mut parts, body) = resp.into_parts();
    let text = match status {
        StatusCode::NOT_FOUND => "接口不存在".to_string(),
        StatusCode::METHOD_NOT_ALLOWED => "接口不支持这种请求方法".to_string(),
        _ => said(body, plain)
            .await
            .unwrap_or_else(|| status.canonical_reason().unwrap_or("error").to_string()),
    };
    let wrapped = error(status, text);
    // Others stay, such as `Allow` with a 405.
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::CONTENT_TYPE);
    let (new_parts, body) = wrapped.into_parts();
    parts.headers.extend(new_parts.headers);
    Response::from_parts(parts, body)
}

async fn said(body: Body, plain: bool) -> Option<String> {
    if !plain {
        return None;
    }
    let bytes = to_bytes(body, 16 * 1024).await.ok()?;
    let text = String::from_utf8_lossy(&bytes).trim().to_string();
    (!text.is_empty()).then_some(text)
}
