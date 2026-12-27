use super::contracts::{
    AnnouncementView, Audience, PublishedAnnouncementView, SaveAnnouncementReq,
};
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
        .route("/api/v1/public/announcements", get(public_list))
        .route("/api/v1/portal/announcements", get(portal_list))
        .route("/api/v1/announcements", get(list).post(create))
        .route("/api/v1/announcements/{id}", put(update).delete(remove))
}

async fn public_list(
    State(state): State<AppState>,
) -> AppResult<Json<Vec<PublishedAnnouncementView>>> {
    Ok(Json(features::list_published(&state, Audience::All)?))
}

async fn portal_list(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<PublishedAnnouncementView>>> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(features::list_published(&state, Audience::Users)?))
}

async fn list(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<AnnouncementView>>> {
    principal.require_admin("announcements:read", "announcements")?;
    Ok(Json(features::list(&state)?))
}

async fn create(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveAnnouncementReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("announcements:create", "announcements")?;
    Ok((StatusCode::CREATED, Json(features::create(&state, req)?)))
}

async fn update(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveAnnouncementReq>,
) -> AppResult<Json<AnnouncementView>> {
    principal.require_admin("announcements:update", "announcements")?;
    Ok(Json(features::update(&state, id, req)?))
}

async fn remove(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("announcements:delete", "announcements")?;
    features::delete(&state, id)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}
