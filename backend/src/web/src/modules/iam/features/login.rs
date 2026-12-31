//! Checking a password, and opening the session that every way of signing in ends in.
//! Which methods exist and in what order they run (a second factor, say) is the
//! business of `modules::signin`; this module only knows users, groups and sessions.

use super::common::{build_auth_user_view, load_subject};
use super::session;
use crate::AppState;
use crate::modules::iam::contracts::AuthSessionView;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{self, EvalContext, SubjectContext};
use crate::shared::security::{hash_password, needs_rehash, verify_nothing, verify_password};
use std::net::IpAddr;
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

/// Whether an address stands for one visitor's connection. A private one is a proxy the
/// panel was not told to trust, and so everyone.
pub(super) fn is_public_ip(ip: &str) -> bool {
    match ip.parse::<IpAddr>().map(|ip| ip.to_canonical()) {
        Ok(IpAddr::V4(v4)) => {
            let shared = v4.octets()[0] == 100 && v4.octets()[1] & 0xc0 == 64;
            !(v4.is_private() || v4.is_loopback() || v4.is_link_local() || shared)
        }
        Ok(IpAddr::V6(v6)) => {
            !(v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local())
        }
        Err(_) => false,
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
    let public_ip = client_ip.filter(|ip| is_public_ip(ip));
    if state.site.load()?.login_lock {
        let allowed = state.login_limiter.attempt(&rate_key)
            && public_ip.is_none_or(|ip| state.login_ip_limiter.attempt(ip));
        if !allowed {
            return Err(AppError::too_many_requests(
                "登录失败次数过多，请 15 分钟后再试",
            ));
        }
    }
    let wrong = || AppError::unauthorized("用户名或密码错误");
    let Some(user) = state.iam.get_user_by_username(&username)? else {
        verify_nothing(password);
        return Err(wrong());
    };
    if !verify_password(password, &user.password_hash) {
        return Err(wrong());
    }
    state.login_limiter.reset(&rate_key);
    if let Some(ip) = public_ip {
        state.login_ip_limiter.forgive(ip);
    }
    if needs_rehash(&user.password_hash) {
        state.iam.set_password(user.id, &hash_password(password))?;
    }
    Ok(user)
}

/// Checks the password of someone already signed in. Wrong ones are limited like failed
/// logins, or a stolen session could be used to try them out.
pub fn confirm_password(state: &AppState, user: &UserEntity, password: &str) -> AppResult<()> {
    let key = format!("confirm:{}", user.id);
    if !state.login_limiter.attempt(&key) {
        return Err(AppError::too_many_requests(
            "密码输错次数过多，请 15 分钟后再试",
        ));
    }
    if !verify_password(password, &user.password_hash) {
        return Err(AppError::bad_request("当前密码不正确"));
    }
    state.login_limiter.reset(&key);
    Ok(())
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

    let tokens = session::start(state, user.id, target, client_ip, user_agent)?;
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
        token: tokens.access,
        expires_in: tokens.access_expires_in,
        scope: target.to_string(),
        user: auth_user,
        refresh: tokens.refresh,
    })
}

#[cfg(test)]
mod tests {
    use super::is_public_ip;

    #[test]
    fn proxies_are_not_visitors() {
        for ip in ["203.0.113.9", "2001:db8::1", "::ffff:203.0.113.9"] {
            assert!(is_public_ip(ip), "{ip}");
        }
        for ip in [
            "10.42.0.7",
            "127.0.0.1",
            "100.64.0.1",
            "::1",
            "fd00::1",
            "::ffff:10.0.0.1",
            "unknown",
        ] {
            assert!(!is_public_ip(ip), "{ip}");
        }
    }
}
