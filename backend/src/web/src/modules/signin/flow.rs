//! Where every way of signing in ends: the second factor if the user has one, then the
//! session.

use super::contracts::{MfaReq, SigninReply};
use super::{Pending, busy, second_factor};
use crate::AppState;
use crate::modules::iam::features::{admit, open_session};
use crate::shared::errors::{AppError, AppResult};
use std::time::Duration;
use thorn_data::entities::UserEntity;

const SECOND_FACTOR_TTL: Duration = Duration::from_secs(300);
const SECOND_FACTOR_ATTEMPTS: u8 = 5;

/// `user` proved who they are with `method`. `strong` methods (passkeys, which check
/// possession and the user's PIN or biometrics at once) skip the second factor.
pub fn finish(
    state: &AppState,
    user: &UserEntity,
    target: &'static str,
    method: &str,
    strong: bool,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<SigninReply> {
    // Refuse disabled accounts before asking them for anything more.
    admit(state, user, target, client_ip)?;
    if !strong && second_factor::enabled(state, user.id)? {
        let ticket = state
            .signin
            .pending
            .insert(
                Pending::SecondFactor {
                    user_id: user.id,
                    target,
                    method: method.to_string(),
                    attempts: 0,
                },
                SECOND_FACTOR_TTL,
            )
            .ok_or_else(busy)?;
        return Ok(SigninReply::SecondFactor {
            mfa_ticket: ticket,
            mfa_expires_in: SECOND_FACTOR_TTL.as_secs(),
        });
    }
    Ok(SigninReply::Session(Box::new(open_session(
        state, user, target, method, client_ip, user_agent,
    )?)))
}

/// The second step: a code from the authenticator app, or a recovery code.
pub fn complete_second_factor(
    state: &AppState,
    req: MfaReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<SigninReply> {
    let expired = || AppError::unauthorized("两步验证已过期，请重新登录");
    let (user_id, target, method) = state
        .signin
        .pending
        .update(&req.ticket, |p| match p {
            Pending::SecondFactor {
                user_id,
                target,
                method,
                ..
            } => (true, Some((*user_id, *target, method.clone()))),
            _ => (false, None),
        })
        .flatten()
        .ok_or_else(expired)?;

    if !second_factor::check(state, user_id, &req.code)? {
        state.signin.pending.update(&req.ticket, |p| match p {
            Pending::SecondFactor { attempts, .. } => {
                *attempts += 1;
                (*attempts < SECOND_FACTOR_ATTEMPTS, ())
            }
            _ => (false, ()),
        });
        return Err(AppError::unauthorized("验证码不正确"));
    }
    // Used up: the same ticket cannot open a second session.
    state.signin.pending.take(&req.ticket).ok_or_else(expired)?;
    let user = state.iam.require_user(user_id)?;
    Ok(SigninReply::Session(Box::new(open_session(
        state,
        &user,
        target,
        &format!("{method}+totp"),
        client_ip,
        user_agent,
    )?)))
}
