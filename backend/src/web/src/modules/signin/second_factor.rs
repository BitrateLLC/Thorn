//! Two-step verification with an authenticator app, and the recovery codes for when the
//! phone is lost.

use super::contracts::{RecoveryCodesView, TotpEnableReq, TotpSetupView};
use super::{Pending, busy, totp};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::iam::features::require_manageable_user;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use std::time::Duration;

const SETUP_TTL: Duration = Duration::from_secs(600);

pub fn enabled(state: &AppState, user_id: i64) -> AppResult<bool> {
    Ok(state.signin.repo.get_totp(user_id)?.is_some())
}

/// Whether `code` is the user's current authenticator code or an unused recovery code.
/// Either works once. Wrong ones count against the user, wherever they are entered.
pub fn check(state: &AppState, user_id: i64, code: &str) -> AppResult<bool> {
    let key = user_id.to_string();
    if !state.signin.code_limiter.attempt(&key) {
        return Err(AppError::too_many_requests(
            "验证码输错次数过多，请 15 分钟后再试",
        ));
    }
    let ok = matches_code(state, user_id, code)?;
    if ok {
        state.signin.code_limiter.reset(&key);
    }
    Ok(ok)
}

fn matches_code(state: &AppState, user_id: i64, code: &str) -> AppResult<bool> {
    let Some(row) = state.signin.repo.get_totp(user_id)? else {
        return Ok(false);
    };
    if let Some(step) = totp::verify(&row.secret, code, Utc::now().timestamp(), row.last_step) {
        return state.signin.repo.use_totp_step(user_id, step);
    }
    let hash = totp::recovery_hash(code);
    if row.recovery_codes.contains(&hash) {
        let left: Vec<String> = row
            .recovery_codes
            .iter()
            .filter(|h| **h != hash)
            .cloned()
            .collect();
        return state
            .signin
            .repo
            .use_recovery_code(user_id, &row.recovery_codes, &left);
    }
    Ok(false)
}

fn new_codes() -> (Vec<String>, Vec<String>) {
    let codes = totp::new_recovery_codes();
    let hashes = codes.iter().map(|c| totp::recovery_hash(c)).collect();
    (codes, hashes)
}

/// A new secret to scan. Nothing changes until [`enable`] gets a code from it.
pub fn begin_setup(state: &AppState, principal: &AuthPrincipal) -> AppResult<TotpSetupView> {
    if enabled(state, principal.user.id)? {
        return Err(AppError::conflict("已经开启了两步验证，如需更换请先关闭"));
    }
    let secret = totp::new_secret();
    let issuer = state.site.load()?.site_name;
    let issuer = if issuer.trim().is_empty() {
        "Thorn".to_string()
    } else {
        issuer
    };
    let otpauth_url = totp::otpauth_url(&issuer, &principal.user.username, &secret);
    let qr_svg = totp::qr_svg(&otpauth_url).unwrap_or_default();
    let setup_id = state
        .signin
        .pending
        .insert(
            Pending::TotpSetup {
                user_id: principal.user.id,
                secret: secret.clone(),
            },
            SETUP_TTL,
        )
        .ok_or_else(busy)?;
    Ok(TotpSetupView {
        setup_id,
        secret,
        otpauth_url,
        qr_svg,
    })
}

/// Turns two-step verification on once the app shows the right code.
pub fn enable(
    state: &AppState,
    principal: &AuthPrincipal,
    req: TotpEnableReq,
) -> AppResult<RecoveryCodesView> {
    let expired = || AppError::bad_request("设置已过期，请重新扫码");
    let secret = state
        .signin
        .pending
        .update(&req.setup_id, |p| match p {
            Pending::TotpSetup { user_id, secret } if *user_id == principal.user.id => {
                (true, Some(secret.clone()))
            }
            _ => (true, None),
        })
        .flatten()
        .ok_or_else(expired)?;
    let Some(step) = totp::verify(&secret, &req.code, Utc::now().timestamp(), 0) else {
        return Err(AppError::bad_request(
            "验证码不正确，请确认手机时间准确后重试",
        ));
    };
    state
        .signin
        .pending
        .take(&req.setup_id)
        .ok_or_else(expired)?;
    if enabled(state, principal.user.id)? {
        return Err(AppError::conflict("已经开启了两步验证"));
    }
    let (codes, hashes) = new_codes();
    state
        .signin
        .repo
        .save_totp(principal.user.id, &secret, &hashes)?;
    state.signin.repo.use_totp_step(principal.user.id, step)?;
    tracing::info!(event = "signin.totp_enabled", username = %principal.user.username, "two-step verification enabled");
    Ok(RecoveryCodesView {
        recovery_codes: codes,
    })
}

fn require_code(state: &AppState, principal: &AuthPrincipal, code: &str) -> AppResult<()> {
    if !enabled(state, principal.user.id)? {
        return Err(AppError::bad_request("还没有开启两步验证"));
    }
    if !check(state, principal.user.id, code)? {
        return Err(AppError::bad_request("验证码不正确"));
    }
    Ok(())
}

/// Turns it off, with a current code so a session left open is not enough.
pub fn disable(state: &AppState, principal: &AuthPrincipal, code: &str) -> AppResult<()> {
    require_code(state, principal, code)?;
    state.signin.repo.delete_totp(principal.user.id)?;
    tracing::info!(event = "signin.totp_disabled", username = %principal.user.username, "two-step verification disabled");
    Ok(())
}

pub fn regenerate_codes(
    state: &AppState,
    principal: &AuthPrincipal,
    code: &str,
) -> AppResult<RecoveryCodesView> {
    require_code(state, principal, code)?;
    let (codes, hashes) = new_codes();
    state
        .signin
        .repo
        .set_recovery_codes(principal.user.id, &hashes)?;
    Ok(RecoveryCodesView {
        recovery_codes: codes,
    })
}

/// An admin turns it off for a user who lost both phone and recovery codes.
pub fn admin_reset(state: &AppState, actor: &AuthPrincipal, user_id: i64) -> AppResult<()> {
    let user = require_manageable_user(state, actor, user_id)?;
    if state.signin.repo.delete_totp(user.id)? {
        tracing::warn!(
            event = "signin.totp_reset",
            username = %user.username,
            by = %actor.user.username,
            "two-step verification reset by an admin"
        );
    }
    Ok(())
}
