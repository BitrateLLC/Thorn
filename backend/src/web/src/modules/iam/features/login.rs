use super::common::{build_auth_user_view, load_subject, session_expiry};
use crate::AppState;
use crate::modules::iam::contracts::{AuthSessionView, LoginReq};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{self, EvalContext};
use crate::shared::security::{generate_session_token, sha256_hex, verify_password};
use chrono::Utc;

pub fn login(
    state: &AppState,
    req: LoginReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<AuthSessionView> {
    let username = req.username.trim().to_ascii_lowercase();
    if username.is_empty() || req.password.is_empty() {
        return Err(AppError::bad_request("请输入用户名和密码"));
    }
    let target = match req.target.trim().to_ascii_lowercase().as_str() {
        "admin" => "admin",
        "" | "portal" => "portal",
        other => {
            return Err(AppError::bad_request(format!(
                "invalid login target '{other}' (expected 'portal' or 'admin')"
            )));
        }
    };

    let rate_key = format!("{}:{}", client_ip.unwrap_or("unknown"), username);
    let lock = state.site.load()?.login_lock;
    if lock && !state.login_limiter.check_allowed(&rate_key) {
        return Err(AppError::too_many_requests("登录失败次数过多，请稍后再试"));
    }

    let user = match state.iam.get_user_by_username(&username)? {
        Some(u) => u,
        None => {
            state.login_limiter.record_failure(&rate_key);
            return Err(AppError::unauthorized("用户名或密码错误"));
        }
    };
    if !verify_password(&req.password, &user.password_hash) {
        state.login_limiter.record_failure(&rate_key);
        return Err(AppError::unauthorized("用户名或密码错误"));
    }
    state.login_limiter.reset(&rate_key);

    if !user.enabled {
        return Err(AppError::forbidden("该账户已被禁用，请联系管理员"));
    }

    let group = state.iam.require_group(user.group_id)?;
    if !group.enabled {
        return Err(AppError::forbidden("所属权限组已被禁用，请联系管理员"));
    }

    let subject = load_subject(state, &user, &group)?;
    if target == "admin" {
        let decision = pbac::evaluate(
            &subject,
            &EvalContext {
                action: "admin:read",
                resource: "admin",
                scope: Some("admin"),
                client_ip,
                ..Default::default()
            },
        );
        if !decision.allowed {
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
    } else {
        let decision = pbac::evaluate(
            &subject,
            &EvalContext {
                action: "portal:read",
                resource: "portal",
                scope: Some("portal"),
                client_ip,
                ..Default::default()
            },
        );
        if !decision.allowed {
            return Err(AppError::forbidden("当前权限组未授权访问前台门户"));
        }
    }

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
