//! Passkeys: adding them from the profile, and signing in with one (discoverable
//! credentials, so the login page needs no username).

use super::contracts::{
    PasskeyLoginOptionsView, PasskeyLoginReq, PasskeyRegisterOptionsView, PasskeyRegisterReq,
    PasskeyRp, PasskeyUser, PasskeyView, SigninReply,
};
use super::repositories::PasskeyRow;
use super::webauthn::{self, Assertion, Registration, RelyingParty};
use super::{Pending, busy, flow, settings};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::iam::features::parse_target;
use crate::shared::errors::{AppError, AppResult};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::time::Duration;

const CHALLENGE_TTL: Duration = Duration::from_secs(300);
const TIMEOUT_MS: u64 = 120_000;
const MAX_PER_USER: usize = 20;

/// The origin and domain passkeys belong to, if passkeys are on.
fn relying_party(state: &AppState) -> AppResult<(String, String)> {
    let s = settings::load(state)?;
    if !s.passkey {
        return Err(AppError::bad_request("本站没有开启 Passkey 登录"));
    }
    settings::origin_and_host(&s.public_url)
        .ok_or_else(|| AppError::bad_request("请管理员先在登录设置里填写面板地址"))
}

fn decode(field: &str, v: &str) -> AppResult<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(v.trim().trim_end_matches('='))
        .map_err(|_| AppError::bad_request(format!("{field} 不是有效的 base64url")))
}

fn new_challenge() -> Vec<u8> {
    use rand::RngCore;
    let mut c = vec![0u8; 32];
    rand::rng().fill_bytes(&mut c);
    c
}

pub fn view(row: PasskeyRow) -> PasskeyView {
    PasskeyView {
        id: row.id,
        name: row.name,
        created_at: row.created_at,
        last_used_at: row.last_used_at,
    }
}

pub fn list(state: &AppState, user_id: i64) -> AppResult<Vec<PasskeyView>> {
    Ok(state
        .signin
        .repo
        .list_passkeys(user_id)?
        .into_iter()
        .map(view)
        .collect())
}

/// The first step of adding a passkey, once [`super::confirm`] let the session through; the
/// challenge carries that over to [`register`].
pub fn registration_options(
    state: &AppState,
    principal: &AuthPrincipal,
) -> AppResult<PasskeyRegisterOptionsView> {
    let (_, rp_id) = relying_party(state)?;
    let existing = state.signin.repo.list_passkeys(principal.user.id)?;
    if existing.len() >= MAX_PER_USER {
        return Err(AppError::bad_request(format!(
            "每个账户最多添加 {MAX_PER_USER} 个 Passkey"
        )));
    }
    let challenge = new_challenge();
    let challenge_id = state
        .signin
        .pending
        .insert(
            Pending::PasskeyRegister {
                user_id: principal.user.id,
                challenge: challenge.clone(),
            },
            CHALLENGE_TTL,
        )
        .ok_or_else(busy)?;
    let site = state.site.load()?.site_name;
    Ok(PasskeyRegisterOptionsView {
        challenge_id,
        challenge: URL_SAFE_NO_PAD.encode(&challenge),
        rp: PasskeyRp {
            id: rp_id,
            name: if site.trim().is_empty() {
                "Thorn".into()
            } else {
                site
            },
        },
        user: PasskeyUser {
            id: URL_SAFE_NO_PAD.encode(principal.user.id.to_be_bytes()),
            name: principal.user.username.clone(),
            display_name: principal.user.display_name.clone(),
        },
        exclude_credentials: existing.into_iter().map(|p| p.credential_id).collect(),
        algorithms: webauthn::ALGORITHMS.to_vec(),
        timeout_ms: TIMEOUT_MS,
    })
}

pub fn register(
    state: &AppState,
    principal: &AuthPrincipal,
    req: PasskeyRegisterReq,
) -> AppResult<PasskeyView> {
    let (origin, rp_id) = relying_party(state)?;
    let challenge = match state.signin.pending.take(&req.challenge_id) {
        Some(Pending::PasskeyRegister { user_id, challenge }) if user_id == principal.user.id => {
            challenge
        }
        _ => return Err(AppError::bad_request("添加已过期，请重试")),
    };
    let credential_id = decode("credential_id", &req.credential_id)?;
    let client_data = decode("client_data_json", &req.client_data_json)?;
    let auth_data = decode("authenticator_data", &req.authenticator_data)?;
    let public_key = decode("public_key", &req.public_key)?;
    webauthn::verify_registration(
        &RelyingParty {
            id: &rp_id,
            origin: &origin,
        },
        &challenge,
        &Registration {
            client_data_json: &client_data,
            authenticator_data: &auth_data,
            credential_id: &credential_id,
            public_key: &public_key,
            algorithm: req.algorithm,
        },
    )
    .map_err(AppError::bad_request)?;
    let sign_count = auth_data
        .get(33..37)
        .map(|b| i64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]])))
        .unwrap_or(0);
    let name: String = req.name.trim().chars().take(64).collect();
    let name = if name.is_empty() {
        "Passkey".to_string()
    } else {
        name
    };
    let row = state
        .signin
        .repo
        .insert_passkey(
            principal.user.id,
            &URL_SAFE_NO_PAD.encode(&credential_id),
            &URL_SAFE_NO_PAD.encode(&public_key),
            req.algorithm,
            sign_count,
            &name,
        )
        .map_err(|e| match e {
            AppError::Conflict(_) => AppError::conflict("这个 Passkey 已经添加过了"),
            other => other,
        })?;
    tracing::info!(event = "signin.passkey_added", username = %principal.user.username, "passkey added");
    Ok(view(row))
}

pub fn remove(state: &AppState, principal: &AuthPrincipal, id: i64) -> AppResult<()> {
    if !state.signin.repo.delete_passkey(principal.user.id, id)? {
        return Err(AppError::not_found("没有这个 Passkey"));
    }
    Ok(())
}

pub fn login_options(state: &AppState) -> AppResult<PasskeyLoginOptionsView> {
    let (_, rp_id) = relying_party(state)?;
    let challenge = new_challenge();
    let challenge_id = state
        .signin
        .started
        .insert(
            Pending::PasskeyLogin {
                challenge: challenge.clone(),
            },
            CHALLENGE_TTL,
        )
        .ok_or_else(busy)?;
    Ok(PasskeyLoginOptionsView {
        challenge_id,
        challenge: URL_SAFE_NO_PAD.encode(&challenge),
        rp_id,
        timeout_ms: TIMEOUT_MS,
    })
}

pub fn login(
    state: &AppState,
    req: PasskeyLoginReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<SigninReply> {
    let target = parse_target(&req.target)?;
    let (origin, rp_id) = relying_party(state)?;
    let Some(Pending::PasskeyLogin { challenge }) = state.signin.started.take(&req.challenge_id)
    else {
        return Err(AppError::unauthorized("登录已过期，请重试"));
    };
    let credential_id = URL_SAFE_NO_PAD.encode(decode("credential_id", &req.credential_id)?);
    let unknown = || AppError::unauthorized("这个 Passkey 没有在本站登记，可能已被删除");
    let row = state
        .signin
        .repo
        .passkey_by_credential(&credential_id)?
        .ok_or_else(unknown)?;
    let public_key = decode("public_key", &row.public_key)?;
    let new_count = webauthn::verify_assertion(
        &RelyingParty {
            id: &rp_id,
            origin: &origin,
        },
        &challenge,
        &public_key,
        row.algorithm,
        u32::try_from(row.sign_count).unwrap_or(u32::MAX),
        &Assertion {
            client_data_json: &decode("client_data_json", &req.client_data_json)?,
            authenticator_data: &decode("authenticator_data", &req.authenticator_data)?,
            signature: &decode("signature", &req.signature)?,
        },
    )
    .map_err(AppError::unauthorized)?;
    if !state
        .signin
        .repo
        .use_passkey(row.id, row.sign_count, i64::from(new_count))?
    {
        return Err(AppError::unauthorized("登录冲突，请重试"));
    }
    let user = state.iam.require_user(row.user_id)?;
    flow::finish(state, &user, target, "passkey", true, client_ip, user_agent)
}
