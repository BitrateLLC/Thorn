use super::common::{
    SESSION_TTL_SECS, SYSTEM_ADMIN_GROUP_SLUG, build_auth_user_view, load_subject,
    validate_username,
};
use crate::AppState;
use crate::modules::iam::contracts::{AuthSessionView, SetupReq};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{
    constant_time_eq, generate_session_token, hash_password, sha256_hex,
};
use chrono::Utc;
use std::sync::Mutex;

/// Serializes first-run setup so two concurrent requests cannot both create an admin.
static SETUP_LOCK: Mutex<()> = Mutex::new(());

/// Minimum length of the first administrator's password.
pub const SETUP_MIN_PASSWORD_LEN: usize = 8;

/// Optional `THORN_SETUP_TOKEN`: when set, first-run setup must present it, so a panel
/// that is reachable from the internet before its owner opens it cannot be claimed by
/// someone else.
pub(super) fn setup_token() -> Option<String> {
    std::env::var("THORN_SETUP_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Whether the panel still has no account and is waiting for first-run setup.
pub fn needs_setup(state: &AppState) -> AppResult<bool> {
    Ok(state.iam.count_users()? == 0)
}

/// Creates the first administrator on an uninitialized panel and signs it in to the
/// admin console. Refused once any account exists.
pub fn setup_admin(
    state: &AppState,
    req: SetupReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<AuthSessionView> {
    let rate_key = format!("setup:{}", client_ip.unwrap_or("unknown"));
    if !state.login_limiter.check_allowed(&rate_key) {
        return Err(AppError::too_many_requests("尝试次数过多，请稍后再试"));
    }

    let _guard = SETUP_LOCK
        .lock()
        .map_err(|_| AppError::internal("setup lock poisoned"))?;
    if !needs_setup(state)? {
        return Err(AppError::conflict("面板已完成初始化，请直接登录"));
    }
    if let Some(expected) = setup_token()
        && !constant_time_eq(req.setup_token.trim().as_bytes(), expected.as_bytes())
    {
        state.login_limiter.record_failure(&rate_key);
        return Err(AppError::forbidden("初始化令牌不正确"));
    }

    let username = validate_username(&req.username)?;
    if req.password.len() < SETUP_MIN_PASSWORD_LEN || req.password.len() > 128 {
        return Err(AppError::bad_request(format!(
            "管理员密码长度需在 {SETUP_MIN_PASSWORD_LEN}~128 个字符之间"
        )));
    }
    let display_name = match req.display_name.trim() {
        "" => "Administrator".to_string(),
        name => name.to_string(),
    };

    let group = state
        .iam
        .get_group_by_slug(SYSTEM_ADMIN_GROUP_SLUG)?
        .ok_or_else(|| AppError::internal("built-in administrators group missing"))?;
    let user = state.iam.create_user(
        &username,
        &display_name,
        req.email.trim(),
        &hash_password(&req.password),
        group.id,
        true,
        "Created during first-run setup",
    )?;
    state.login_limiter.reset(&rate_key);

    let now = Utc::now().timestamp();
    let raw_token = generate_session_token();
    let expires_at = now + SESSION_TTL_SECS;
    state.iam.create_session(
        user.id,
        &sha256_hex(&raw_token),
        "admin",
        client_ip,
        user_agent,
        expires_at,
    )?;
    state.iam.record_login(user.id, client_ip)?;

    tracing::info!(
        event = "iam.setup_admin",
        username = %user.username,
        group = %group.slug,
        ip = ?client_ip,
        "first-run setup created the initial administrator"
    );

    let subject = load_subject(state, &user, &group)?;
    let refreshed_user = state.iam.require_user(user.id)?;
    let auth_user =
        build_auth_user_view(state, &refreshed_user, &group, &subject, "admin", client_ip)?;
    Ok(AuthSessionView {
        token: raw_token,
        expires_at,
        scope: "admin".to_string(),
        user: auth_user,
    })
}
