use crate::AppState;
use crate::modules::iam::contracts::{
    AuthConfigView, AuthSessionView, AuthUserView, BindEmailCodeReq, CreateGroupReq,
    CreatePermissionReq, CreateUserReq, EmailCodeSentView, EvaluatePbacReq, LoginReq,
    PermissionGroupView, PermissionView, PortalSummaryView, RegisterReq, ResetPasswordReq,
    SendEmailCodeReq, SetupReq, UpdateGroupReq, UpdateProfileReq, UpdateUserReq, UserView,
};
use crate::modules::iam::extractor::{AuthPrincipal, extract_client_ip};
use crate::modules::iam::features;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::EvalDecision;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{Extensions, HeaderMap, StatusCode, header};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::net::SocketAddr;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Public & session auth
        .route("/api/v1/auth/config", get(auth_config))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/register", post(register))
        .route("/api/v1/auth/setup", post(setup))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/profile", put(update_profile))
        .route("/api/v1/auth/email-code", post(send_email_code))
        .route("/api/v1/auth/profile/email-code", post(send_bind_code))
        .route("/api/v1/auth/reset-password", post(reset_password))
        // Frontend portal
        .route("/api/v1/portal/summary", get(portal_summary))
        // Admin IAM: Users
        .route("/api/v1/users", get(list_users).post(create_user))
        .route("/api/v1/users/{id}", put(update_user).delete(delete_user))
        // Admin IAM: Permission Groups (PBAC)
        .route("/api/v1/groups", get(list_groups).post(create_group))
        .route(
            "/api/v1/groups/{id}",
            put(update_group).delete(delete_group),
        )
        // Admin IAM: Atomic Permissions & PBAC Simulator
        .route(
            "/api/v1/permissions",
            get(list_permissions).post(create_permission),
        )
        .route("/api/v1/permissions/{id}", delete(delete_permission))
        .route("/api/v1/pbac/evaluate", post(evaluate_pbac))
}

async fn auth_config(State(state): State<AppState>) -> AppResult<Json<AuthConfigView>> {
    Ok(Json(features::get_auth_config(&state)?))
}

async fn setup(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<SetupReq>,
) -> AppResult<(StatusCode, Json<AuthSessionView>)> {
    let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let ip = extract_client_ip(&headers, peer, state.trust_proxy);
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);
    let session = tokio::task::spawn_blocking(move || {
        features::setup_admin(&state, req, ip.as_deref(), ua.as_deref())
    })
    .await
    .map_err(|e| AppError::internal(format!("auth worker failed: {e}")))??;
    Ok((StatusCode::CREATED, Json(session)))
}

async fn login(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<LoginReq>,
) -> AppResult<Json<AuthSessionView>> {
    let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let ip = extract_client_ip(&headers, peer, state.trust_proxy);
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);
    let session = tokio::task::spawn_blocking(move || {
        features::login(&state, req, ip.as_deref(), ua.as_deref())
    })
    .await
    .map_err(|e| AppError::internal(format!("auth worker failed: {e}")))??;
    Ok(Json(session))
}

async fn register(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<RegisterReq>,
) -> AppResult<(StatusCode, Json<AuthSessionView>)> {
    let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let ip = extract_client_ip(&headers, peer, state.trust_proxy);
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);
    let created = tokio::task::spawn_blocking(move || {
        features::register(&state, req, ip.as_deref(), ua.as_deref())
    })
    .await
    .map_err(|e| AppError::internal(format!("auth worker failed: {e}")))??;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn logout(State(state): State<AppState>, principal: AuthPrincipal) -> AppResult<Json<Value>> {
    features::logout(&state, &principal)?;
    Ok(Json(json!({ "ok": true })))
}

async fn me(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<AuthUserView>> {
    Ok(Json(features::get_me(&state, &principal)?))
}

async fn update_profile(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<UpdateProfileReq>,
) -> AppResult<Json<AuthUserView>> {
    let updated =
        tokio::task::spawn_blocking(move || features::update_my_profile(&state, &principal, req))
            .await
            .map_err(|e| AppError::internal(format!("auth worker failed: {e}")))??;
    Ok(Json(updated))
}

async fn send_email_code(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<SendEmailCodeReq>,
) -> AppResult<Json<EmailCodeSentView>> {
    let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let ip = extract_client_ip(&headers, peer, state.trust_proxy);
    Ok(Json(
        features::send_email_code(&state, req, ip.as_deref()).await?,
    ))
}

async fn send_bind_code(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<BindEmailCodeReq>,
) -> AppResult<Json<EmailCodeSentView>> {
    let ip = principal.client_ip.clone();
    Ok(Json(
        features::send_bind_code(&state, &principal, &req.email, ip.as_deref()).await?,
    ))
}

async fn reset_password(
    State(state): State<AppState>,
    Json(req): Json<ResetPasswordReq>,
) -> AppResult<Json<Value>> {
    tokio::task::spawn_blocking(move || features::reset_password(&state, req))
        .await
        .map_err(|e| AppError::internal(format!("auth worker failed: {e}")))??;
    Ok(Json(json!({ "ok": true })))
}

async fn portal_summary(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<PortalSummaryView>> {
    Ok(Json(
        features::get_portal_summary(&state, &principal).await?,
    ))
}

async fn list_users(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<UserView>>> {
    // Granting a subscription means picking a user, so that also lists users.
    principal.require_any_admin(&[
        ("users:read", "users"),
        ("subscriptions:create", "subscriptions"),
    ])?;
    Ok(Json(features::list_users(&state)?))
}

async fn create_user(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CreateUserReq>,
) -> AppResult<(StatusCode, Json<UserView>)> {
    principal.require_admin("users:create", "users")?;
    let created =
        tokio::task::spawn_blocking(move || features::create_user(&state, &principal, req))
            .await
            .map_err(|e| AppError::internal(format!("auth worker failed: {e}")))??;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_user(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<UpdateUserReq>,
) -> AppResult<Json<UserView>> {
    principal.require_admin("users:update", "users")?;
    let prev_enabled = state.iam.get_user(id)?.map(|u| u.enabled);
    let state_for_blocking = state.clone();
    let updated = tokio::task::spawn_blocking(move || {
        features::update_user(&state_for_blocking, &principal, id, req)
    })
    .await
    .map_err(|e| AppError::internal(format!("auth worker failed: {e}")))??;
    if prev_enabled != Some(updated.enabled) {
        let _ = crate::modules::subscriptions::projection::sync_online_node_users(
            &state,
            None,
            if updated.enabled {
                "user re-enabled"
            } else {
                "user disabled"
            },
        )
        .await;
    }
    Ok(Json(updated))
}

async fn delete_user(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("users:delete", "users")?;
    features::delete_user(&state, &principal, id)?;
    let _ = crate::modules::subscriptions::projection::sync_online_node_users(
        &state,
        None,
        "user deleted",
    )
    .await;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn list_groups(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<PermissionGroupView>>> {
    // The user editor needs the group list to assign a group.
    principal.require_any_admin(&[
        ("groups:read", "groups"),
        ("users:create", "users"),
        ("users:update", "users"),
    ])?;
    Ok(Json(features::list_groups(&state)?))
}

async fn create_group(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CreateGroupReq>,
) -> AppResult<(StatusCode, Json<PermissionGroupView>)> {
    principal.require_admin("groups:create", "groups")?;
    Ok((
        StatusCode::CREATED,
        Json(features::create_group(&state, req)?),
    ))
}

async fn update_group(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<UpdateGroupReq>,
) -> AppResult<Json<PermissionGroupView>> {
    principal.require_admin("groups:update", "groups")?;
    Ok(Json(features::update_group(&state, id, req)?))
}

async fn delete_group(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("groups:delete", "groups")?;
    features::delete_group(&state, id)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn list_permissions(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<PermissionView>>> {
    principal.require_admin("groups:read", "groups")?;
    Ok(Json(features::list_permissions(&state)?))
}

async fn create_permission(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CreatePermissionReq>,
) -> AppResult<(StatusCode, Json<PermissionView>)> {
    principal.require_admin("groups:create", "groups")?;
    Ok((
        StatusCode::CREATED,
        Json(features::create_permission(&state, req)?),
    ))
}

async fn delete_permission(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("groups:delete", "groups")?;
    features::delete_permission(&state, id)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn evaluate_pbac(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<EvaluatePbacReq>,
) -> AppResult<Json<EvalDecision>> {
    principal.require_admin("groups:read", "groups")?;
    Ok(Json(features::evaluate_pbac(&state, req)?))
}
