//! Checking a password, and opening the session that every way of signing in ends in.
//! Which methods exist and in what order they run (a second factor, say) is the
//! business of `modules::signin`; this module only knows users, groups and sessions.

use super::common::{build_auth_user_view, load_subject, session_expiry};
use crate::AppState;
use crate::modules::iam::contracts::AuthSessionView;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{self, EvalContext, SubjectContext};
use crate::shared::security::{generate_session_token, sha256_hex, verify_password};
use chrono::Utc;
use thorn_data::entities::{PermissionGroupEntity, UserEntity};

/// `"portal"` (the default) or `"admin"`.
pub fn parse_target(raw: &str) -> AppResult<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "admin" => Ok("admin"),
        "" | "portal" => Ok("portal"),
        other => Err(AppError::bad_request(format!(
            "invalid login target '{other}' (expected 'portal' or 'admin')"
        ))),
    }
}

/// The user a username and password belong to. Failures count per address and
/// username when the site locks logins after repeated failures.
pub fn check_password(
    state: &AppState,
    username: &str,
    password: &str,
    client_ip: Option<&str>,
) -> AppResult<UserEntity> {
    let username = username.trim().to_ascii_lowercase();
    if username.is_empty() || password.is_empty() {
        return Err(AppError::bad_request("请输入用户名和密码"));
    }
    let rate_key = format!("{}:{}", client_ip.unwrap_or("unknown"), username);
    let lock = state.site.load()?.login_lock;
    if lock && !state.login_limiter.check_allowed(&rate_key) {
        return Err(AppError::too_many_requests("登录失败次数过多，请稍后再试"));
    }
    let user = state
        .iam
        .get_user_by_username(&username)?
        .filter(|user| verify_password(password, &user.password_hash));
    let Some(user) = user else {
        state.login_limiter.record_failure(&rate_key);
        return Err(AppError::unauthorized("用户名或密码错误"));
    };
    state.login_limiter.reset(&rate_key);
    Ok(user)
}

/// Whether `user` may sign in at `target` now: the account and its group are enabled
/// and the group's policies let it in.
pub fn admit(
    state: &AppState,
    user: &UserEntity,
    target: &'static str,
    client_ip: Option<&str>,
) -> AppResult<(PermissionGroupEntity, SubjectContext)> {
    if !user.enabled {
        return Err(AppError::forbidden("该账户已被禁用，请联系管理员"));
    }
    let group = state.iam.require_group(user.group_id)?;
    if !group.enabled {
        return Err(AppError::forbidden("所属权限组已被禁用，请联系管理员"));
    }
    let subject = load_subject(state, user, &group)?;
    let (action, resource) = if target == "admin" {
        ("admin:read", "admin")
    } else {
        ("portal:read", "portal")
    };
    let decision = pbac::evaluate(
        &subject,
        &EvalContext {
            action,
            resource,
            scope: Some(target),
            client_ip,
            ..Default::default()
        },
    );
    if !decision.allowed {
        if target == "admin" {
            tracing::warn!(
                event = "iam.admin_login_denied",
                username = %user.username,
                group = %group.slug,
                is_admin = group.is_admin,
                reason = %decision.reason,
                "blocked non-admin login attempt to admin console"
            );
            return Err(AppError::forbidden(
                "仅管理员权限组且具备后台登录策略的账户可登录管理后台",
            ));
        }
        return Err(AppError::forbidden("当前权限组未授权访问前台门户"));
    }
    Ok((group, subject))
}

/// Opens a session for `user` at `target`, after [`admit`] lets it in. `method` names
/// how the user proved who they are, for the log.
pub fn open_session(
    state: &AppState,
    user: &UserEntity,
    target: &'static str,
    method: &str,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<AuthSessionView> {
    let (group, subject) = admit(state, user, target, client_ip)?;

    let now = Utc::now().timestamp();
    let _ = state.iam.purge_expired_sessions(now);
    let raw_token = generate_session_token();
    let token_hash = sha256_hex(&raw_token);
    let expires_at = session_expiry(state, now)?;
    state.iam.create_session(
        user.id,
        &token_hash,
        target,
        client_ip,
        user_agent,
        expires_at,
    )?;
    state.iam.record_login(user.id, client_ip)?;

    tracing::info!(
        event = "iam.login",
        username = %user.username,
        group = %group.slug,
        scope = target,
        method,
        ip = ?client_ip,
        "user logged in"
    );

    let refreshed_user = state.iam.require_user(user.id)?;
    let auth_user =
        build_auth_user_view(state, &refreshed_user, &group, &subject, target, client_ip)?;
    Ok(AuthSessionView {
        token: raw_token,
        expires_at,
        scope: target.to_string(),
        user: auth_user,
    })
}
