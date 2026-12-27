use super::contracts::{
    CodeReq, EmailLoginReq, EmailLoginSendReq, HandoffReq, MfaReq, PasskeyLoginOptionsView,
    PasskeyLoginReq, PasskeyRegisterOptionsView, PasskeyRegisterReq, PasskeyView, PasswordLoginReq,
    RecoveryCodesView, SecurityView, SigninMethodsView, SigninReply, SigninSettings,
    SigninSettingsView, TargetReq, TotpEnableReq, TotpSetupView, UserSigninView, WidgetReq,
};
use super::external::{self, BROWSER_COOKIE, Started};
use super::{Intent, email_code, flow, passkeys, profile, second_factor, settings};
use crate::AppState;
use crate::modules::iam::contracts::EmailCodeSentView;
use crate::modules::iam::extractor::{AuthPrincipal, extract_client_ip};
use crate::modules::iam::features::{check_password, parse_target};
use crate::modules::turnstile::HumanCheck;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{Extensions, HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{delete, get, post};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::net::SocketAddr;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Signing in
        .route("/api/v1/auth/methods", get(methods))
        .route("/api/v1/auth/login", post(password_login))
        .route("/api/v1/auth/mfa", post(second_step))
        .route("/api/v1/auth/email-login/code", post(email_login_code))
        .route("/api/v1/auth/email-login", post(email_login))
        .route("/api/v1/auth/passkey/options", post(passkey_login_options))
        .route("/api/v1/auth/passkey/login", post(passkey_login))
        .route("/api/v1/auth/external/{code}/start", post(external_start))
        .route(
            "/api/v1/auth/external/{code}/callback",
            get(external_callback),
        )
        .route("/api/v1/auth/external/{code}/widget", post(external_widget))
        .route("/api/v1/auth/handoff", post(handoff))
        // The signed-in user's own sign-in methods
        .route("/api/v1/auth/security", get(security))
        .route(
            "/api/v1/auth/security/passkeys/options",
            post(passkey_register_options),
        )
        .route("/api/v1/auth/security/passkeys", post(passkey_register))
        .route(
            "/api/v1/auth/security/passkeys/{id}",
            delete(passkey_remove),
        )
        .route(
            "/api/v1/auth/security/identities/{code}/start",
            post(link_start),
        )
        .route("/api/v1/auth/security/identities/{id}", delete(unlink))
        .route("/api/v1/auth/security/totp/setup", post(totp_setup))
        .route("/api/v1/auth/security/totp/enable", post(totp_enable))
        .route("/api/v1/auth/security/totp/disable", post(totp_disable))
        .route(
            "/api/v1/auth/security/totp/recovery-codes",
            post(totp_recovery_codes),
        )
        // Admin
        .route("/api/v1/users/signin", get(users_overview))
        .route("/api/v1/users/{id}/totp", delete(admin_reset_totp))
        .route(
            "/api/v1/system/signin",
            get(get_settings).put(update_settings),
        )
}

struct Client {
    ip: Option<String>,
    agent: Option<String>,
    browser: Option<String>,
}

fn client(state: &AppState, extensions: &Extensions, headers: &HeaderMap) -> Client {
    let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let browser = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == BROWSER_COOKIE)
        .map(|(_, v)| v.to_string());
    Client {
        ip: extract_client_ip(headers, peer, state.trust_proxy),
        agent: headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned),
        browser,
    }
}

fn worker_failed(e: tokio::task::JoinError) -> AppError {
    AppError::internal(format!("auth worker failed: {e}"))
}

async fn methods(State(state): State<AppState>) -> AppResult<Json<SigninMethodsView>> {
    Ok(Json(settings::methods(&state)?))
}

async fn password_login(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    _: HumanCheck,
    Json(req): Json<PasswordLoginReq>,
) -> AppResult<Json<SigninReply>> {
    let c = client(&state, &extensions, &headers);
    // Password hashing is slow on purpose; keep it off the async workers.
    let reply = tokio::task::spawn_blocking(move || {
        let target = parse_target(&req.target)?;
        let user = check_password(&state, &req.username, &req.password, c.ip.as_deref())?;
        flow::finish(
            &state,
            &user,
            target,
            "password",
            false,
            c.ip.as_deref(),
            c.agent.as_deref(),
        )
    })
    .await
    .map_err(worker_failed)??;
    Ok(Json(reply))
}

async fn second_step(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<MfaReq>,
) -> AppResult<Json<SigninReply>> {
    let c = client(&state, &extensions, &headers);
    Ok(Json(flow::complete_second_factor(
        &state,
        req,
        c.ip.as_deref(),
        c.agent.as_deref(),
    )?))
}

async fn email_login_code(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    _: HumanCheck,
    Json(req): Json<EmailLoginSendReq>,
) -> AppResult<Json<EmailCodeSentView>> {
    let c = client(&state, &extensions, &headers);
    Ok(Json(
        email_code::send(&state, &req.account, c.ip.as_deref()).await?,
    ))
}

async fn email_login(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<EmailLoginReq>,
) -> AppResult<Json<SigninReply>> {
    let c = client(&state, &extensions, &headers);
    Ok(Json(email_code::login(
        &state,
        req,
        c.ip.as_deref(),
        c.agent.as_deref(),
    )?))
}

async fn passkey_login_options(
    State(state): State<AppState>,
) -> AppResult<Json<PasskeyLoginOptionsView>> {
    Ok(Json(passkeys::login_options(&state)?))
}

async fn passkey_login(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<PasskeyLoginReq>,
) -> AppResult<Json<SigninReply>> {
    let c = client(&state, &extensions, &headers);
    Ok(Json(passkeys::login(
        &state,
        req,
        c.ip.as_deref(),
        c.agent.as_deref(),
    )?))
}

/// The start view, with the cookie that ties the callback to this browser.
fn started(s: Started) -> AppResult<Response> {
    let cookie = format!(
        "{BROWSER_COOKIE}={}; Path=/api/v1/auth; Max-Age=600; HttpOnly; SameSite=Lax{}",
        s.browser,
        if s.secure { "; Secure" } else { "" }
    );
    let cookie = HeaderValue::from_str(&cookie).map_err(|e| AppError::internal(e.to_string()))?;
    let mut resp = Json(s.view).into_response();
    resp.headers_mut().append(header::SET_COOKIE, cookie);
    Ok(resp)
}

async fn external_start(
    State(state): State<AppState>,
    Path(code): Path<String>,
    Json(req): Json<TargetReq>,
) -> AppResult<Response> {
    let target = parse_target(&req.target)?;
    started(external::start(&state, &code, Intent::Login { target }).await?)
}

async fn external_callback(
    State(state): State<AppState>,
    Path(code): Path<String>,
    Query(params): Query<BTreeMap<String, String>>,
    extensions: Extensions,
    headers: HeaderMap,
) -> Redirect {
    let c = client(&state, &extensions, &headers);
    let to = external::callback(
        &state,
        &code,
        params,
        c.browser.as_deref(),
        c.ip.as_deref(),
        c.agent.as_deref(),
    )
    .await;
    Redirect::to(&to)
}

async fn external_widget(
    State(state): State<AppState>,
    Path(code): Path<String>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<WidgetReq>,
) -> AppResult<Json<SigninReply>> {
    let c = client(&state, &extensions, &headers);
    Ok(Json(
        external::widget(
            &state,
            &code,
            req,
            c.browser.as_deref(),
            c.ip.as_deref(),
            c.agent.as_deref(),
        )
        .await?,
    ))
}

async fn handoff(
    State(state): State<AppState>,
    Json(req): Json<HandoffReq>,
) -> AppResult<Json<SigninReply>> {
    Ok(Json(external::handoff(&state, &req.handoff)?))
}

async fn security(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<SecurityView>> {
    Ok(Json(profile::security(&state, &principal)?))
}

async fn passkey_register_options(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<PasskeyRegisterOptionsView>> {
    Ok(Json(passkeys::registration_options(&state, &principal)?))
}

async fn passkey_register(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<PasskeyRegisterReq>,
) -> AppResult<Json<PasskeyView>> {
    Ok(Json(passkeys::register(&state, &principal, req)?))
}

async fn passkey_remove(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    passkeys::remove(&state, &principal, id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn link_start(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let intent = Intent::Link {
        user_id: principal.user.id,
    };
    started(external::start(&state, &code, intent).await?)
}

async fn unlink(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    profile::unlink(&state, &principal, id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn totp_setup(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<TotpSetupView>> {
    Ok(Json(second_factor::begin_setup(&state, &principal)?))
}

async fn totp_enable(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<TotpEnableReq>,
) -> AppResult<Json<RecoveryCodesView>> {
    Ok(Json(second_factor::enable(&state, &principal, req)?))
}

async fn totp_disable(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CodeReq>,
) -> AppResult<Json<Value>> {
    second_factor::disable(&state, &principal, &req.code)?;
    Ok(Json(json!({ "ok": true })))
}

async fn totp_recovery_codes(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CodeReq>,
) -> AppResult<Json<RecoveryCodesView>> {
    Ok(Json(second_factor::regenerate_codes(
        &state, &principal, &req.code,
    )?))
}

async fn users_overview(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<UserSigninView>>> {
    principal.require_admin("users:read", "users")?;
    Ok(Json(profile::overview(&state)?))
}

async fn admin_reset_totp(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("users:update", "users")?;
    second_factor::admin_reset(&state, &principal, id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn get_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<SigninSettingsView>> {
    principal.require_admin("system:read", "system")?;
    Ok(Json(settings::get_settings(&state)?))
}

async fn update_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SigninSettings>,
) -> AppResult<Json<SigninSettingsView>> {
    principal.require_admin("system:update", "system")?;
    Ok(Json(settings::update_settings(&state, req)?))
}
