//! Signing in (or linking an account) through an identity provider: start, the
//! provider's callback or widget, and the handoff to the page it lands on.
//!
//! The callback answers with a redirect to `/auth/callback#handoff=…`: the session
//! token never appears in a URL, and the page trades the handoff for it once.

use super::contracts::{ProviderConfig, SigninReply, StartView, WidgetReq};
use super::providers::{AuthorizeRequest, CallbackRequest, IdentityProvider};
use super::{Intent, Pending, accounts, busy, flow, settings};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{sha256_hex, url_encode};
use crate::shared::ttl_store::random_id;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

const START_TTL: Duration = Duration::from_secs(600);
const HANDOFF_TTL: Duration = Duration::from_secs(120);

/// The cookie that ties a callback to the browser that started it, so nobody can make
/// someone else's browser finish a sign-in they started (login CSRF).
pub const BROWSER_COOKIE: &str = "thorn_signin";

struct Enabled {
    public_url: String,
    config: ProviderConfig,
    provider: Arc<dyn IdentityProvider>,
}

fn enabled(state: &AppState, code: &str) -> AppResult<Enabled> {
    let settings = settings::load(state)?;
    let config = settings
        .providers
        .into_iter()
        .find(|p| p.code == code && p.enabled)
        .ok_or_else(|| AppError::not_found("没有这个登录方式，或它已被关闭"))?;
    let provider = state
        .signin
        .providers
        .get(&config.kind)
        .ok_or_else(|| AppError::not_found("没有这个登录方式"))?;
    Ok(Enabled {
        public_url: settings.public_url,
        config,
        provider,
    })
}

pub struct Started {
    pub view: StartView,
    /// The value for [`BROWSER_COOKIE`].
    pub browser: String,
    pub secure: bool,
}

pub async fn start(state: &AppState, code: &str, intent: Intent) -> AppResult<Started> {
    let Enabled {
        public_url,
        config,
        provider,
    } = enabled(state, code)?;
    let verifier = format!("{}{}", random_id(), random_id());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let nonce = random_id();
    let browser = random_id();
    let id = state
        .signin
        .started
        .insert(
            Pending::External {
                provider: code.to_string(),
                browser: sha256_hex(&browser),
                intent,
                verifier,
                nonce: nonce.clone(),
            },
            START_TTL,
        )
        .ok_or_else(busy)?;
    let redirect_uri = settings::callback_url(&public_url, code);
    let url = provider
        .authorize(AuthorizeRequest {
            config: &config,
            redirect_uri: &redirect_uri,
            state: &id,
            nonce: &nonce,
            code_challenge: &challenge,
            http: &state.signin.http,
        })
        .await?;
    Ok(Started {
        view: StartView { url, state: id },
        browser,
        secure: public_url.starts_with("https://"),
    })
}

async fn finish(
    state: &AppState,
    code: &str,
    state_id: &str,
    browser: Option<&str>,
    params: BTreeMap<String, String>,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<SigninReply> {
    let expired = || AppError::bad_request("登录已过期，请返回重新开始");
    let Some(Pending::External {
        provider,
        browser: bound,
        intent,
        verifier,
        nonce,
    }) = state.signin.started.take(state_id)
    else {
        return Err(expired());
    };
    if provider != code {
        return Err(expired());
    }
    if browser.is_none_or(|b| sha256_hex(b) != bound) {
        return Err(AppError::bad_request(
            "登录必须在发起它的浏览器里完成，请返回重新开始",
        ));
    }
    let Enabled {
        public_url,
        config,
        provider,
    } = enabled(state, code)?;
    let redirect_uri = settings::callback_url(&public_url, code);
    let account = provider
        .finish(CallbackRequest {
            config: &config,
            redirect_uri: &redirect_uri,
            params: &params,
            code_verifier: &verifier,
            nonce: &nonce,
            http: &state.signin.http,
        })
        .await?;
    if account.subject.is_empty() {
        return Err(AppError::bad_request(format!(
            "{} 没有返回账户 ID",
            config.name
        )));
    }
    match intent {
        Intent::Login { target } => {
            let user = accounts::resolve(state, &config, &account)?;
            let method = format!("{}:{}", config.kind, config.code);
            flow::finish(state, &user, target, &method, false, client_ip, user_agent)
        }
        Intent::Link { user_id } => {
            accounts::link(state, user_id, &config, &account)?;
            Ok(SigninReply::Linked {
                linked: config.name,
            })
        }
    }
}

/// The provider sent the browser back here. Answers with where to send it next.
pub async fn callback(
    state: &AppState,
    code: &str,
    params: BTreeMap<String, String>,
    browser: Option<&str>,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> String {
    let base = settings::load(state)
        .map(|s| s.public_url)
        .unwrap_or_default();
    let state_id = params.get("state").cloned().unwrap_or_default();
    let result = finish(
        state, code, &state_id, browser, params, client_ip, user_agent,
    )
    .await;
    let fragment = match result {
        Ok(reply) => match state.signin.pending.insert(
            Pending::Handoff {
                reply,
                browser: browser.map(sha256_hex).unwrap_or_default(),
            },
            HANDOFF_TTL,
        ) {
            Some(id) => format!("handoff={id}"),
            None => format!("error={}", url_encode(&busy().to_string())),
        },
        Err(e) => {
            tracing::info!(event = "signin.external_failed", provider = code, error = %e, "external sign-in failed");
            format!("error={}", url_encode(&e.to_string()))
        }
    };
    format!("{base}/auth/callback#{fragment}")
}

/// A widget provider handed the page signed data.
pub async fn widget(
    state: &AppState,
    code: &str,
    req: WidgetReq,
    browser: Option<&str>,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<SigninReply> {
    let params = req
        .data
        .into_iter()
        .filter_map(|(k, v)| match v {
            serde_json::Value::String(s) => Some((k, s)),
            serde_json::Value::Number(n) => Some((k, n.to_string())),
            _ => None,
        })
        .collect();
    finish(
        state, code, &req.state, browser, params, client_ip, user_agent,
    )
    .await
}

/// What the callback page picks up, in the browser the sign-in was made in: a link with
/// someone else's handoff must not sign anyone in to that person's account.
pub fn handoff(state: &AppState, id: &str, browser: Option<&str>) -> AppResult<SigninReply> {
    match state.signin.pending.take(id) {
        Some(Pending::Handoff {
            reply,
            browser: bound,
        }) if browser.is_some_and(|b| sha256_hex(b) == bound) => Ok(reply),
        _ => Err(AppError::unauthorized("登录结果已过期，请重新登录")),
    }
}
