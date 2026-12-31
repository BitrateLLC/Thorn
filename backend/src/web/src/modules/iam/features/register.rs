use super::common::{validate_password, validate_username};
use super::email_code::{
    CodePurpose, check_register_domain, consume_email_code, normalize_email,
    register_email_required,
};
use super::login::is_public_ip;
use super::register_group::register_group;
use crate::AppState;
use crate::modules::iam::contracts::{AuthSessionView, RegisterReq};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{AttemptLimiter, hash_password};
use std::net::IpAddr;

/// A registration counted against its address.
struct Attempt<'a> {
    limiter: &'a AttemptLimiter,
    key: String,
}

impl Attempt<'_> {
    /// No account came of it.
    fn forgive(&self) {
        self.limiter.forgive(&self.key);
    }
}

/// The addresses one visitor can pick from: providers hand out IPv6 by the /64.
fn network(ip: &str) -> String {
    match ip.parse::<IpAddr>().map(|ip| ip.to_canonical()) {
        Ok(IpAddr::V6(v6)) => {
            let s = v6.segments();
            format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
        }
        Ok(v4) => v4.to_string(),
        Err(_) => ip.to_string(),
    }
}

/// Limits how fast accounts can be made with nothing else in the way.
fn count_registration<'a>(state: &'a AppState, client_ip: Option<&str>) -> AppResult<Attempt<'a>> {
    let attempt = match client_ip.filter(|ip| is_public_ip(ip)) {
        Some(ip) => Attempt {
            limiter: &state.register_limiter,
            key: network(ip),
        },
        None => Attempt {
            limiter: &state.register_proxied_limiter,
            key: String::new(),
        },
    };
    if !attempt.limiter.attempt(&attempt.key) {
        tracing::warn!(event = "iam.register_limited", ip = ?client_ip, "too many registrations");
        return Err(AppError::too_many_requests("注册过于频繁，请稍后再试"));
    }
    Ok(attempt)
}

pub fn register(
    state: &AppState,
    req: RegisterReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<AuthSessionView> {
    if !state.registration_open()? {
        return Err(AppError::forbidden(
            "当前已关闭公开注册，请联系管理员创建账户",
        ));
    }
    if super::needs_setup(state)? {
        return Err(AppError::forbidden("面板尚未初始化，请先创建管理员账户"));
    }
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    let display_name = if req.display_name.trim().is_empty() {
        username.clone()
    } else {
        req.display_name.trim().to_string()
    };
    let verify_email = register_email_required(state);
    let email = if verify_email {
        let email = normalize_email(&req.email)?;
        if state.iam.email_in_use(&email, None)? {
            return Err(AppError::conflict("该邮箱已被其他账户使用"));
        }
        email
    } else {
        req.email.trim().to_string()
    };
    check_register_domain(state, &email)?;

    if state.iam.get_user_by_username(&username)?.is_some() {
        return Err(AppError::conflict(format!("用户名 '{username}' 已被占用")));
    }
    let attempt = count_registration(state, client_ip)?;
    // Last check before creating the account, so other mistakes do not burn the code.
    if verify_email {
        consume_email_code(state, CodePurpose::Register, &email, None, &req.email_code)
            .inspect_err(|_| attempt.forgive())?;
    }

    let member_group = register_group(state)?;

    let pw_hash = hash_password(&req.password);
    let user = state.iam.create_user(
        &username,
        &display_name,
        &email,
        &pw_hash,
        member_group.id,
        true,
        "",
    )?;
    if verify_email {
        state.iam.mark_email_verified(user.id, &email)?;
    }

    super::login::open_session(state, &user, "portal", "register", client_ip, user_agent)
}
