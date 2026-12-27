//! What a signed-in browser holds: an access token for its requests, good for a few
//! minutes and kept in memory only, and a refresh token in a cookie scripts cannot read,
//! which it trades for the next access token.
//!
//! Refresh tokens change as they are used. One that comes back after it was replaced has
//! been copied, so its whole session ends, whoever holds the newer one.

use super::common::{build_auth_user_view, load_account};
use crate::AppState;
use crate::modules::iam::contracts::AuthSessionView;
use crate::modules::iam::extractor::parse_bearer_token;
use crate::modules::iam::repositories::NewSession;
use crate::shared::cookies;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{
    constant_time_eq, generate_access_token, hmac_sha256, random_hex, sha256_hex,
};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;
use chrono::Utc;

const COOKIE: &str = "thorn_refresh";
pub const ACCESS_TTL_SECS: i64 = 15 * 60;
/// How long a refresh token stays before it is replaced, and how long the replaced one is
/// still taken: tabs refresh at the same time, and answers get lost.
const ROTATION_SECS: i64 = 60;

/// The refresh token for the browser's cookie.
#[derive(Debug, Clone)]
pub struct RefreshToken {
    family: String,
    secret: String,
    max_age: i64,
}

#[derive(Debug, Clone)]
pub struct Tokens {
    pub access: String,
    pub access_expires_in: i64,
    pub refresh: RefreshToken,
}

fn session_secs(state: &AppState) -> AppResult<i64> {
    Ok(i64::from(state.site.load()?.session_days) * 86_400)
}

fn new_access_token(state: &AppState, session_id: i64, now: i64) -> AppResult<String> {
    let token = generate_access_token();
    state
        .iam
        .add_access_token(session_id, &sha256_hex(&token), now + ACCESS_TTL_SECS)?;
    Ok(token)
}

pub(super) fn start(
    state: &AppState,
    user_id: i64,
    scope: &str,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<Tokens> {
    let now = Utc::now().timestamp();
    let _ = state.iam.purge_expired_sessions(now);
    let max_age = session_secs(state)?;
    let (family, secret) = (random_hex(16), random_hex(32));
    let id = state.iam.create_session(&NewSession {
        user_id,
        scope,
        family_hash: &sha256_hex(&family),
        refresh_hash: &sha256_hex(&secret),
        rotation_key: &random_hex(32),
        ip_addr: client_ip,
        user_agent,
        expires_at: now + max_age,
    })?;
    Ok(Tokens {
        access: new_access_token(state, id, now)?,
        access_expires_in: ACCESS_TTL_SECS,
        refresh: RefreshToken {
            family,
            secret,
            max_age,
        },
    })
}

/// The refresh token of a request, as (family, secret).
fn presented(headers: &HeaderMap) -> Option<(&str, &str)> {
    cookies::get(headers, COOKIE)?.split_once('.')
}

/// Trades the refresh token in the cookie for a new access token. Using the panel keeps
/// the session alive.
pub fn refresh(
    state: &AppState,
    headers: &HeaderMap,
    client_ip: Option<&str>,
) -> AppResult<AuthSessionView> {
    let gone = || AppError::unauthorized("登录已过期，请重新登录");
    if !cookies::same_origin(headers) {
        return Err(AppError::forbidden("只能从面板自己的页面刷新登录"));
    }
    let (family, secret) = presented(headers).ok_or_else(gone)?;
    let family_hash = sha256_hex(family);
    let hash = sha256_hex(secret);
    let now = Utc::now().timestamp();

    let mut session = state
        .iam
        .get_session_by_family(&family_hash)?
        .ok_or_else(gone)?;
    if session.expires_at <= now {
        state.iam.delete_session(session.id)?;
        return Err(gone());
    }
    let (user, group, subject) = load_account(state, session.user_id)?;

    // Made from the old one, so whoever asks twice gets the same answer.
    let next = to_hex(&hmac_sha256(
        session.rotation_key.as_bytes(),
        secret.as_bytes(),
    ));
    let is = |stored: &str| constant_time_eq(stored.as_bytes(), hash.as_bytes());
    if is(&session.refresh_hash) && now - session.rotated_at >= ROTATION_SECS {
        state.iam.rotate_refresh_token(
            session.id,
            &hash,
            &sha256_hex(&next),
            now,
            now + session_secs(state)?,
        )?;
        // Ours or that of another tab which was faster.
        session = state
            .iam
            .get_session_by_family(&family_hash)?
            .ok_or_else(gone)?;
    }
    let secret = if is(&session.refresh_hash) {
        secret.to_string()
    } else if session.previous_hash.as_deref().is_some_and(is)
        && now - session.rotated_at <= ROTATION_SECS
    {
        next
    } else {
        state.iam.delete_session(session.id)?;
        tracing::warn!(
            event = "iam.refresh_token_reused",
            username = %user.username,
            scope = %session.scope,
            ip = ?client_ip,
            "a refresh token came back after it was replaced; the session is closed"
        );
        return Err(gone());
    };

    Ok(AuthSessionView {
        token: new_access_token(state, session.id, now)?,
        expires_in: ACCESS_TTL_SECS,
        user: build_auth_user_view(state, &user, &group, &subject, &session.scope, client_ip)?,
        refresh: RefreshToken {
            family: family.to_string(),
            secret,
            max_age: session.expires_at - now,
        },
        scope: session.scope,
    })
}

/// Ends the session of the cookie and that of the access token, usually the same one.
pub fn logout(state: &AppState, headers: &HeaderMap) -> AppResult<()> {
    if let Some((family, _)) = presented(headers).filter(|_| cookies::same_origin(headers))
        && let Some(s) = state.iam.get_session_by_family(&sha256_hex(family))?
    {
        state.iam.delete_session(s.id)?;
    }
    let now = Utc::now().timestamp();
    if let Some(token) = parse_bearer_token(headers)
        && let Some(s) = state
            .iam
            .get_session_by_access_token(&sha256_hex(token), now)?
    {
        state.iam.delete_session(s.id)?;
    }
    Ok(())
}

/// Hands the browser its refresh token.
pub fn set_cookie(headers: &HeaderMap, resp: &mut Response, token: &RefreshToken) {
    let value = format!("{}.{}", token.family, token.secret);
    put(headers, resp, &value, token.max_age);
}

pub fn clear_cookie(headers: &HeaderMap, resp: &mut Response) {
    put(headers, resp, "", 0);
}

fn put(headers: &HeaderMap, resp: &mut Response, value: &str, max_age: i64) {
    let secure = if cookies::over_https(headers) {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{COOKIE}={value}; Path=/api/v1/auth; Max-Age={max_age}; HttpOnly; SameSite=Strict{secure}"
    );
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().append(header::SET_COOKIE, v);
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
