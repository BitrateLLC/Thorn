//! Identity providers. Adding one means implementing [`IdentityProvider`] in a file
//! under `providers/` and listing it in [`builtin`]; the settings page builds its form
//! from the provider's [`ProviderMeta`], and the rest of sign-in never looks inside.

mod github;
mod oidc;
mod telegram;

use super::contracts::{ProviderConfig, ProviderMeta};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{base64_encode, url_encode};
use serde_json::Value;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The account the provider vouched for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExternalAccount {
    /// The provider's stable id for it.
    pub subject: String,
    /// Only an address the provider says it verified.
    pub email: Option<String>,
    pub display_name: String,
    /// A username to start from if a panel account is made for it.
    pub username_hint: String,
}

/// Where to send the browser to sign in at the provider.
pub struct AuthorizeRequest<'a> {
    pub config: &'a ProviderConfig,
    pub redirect_uri: &'a str,
    pub state: &'a str,
    pub nonce: &'a str,
    /// PKCE S256 challenge.
    pub code_challenge: &'a str,
    pub http: &'a reqwest::Client,
}

/// What came back: the callback's query, or what a widget handed the page.
pub struct CallbackRequest<'a> {
    pub config: &'a ProviderConfig,
    pub redirect_uri: &'a str,
    pub params: &'a BTreeMap<String, String>,
    pub code_verifier: &'a str,
    pub nonce: &'a str,
    pub http: &'a reqwest::Client,
}

pub trait IdentityProvider: Send + Sync {
    fn meta(&self) -> ProviderMeta;

    /// The provider's sign-in page; `None` for widget providers.
    fn authorize<'a>(
        &'a self,
        req: AuthorizeRequest<'a>,
    ) -> BoxFuture<'a, AppResult<Option<String>>>;

    /// Checks what came back and says whose account it is.
    fn finish<'a>(&'a self, req: CallbackRequest<'a>) -> BoxFuture<'a, AppResult<ExternalAccount>>;

    /// What the login page needs besides the name (the Telegram bot's id, say).
    fn public_hint(&self, _config: &ProviderConfig) -> Option<String> {
        None
    }
}

#[derive(Clone)]
pub struct Providers {
    list: Arc<Vec<Arc<dyn IdentityProvider>>>,
}

impl Providers {
    pub fn new(list: Vec<Arc<dyn IdentityProvider>>) -> Self {
        Self {
            list: Arc::new(list),
        }
    }

    pub fn get(&self, kind: &str) -> Option<Arc<dyn IdentityProvider>> {
        self.list.iter().find(|p| p.meta().kind == kind).cloned()
    }

    pub fn metas(&self) -> Vec<ProviderMeta> {
        self.list.iter().map(|p| p.meta()).collect()
    }
}

pub fn builtin() -> Vec<Arc<dyn IdentityProvider>> {
    vec![
        Arc::new(oidc::Oidc::generic()),
        Arc::new(oidc::Oidc::google()),
        Arc::new(github::GitHub),
        Arc::new(telegram::Telegram),
    ]
}

// ---- small HTTP helpers shared by the providers ----

fn encode_pairs(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `base` with `pairs` added to its query.
pub(super) fn with_query(base: &str, pairs: &[(&str, &str)]) -> String {
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}{}", encode_pairs(pairs))
}

fn upstream(what: &str, e: impl std::fmt::Display) -> AppError {
    tracing::warn!(event = "signin.provider_error", what, error = %e, "identity provider call failed");
    AppError::bad_request(format!("{what}失败，请稍后重试或联系管理员"))
}

async fn read_json(what: &str, resp: reqwest::Response) -> AppResult<Value> {
    let status = resp.status();
    let body = resp.text().await.map_err(|e| upstream(what, e))?;
    if !status.is_success() {
        let short: String = body.chars().take(300).collect();
        return Err(upstream(what, format!("HTTP {status}: {short}")));
    }
    serde_json::from_str(&body).map_err(|e| upstream(what, e))
}

pub(super) async fn get_json(
    http: &reqwest::Client,
    what: &str,
    url: &str,
    bearer: Option<&str>,
) -> AppResult<Value> {
    let mut req = http.get(url).header("accept", "application/json");
    if let Some(token) = bearer {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    read_json(what, req.send().await.map_err(|e| upstream(what, e))?).await
}

/// Client credentials, sent in the body or as HTTP Basic (RFC 6749 2.3.1).
pub(super) enum ClientAuth<'a> {
    Post(&'a str, &'a str),
    Basic(&'a str, &'a str),
}

pub(super) async fn post_form(
    http: &reqwest::Client,
    what: &str,
    url: &str,
    pairs: &[(&str, &str)],
    auth: ClientAuth<'_>,
) -> AppResult<Value> {
    let mut pairs = pairs.to_vec();
    let mut req = http
        .post(url)
        .header("accept", "application/json")
        .header("content-type", "application/x-www-form-urlencoded");
    match auth {
        ClientAuth::Post(id, secret) => {
            pairs.push(("client_id", id));
            pairs.push(("client_secret", secret));
        }
        ClientAuth::Basic(id, secret) => {
            let pair = format!("{}:{}", url_encode(id), url_encode(secret));
            req = req.header(
                "authorization",
                format!("Basic {}", base64_encode(pair.as_bytes())),
            );
        }
    }
    let resp = req
        .body(encode_pairs(&pairs))
        .send()
        .await
        .map_err(|e| upstream(what, e))?;
    read_json(what, resp).await
}

/// A provider error passed back in the callback (`?error=access_denied`).
pub(super) fn callback_error(params: &BTreeMap<String, String>) -> Option<AppError> {
    let error = params.get("error")?;
    Some(if error == "access_denied" {
        AppError::bad_request("已取消授权")
    } else {
        let detail = params.get("error_description").unwrap_or(error);
        AppError::bad_request(format!("登录失败：{detail}"))
    })
}

pub(super) fn str_field(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}
