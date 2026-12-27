use super::contracts::{CreateTicketReq, ReplyTicketReq, SetTicketStatusReq, TicketListQuery};
use super::features;
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use serde_json::json;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/portal/tickets",
            get(portal_list).post(portal_create),
        )
        .route("/api/v1/portal/tickets/{id}", get(portal_get))
        .route("/api/v1/portal/tickets/{id}/reply", post(portal_reply))
        .route("/api/v1/portal/tickets/{id}/close", post(portal_close))
        .route("/api/v1/tickets", get(admin_list))
        .route("/api/v1/tickets/{id}", get(admin_get).delete(admin_delete))
        .route("/api/v1/tickets/{id}/reply", post(admin_reply))
        .route("/api/v1/tickets/{id}/status", post(admin_set_status))
}

async fn portal_list(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(features::list_tickets(
        &state,
        Some(principal.user.id),
        None,
    )?))
}

async fn portal_create(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CreateTicketReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    let ticket = features::create_ticket(&state, principal.user.id, req)?;
    Ok((StatusCode::CREATED, Json(ticket)))
}

async fn portal_get(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(features::get_ticket(
        &state,
        id,
        Some(principal.user.id),
    )?))
}

async fn portal_reply(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<ReplyTicketReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(
        features::reply_ticket(&state, id, principal.user.id, false, req).await?,
    ))
}

async fn portal_close(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    let req = SetTicketStatusReq {
        status: "closed".to_string(),
    };
    Ok(Json(features::set_ticket_status(
        &state,
        id,
        Some(principal.user.id),
        req,
    )?))
}

async fn admin_list(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Query(query): Query<TicketListQuery>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("tickets:read", "tickets")?;
    Ok(Json(features::list_tickets(
        &state,
        None,
        query.status.as_deref(),
    )?))
}

async fn admin_get(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("tickets:read", "tickets")?;
    Ok(Json(features::get_ticket(&state, id, None)?))
}

async fn admin_reply(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<ReplyTicketReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("tickets:update", "tickets")?;
    Ok(Json(
        features::reply_ticket(&state, id, principal.user.id, true, req).await?,
    ))
}

async fn admin_set_status(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SetTicketStatusReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("tickets:update", "tickets")?;
    Ok(Json(features::set_ticket_status(&state, id, None, req)?))
}

async fn admin_delete(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("tickets:delete", "tickets")?;
    features::delete_ticket(&state, id)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}
