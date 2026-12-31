//! One-time email verification codes for registering, binding a new email, resetting
//! a forgotten password and signing in without one.

use super::common::validate_password;
use crate::AppState;
use crate::modules::iam::contracts::{EmailCodeSentView, ResetPasswordReq, SendEmailCodeReq};
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::mail::templates::SystemMail;
use crate::modules::notify::contracts::NotificationSettings;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{hash_password, sha256_hex};
use chrono::Utc;
use rand::Rng;
use thorn_data::entities::UserEntity;

/// How long a code stays valid.
const CODE_TTL_SECS: i64 = 10 * 60;
/// Wait before another code can be sent to the same address for the same purpose.
pub const RESEND_COOLDOWN_SECS: i64 = 60;
/// At most this many codes to one address per hour.
const MAX_PER_EMAIL_HOURLY: i64 = 5;
/// At most this many codes requested from one IP per hour.
const MAX_PER_IP_HOURLY: i64 = 10;
/// Wrong guesses allowed before a code is void.
const MAX_ATTEMPTS: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodePurpose {
    Register,
    Bind,
    Reset,
    Login,
}

impl CodePurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Register => "register",
            Self::Bind => "bind",
            Self::Reset => "reset",
            Self::Login => "login",
        }
    }

    fn action(self) -> &'static str {
        match self {
            Self::Register => "注册账户",
            Self::Bind => "绑定邮箱",
            Self::Reset => "重置密码",
            Self::Login => "登录",
        }
    }
}

/// Whether mail can be sent at all (mail settings are enabled).
pub fn mail_enabled(state: &AppState) -> bool {
    state
        .notify
        .repo()
        .load()
        .map(|s| s.mail.enabled)
        .unwrap_or(false)
}

/// Whether registering needs a confirmed email.
pub fn register_email_required(state: &AppState) -> bool {
    state
        .notify
        .repo()
        .load()
        .map(|s| s.mail.enabled && s.mail.verify_register)
        .unwrap_or(false)
}

/// Checks an address someone wants to register with against the domains the site allows.
/// With any set, registering without an email is refused too.
pub fn check_register_domain(state: &AppState, email: &str) -> AppResult<()> {
    let allowed = state.site.load()?.register_email_domains;
    if allowed.is_empty() {
        return Ok(());
    }
    let domain = email.trim().rsplit_once('@').map(|(_, domain)| domain);
    if domain.is_some_and(|d| allowed.iter().any(|a| a.eq_ignore_ascii_case(d))) {
        return Ok(());
    }
    Err(AppError::bad_request(
        "本站不支持使用这个邮箱注册，请更换邮箱",
    ))
}

/// Lower-cases and checks an address.
pub fn normalize_email(raw: &str) -> AppResult<String> {
    let email = raw.trim().to_ascii_lowercase();
    if email.is_empty() {
        return Err(AppError::bad_request("请填写邮箱"));
    }
    if email.len() > 254 || email.parse::<lettre::Address>().is_err() {
        return Err(AppError::bad_request("邮箱格式不正确"));
    }
    Ok(email)
}

/// `a***@example.com`, for telling users where a code went without revealing it whole.
pub fn mask_email(email: &str) -> String {
    match email.split_once('@') {
        Some((local, domain)) => {
            let first: String = local.chars().take(1).collect();
            format!("{first}***@{domain}")
        }
        None => "***".to_string(),
    }
}

fn code_hash(purpose: CodePurpose, email: &str, code: &str) -> String {
    sha256_hex(&format!("{}:{email}:{code}", purpose.as_str()))
}

fn settings_with_mail(state: &AppState) -> AppResult<NotificationSettings> {
    let settings = state.notify.repo().load()?;
    if !settings.mail.enabled {
        return Err(AppError::bad_request("站点未开启邮件发送，请联系管理员"));
    }
    Ok(settings)
}

/// Finds the account a code is for: by username, or by email when exactly one account uses
/// it. `None` when there is no such account or it cannot receive mail.
fn code_target(state: &AppState, account: &str) -> AppResult<Option<UserEntity>> {
    let account = account.trim();
    if account.is_empty() {
        return Err(AppError::bad_request("请填写用户名或邮箱"));
    }
    let user = if account.contains('@') {
        let mut users = state.iam.get_users_by_email(account)?;
        if users.len() == 1 { users.pop() } else { None }
    } else {
        state
            .iam
            .get_user_by_username(&account.to_ascii_lowercase())?
    };
    Ok(user.filter(|u| u.enabled && !u.email.trim().is_empty()))
}

fn check_ip_limit(state: &AppState, ip: &str, now: i64) -> AppResult<()> {
    if state.iam.count_email_codes_from(ip, now - 3600)? >= MAX_PER_IP_HOURLY {
        return Err(AppError::too_many_requests(
            "请求验证码过于频繁，请稍后再试",
        ));
    }
    Ok(())
}

/// Checks the send limits, then records and mails a new code. `client_ip` is `None` when
/// the request was already counted against its address.
async fn issue(
    state: &AppState,
    settings: &NotificationSettings,
    purpose: CodePurpose,
    email: &str,
    user_id: Option<i64>,
    client_ip: Option<&str>,
) -> AppResult<EmailCodeSentView> {
    let now = Utc::now().timestamp();
    let iam = &state.iam;
    if let Some(last) = iam.last_email_code_at(purpose.as_str(), email)? {
        let wait = last + RESEND_COOLDOWN_SECS - now;
        if wait > 0 {
            return Err(AppError::too_many_requests(format!(
                "验证码已发送，请 {wait} 秒后再试"
            )));
        }
    }
    if iam.count_email_codes_to(email, now - 3600)? >= MAX_PER_EMAIL_HOURLY {
        return Err(AppError::too_many_requests(
            "该邮箱请求验证码过于频繁，请一小时后再试",
        ));
    }
    if let Some(ip) = client_ip {
        check_ip_limit(state, ip, now)?;
    }

    let code = format!("{:06}", rand::rng().random_range(0..1_000_000u32));
    let id = iam.insert_email_code(
        purpose.as_str(),
        email,
        user_id,
        &code_hash(purpose, email, &code),
        client_ip.unwrap_or(""),
        now,
        now + CODE_TTL_SECS,
    )?;

    let vars = [
        ("site", state.notify.sender_name(settings)),
        ("action", purpose.action().to_string()),
        ("code", code),
        ("minutes", (CODE_TTL_SECS / 60).to_string()),
    ];
    if let Err(e) = state
        .mail
        .send_system(&settings.mail, SystemMail::Code, email, user_id, &vars)
        .await
    {
        // Not sent, so it should not count against the limits either.
        let _ = iam.delete_email_code(id);
        tracing::warn!(
            event = "notify.code_mail_failed",
            purpose = purpose.as_str(),
            error = %e,
            "verification code email failed"
        );
        return Err(AppError::bad_request(
            "验证码邮件发送失败，请稍后再试或联系管理员",
        ));
    }
    let _ = iam.purge_email_codes(now - 86_400);
    Ok(EmailCodeSentView {
        message: format!("验证码已发送到 {}", mask_email(email)),
        cooldown: RESEND_COOLDOWN_SECS,
    })
}

/// Public: a code for registering or for resetting a password.
pub async fn send_email_code(
    state: &AppState,
    req: SendEmailCodeReq,
    client_ip: Option<&str>,
) -> AppResult<EmailCodeSentView> {
    let ip = client_ip.unwrap_or("unknown");
    match req.purpose.trim() {
        "register" => {
            if !state.registration_open()? {
                return Err(AppError::forbidden("当前已关闭公开注册"));
            }
            let settings = settings_with_mail(state)?;
            if !settings.mail.verify_register {
                return Err(AppError::bad_request("注册无需验证邮箱"));
            }
            let email = normalize_email(&req.email)?;
            check_register_domain(state, &email)?;
            if state.iam.email_in_use(&email, None)? {
                return Err(AppError::conflict("该邮箱已被其他账户使用"));
            }
            issue(
                state,
                &settings,
                CodePurpose::Register,
                &email,
                None,
                Some(ip),
            )
            .await
        }
        "reset" => {
            let settings = settings_with_mail(state)?;
            send_to_account(state, settings, CodePurpose::Reset, &req.account, ip)
        }
        other => Err(AppError::bad_request(format!(
            "unknown code purpose '{other}' (expected 'register' or 'reset')"
        ))),
    }
}

const SENT_IF_EXISTS: &str =
    "如果该账户存在且绑定了邮箱，验证码已发送。邮箱绑定了多个账户时请改用用户名";

/// A code to the email of `account` (a username or an email). Answers the same, and as
/// fast, whether or not there is such an account, so this cannot be used to find out which
/// exist. That goes for a code that was not sent too: the log has the reason.
fn send_to_account(
    state: &AppState,
    settings: NotificationSettings,
    purpose: CodePurpose,
    account: &str,
    ip: &str,
) -> AppResult<EmailCodeSentView> {
    let target = code_target(state, account)?;
    let now = Utc::now().timestamp();
    check_ip_limit(state, ip, now)?;
    state
        .iam
        .insert_email_code(purpose.as_str(), "", None, "", ip, now, now)?;
    if let Some(user) = target {
        let state = state.clone();
        tokio::spawn(async move {
            let email = user.email.trim().to_ascii_lowercase();
            if let Err(e) = issue(&state, &settings, purpose, &email, Some(user.id), None).await {
                tracing::info!(
                    event = "iam.code_not_sent",
                    purpose = purpose.as_str(),
                    username = %user.username,
                    reason = %e,
                    "no verification code was sent"
                );
            }
        });
    }
    Ok(EmailCodeSentView {
        message: SENT_IF_EXISTS.to_string(),
        cooldown: RESEND_COOLDOWN_SECS,
    })
}

/// A code for signing in without a password, mailed to the account.
pub fn send_login_code(
    state: &AppState,
    account: &str,
    client_ip: Option<&str>,
) -> AppResult<EmailCodeSentView> {
    let settings = settings_with_mail(state)?;
    send_to_account(
        state,
        settings,
        CodePurpose::Login,
        account,
        client_ip.unwrap_or("unknown"),
    )
}

/// The account a code was mailed to, using the code up. Every wrong code gets the same
/// answer: tries left would tell that the account exists.
fn redeem(
    state: &AppState,
    purpose: CodePurpose,
    account: &str,
    code: &str,
) -> AppResult<UserEntity> {
    if !mail_enabled(state) {
        return Err(AppError::bad_request("站点未开启邮件发送，请联系管理员"));
    }
    if code.trim().is_empty() {
        return Err(AppError::bad_request("请填写邮箱验证码"));
    }
    let invalid = || AppError::bad_request("验证码不正确或已过期，请重新获取");
    let user = code_target(state, account)?.ok_or_else(invalid)?;
    consume_email_code(state, purpose, &user.email, Some(user.id), code).map_err(|e| match e {
        AppError::BadRequest(_) => invalid(),
        other => other,
    })?;
    state.iam.mark_email_verified(user.id, &user.email)?;
    Ok(user)
}

/// The account a sign-in code was mailed to, using the code up.
pub fn verify_login_code(state: &AppState, account: &str, code: &str) -> AppResult<UserEntity> {
    redeem(state, CodePurpose::Login, account, code)
}

/// Signed in: a code sent to the new address the user wants to bind.
pub async fn send_bind_code(
    state: &AppState,
    principal: &AuthPrincipal,
    email: &str,
    client_ip: Option<&str>,
) -> AppResult<EmailCodeSentView> {
    principal.require_portal("profile:update", "profile")?;
    let settings = settings_with_mail(state)?;
    let email = normalize_email(email)?;
    if email == principal.user.email.trim().to_ascii_lowercase() {
        return Err(AppError::bad_request("这已经是当前绑定的邮箱"));
    }
    if state.iam.email_in_use(&email, Some(principal.user.id))? {
        return Err(AppError::conflict("该邮箱已被其他账户使用"));
    }
    issue(
        state,
        &settings,
        CodePurpose::Bind,
        &email,
        Some(principal.user.id),
        Some(client_ip.unwrap_or("unknown")),
    )
    .await
}

/// Checks a code and uses it up. Wrong guesses count towards [`MAX_ATTEMPTS`].
pub fn consume_email_code(
    state: &AppState,
    purpose: CodePurpose,
    email: &str,
    user_id: Option<i64>,
    code: &str,
) -> AppResult<()> {
    let code = code.trim();
    if code.is_empty() {
        return Err(AppError::bad_request("请填写邮箱验证码"));
    }
    let email = email.trim().to_ascii_lowercase();
    let invalid = || AppError::bad_request("验证码不正确或已过期，请重新获取");
    let Some(row) = state
        .iam
        .latest_email_code(purpose.as_str(), &email, user_id)?
    else {
        return Err(invalid());
    };
    let now = Utc::now().timestamp();
    if row.consumed || row.expires_at < now {
        return Err(invalid());
    }
    // Counted before looking at the code, or guesses sent all at once would not be.
    if !state.iam.count_email_code_attempt(row.id, MAX_ATTEMPTS)? {
        return Err(AppError::bad_request("验证码错误次数过多，请重新获取"));
    }
    if row.code_hash != code_hash(purpose, &email, code) {
        let left = MAX_ATTEMPTS - row.attempts - 1;
        return Err(AppError::bad_request(if left > 0 {
            format!("验证码不正确，还可以再试 {left} 次")
        } else {
            "验证码错误次数过多，请重新获取".to_string()
        }));
    }
    if !state.iam.consume_email_code(row.id, now)? {
        return Err(invalid());
    }
    Ok(())
}

/// Sets a new password with a code mailed to the account, signs it out everywhere and
/// removes its passkeys: someone else may have added one.
pub fn reset_password(state: &AppState, req: ResetPasswordReq) -> AppResult<()> {
    validate_password(&req.password)?;
    let user = redeem(state, CodePurpose::Reset, &req.account, &req.code)?;
    state
        .iam
        .set_password(user.id, &hash_password(&req.password))?;
    state.iam.delete_passkeys_for_user(user.id)?;
    state.iam.delete_sessions_for_user(user.id)?;
    tracing::info!(
        event = "iam.password_reset",
        username = %user.username,
        "password reset with an email code"
    );
    Ok(())
}
