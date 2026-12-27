use super::contracts::{
    Audience, AudienceOptions, CampaignActionReq, CampaignView, LogQuery, MailContent, MailLogPage,
    MailTemplateView, SaveCampaignReq, SaveTemplateReq, SendTestReq, SetSubscribedReq,
    SubscriberView, TemplatesView,
};
use super::{campaigns, outbox, subscribers, templates};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect};
use axum::routing::{get, post, put};
use serde_json::{Value, json};

const RESOURCE: &str = "mail";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/mail/campaigns",
            get(list_campaigns).post(create_campaign),
        )
        .route(
            "/api/v1/mail/campaigns/{id}",
            put(update_campaign).delete(delete_campaign),
        )
        .route("/api/v1/mail/campaigns/{id}/actions", post(act_on_campaign))
        .route("/api/v1/mail/audience", get(audience_options))
        .route("/api/v1/mail/audience/count", post(count_audience))
        .route(
            "/api/v1/mail/templates",
            get(list_templates).post(create_template),
        )
        .route(
            "/api/v1/mail/templates/{id}",
            put(update_template).delete(delete_template),
        )
        .route(
            "/api/v1/mail/system-templates/{code}",
            put(save_system_template).delete(restore_system_template),
        )
        .route("/api/v1/mail/test", post(send_test))
        .route("/api/v1/mail/log", get(log))
        .route(
            "/api/v1/public/mail/subscribers/{token}",
            get(get_subscriber).put(set_subscribed),
        )
        .route(
            "/api/v1/public/mail/unsubscribe/{token}",
            get(unsubscribe_page).post(unsubscribe_in_one_click),
        )
}

async fn list_campaigns(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<CampaignView>>> {
    principal.require_admin("mail:read", RESOURCE)?;
    Ok(Json(campaigns::list(&state)?))
}

async fn create_campaign(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveCampaignReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("mail:create", RESOURCE)?;
    Ok((StatusCode::CREATED, Json(campaigns::create(&state, req)?)))
}

async fn update_campaign(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveCampaignReq>,
) -> AppResult<Json<CampaignView>> {
    principal.require_admin("mail:update", RESOURCE)?;
    Ok(Json(campaigns::update(&state, id, req)?))
}

async fn delete_campaign(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("mail:delete", RESOURCE)?;
    campaigns::delete(&state, id)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn act_on_campaign(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<CampaignActionReq>,
) -> AppResult<Json<CampaignView>> {
    principal.require_admin("mail:update", RESOURCE)?;
    Ok(Json(campaigns::act(&state, id, req)?))
}

async fn audience_options(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<AudienceOptions>> {
    principal.require_admin("mail:read", RESOURCE)?;
    Ok(Json(campaigns::audience_options(&state)?))
}

async fn count_audience(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(audience): Json<Audience>,
) -> AppResult<Json<Value>> {
    principal.require_admin("mail:read", RESOURCE)?;
    let count = campaigns::count_audience(&state, audience)?;
    Ok(Json(json!({ "count": count })))
}

async fn list_templates(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<TemplatesView>> {
    principal.require_admin("mail:read", RESOURCE)?;
    Ok(Json(templates::list(&state)?))
}

async fn create_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveTemplateReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("mail:create", RESOURCE)?;
    Ok((StatusCode::CREATED, Json(templates::create(&state, req)?)))
}

async fn update_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveTemplateReq>,
) -> AppResult<Json<MailTemplateView>> {
    principal.require_admin("mail:update", RESOURCE)?;
    Ok(Json(templates::update(&state, id, req)?))
}

async fn delete_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("mail:delete", RESOURCE)?;
    templates::delete(&state, id)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn save_system_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(code): Path<String>,
    Json(content): Json<MailContent>,
) -> AppResult<Json<TemplatesView>> {
    principal.require_admin("mail:update", RESOURCE)?;
    templates::save_system(&state, &code, content)?;
    Ok(Json(templates::list(&state)?))
}

async fn restore_system_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(code): Path<String>,
) -> AppResult<Json<TemplatesView>> {
    principal.require_admin("mail:update", RESOURCE)?;
    templates::restore_system(&state, &code)?;
    Ok(Json(templates::list(&state)?))
}

async fn send_test(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SendTestReq>,
) -> AppResult<Json<Value>> {
    principal.require_admin("mail:update", RESOURCE)?;
    outbox::send_test(&state, req).await?;
    Ok(Json(json!({ "sent": true })))
}

async fn log(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Query(query): Query<LogQuery>,
) -> AppResult<Json<MailLogPage>> {
    principal.require_admin("mail:read", RESOURCE)?;
    Ok(Json(state.mail.repo.log(&query)?))
}

async fn get_subscriber(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> AppResult<Json<SubscriberView>> {
    Ok(Json(subscribers::get(&state, &token)?))
}

async fn set_subscribed(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Json(req): Json<SetSubscribedReq>,
) -> AppResult<Json<SubscriberView>> {
    Ok(Json(subscribers::set(&state, &token, req.subscribed)?))
}

/// For mail programs that open the address of the unsubscribe header instead of posting to
/// it. Opening it changes nothing, since link scanners do that too.
async fn unsubscribe_page(Path(token): Path<String>) -> Redirect {
    let token: String = token
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    Redirect::to(&subscribers::page_url("", &token))
}

async fn unsubscribe_in_one_click(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> AppResult<Json<SubscriberView>> {
    Ok(Json(subscribers::set(&state, &token, false)?))
}
