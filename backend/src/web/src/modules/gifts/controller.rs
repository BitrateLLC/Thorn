use super::contracts::*;
use super::{admin, discount, redeem};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use serde_json::json;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/portal/gifts", get(mine))
        .route("/api/v1/portal/gifts/preview", post(preview))
        .route("/api/v1/portal/gifts/redeem", post(redeem_card))
        .route("/api/v1/portal/gifts/quote", post(quote))
        .route("/api/v1/gifts", get(list).post(create))
        .route("/api/v1/gifts/lookup", post(lookup))
        .route("/api/v1/gifts/{id}", put(update).delete(remove))
        .route("/api/v1/gifts/{id}/uses", get(uses))
        .route("/api/v1/gifts/{id}/cards", get(cards).post(issue_more))
        .route("/api/v1/gifts/{id}/cards/{card_id}/void", post(void_card))
}

/// Discounts have the permissions coupons had. Other cards are worth money by themselves.
fn may(principal: &AuthPrincipal, action: &str, effect: &Effect) -> AppResult<()> {
    let resource = match effect {
        Effect::Discount(_) => "coupons",
        Effect::Balance { .. } | Effect::TrafficReset { .. } => "gifts",
    };
    principal.require_admin(&format!("{resource}:{action}"), resource)
}

fn may_look(principal: &AuthPrincipal) -> AppResult<()> {
    principal.require_admin("coupons:read", "coupons")
}

async fn list(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<GiftView>>> {
    may_look(&principal)?;
    Ok(Json(admin::list(&state)?))
}

async fn create(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveGiftReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "create", &req.effect)?;
    let issued = admin::create(&state, req, &principal.user.username)?;
    Ok((StatusCode::CREATED, Json(issued)))
}

async fn update(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveGiftReq>,
) -> AppResult<Json<GiftView>> {
    may(&principal, "update", &admin::get(&state, id)?.effect)?;
    let actor = &principal.user.username;
    Ok(Json(admin::update(&state, id, req, actor)?))
}

async fn remove(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "delete", &admin::get(&state, id)?.effect)?;
    admin::delete(&state, id, &principal.user.username)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn uses(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Query(q): Query<PageQuery>,
) -> AppResult<Json<UsePage>> {
    may_look(&principal)?;
    Ok(Json(admin::uses(&state, id, q.page)?))
}

async fn cards(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Query(q): Query<CardQuery>,
) -> AppResult<Json<CardPage>> {
    may_look(&principal)?;
    Ok(Json(admin::cards(&state, id, &q)?))
}

async fn issue_more(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<IssueReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "create", &admin::get(&state, id)?.effect)?;
    let actor = &principal.user.username;
    let issued = admin::issue_more(&state, id, req.count, actor)?;
    Ok((StatusCode::CREATED, Json(issued)))
}

async fn void_card(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, card_id)): Path<(i64, i64)>,
) -> AppResult<Json<CardView>> {
    may(&principal, "update", &admin::get(&state, id)?.effect)?;
    let actor = &principal.user.username;
    Ok(Json(admin::void_card(&state, id, card_id, actor)?))
}

async fn lookup(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<LookupReq>,
) -> AppResult<Json<LookupView>> {
    may_look(&principal)?;
    Ok(Json(admin::lookup(&state, &req.code)?))
}

async fn mine(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<MineView>> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(redeem::mine(&state, principal.user.id)?))
}

async fn preview(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<PreviewReq>,
) -> AppResult<Json<PreviewView>> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(redeem::preview(&state, principal.user.id, &req.code)?))
}

async fn redeem_card(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<RedeemReq>,
) -> AppResult<Json<RedeemedView>> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(redeem::redeem(&state, &principal.user, req)?))
}

async fn quote(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<QuoteReq>,
) -> AppResult<Json<QuoteView>> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(discount::quote_plan(&state, principal.user.id, req)?))
}
