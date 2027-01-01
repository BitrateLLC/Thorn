//! Proof that whoever holds a session is the account's owner, asked for before it adds
//! another way in: a passkey, a linked account, an authenticator app, a new email or an API key. A
//! stolen session ends sometime; what it could add would not.

use super::contracts::Proof;
use super::second_factor;
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::iam::features::confirm_password;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;

/// A session this young is proof itself. It is also the only one for accounts whose owner
/// signs in through a provider and has no password.
const FRESH_SECS: i64 = 10 * 60;

/// What [`require`] will ask of this session.
pub fn needed(state: &AppState, principal: &AuthPrincipal) -> AppResult<Proof> {
    let started = state.iam.session_started_at(principal.session_id)?;
    if started.is_some_and(|at| Utc::now().timestamp() - at < FRESH_SECS) {
        Ok(Proof::None)
    } else if second_factor::enabled(state, principal.user.id)? {
        Ok(Proof::Code)
    } else {
        Ok(Proof::Password)
    }
}

/// Fails unless the session is fresh or `proof` is the user's two-step code or, without
/// two-step verification, their password. Checking a password is slow on purpose.
fn check(state: &AppState, principal: &AuthPrincipal, proof: &str) -> AppResult<()> {
    let missing = proof.trim().is_empty();
    match needed(state, principal)? {
        Proof::None => Ok(()),
        Proof::Code if missing => Err(AppError::bad_request("请输入两步验证码，确认是本人操作")),
        Proof::Code if second_factor::check(state, principal.user.id, proof.trim())? => Ok(()),
        Proof::Code => Err(AppError::bad_request("验证码不正确")),
        Proof::Password if missing => Err(AppError::bad_request(
            "请输入当前密码，确认是本人操作。没有密码时请退出后重新登录再试",
        )),
        Proof::Password => confirm_password(state, &principal.user, proof),
    }
}

/// [`check`], off the async workers.
pub async fn require(state: &AppState, principal: &AuthPrincipal, proof: String) -> AppResult<()> {
    let (state, principal) = (state.clone(), principal.clone());
    tokio::task::spawn_blocking(move || check(&state, &principal, &proof))
        .await
        .map_err(|e| AppError::internal(format!("auth worker failed: {e}")))?
}
