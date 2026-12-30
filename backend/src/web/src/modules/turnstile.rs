//! Cloudflare Turnstile (系统设置 → 安全设置): proof that a person is asking, for the
//! public requests worth automating: password logins, sign-ups, codes by email and starting
//! a third-party sign-in, which can open an account too.
//!
//! A handler asks for it by taking a [`HumanCheck`] argument. Browsers send the widget's
//! token in the [`TOKEN_HEADER`] header. Each token works once.
pub mod contracts;
pub mod controller;

use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::startup::env_bool;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use contracts::{TurnstileReq, TurnstileSettings, TurnstileView};
use serde::Deserialize;
use std::time::Duration;
use thorn_data::{Database, SqlValue};

pub const TOKEN_HEADER: &str = "x-turnstile-token";
const VERIFY_URL: &str = "https://challenges.cloudflare.com/turnstile/v0/siteverify";
const VERIFY_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest token Cloudflare issues.
const MAX_TOKEN_LEN: usize = 2048;
const SETTINGS_KEY: &str = "turnstile";

/// Turnstile's entry in `AppState`.
#[derive(Clone)]
pub struct Turnstile {
    conn: Database,
    http: reqwest::Client,
    /// Where tokens are checked; tests point it at a server of their own.
    pub verify_url: String,
    /// `THORN_TURNSTILE=false` turns the check off whatever the settings say: the way back
    /// in when Cloudflare cannot be reached or the keys no longer work.
    pub allowed: bool,
}

#[derive(Debug, Deserialize)]
struct Verdict {
    success: bool,
    #[serde(default, rename = "error-codes")]
    error_codes: Vec<String>,
}

enum Outcome {
    Passed,
    Rejected,
    WrongSecret,
}

impl Turnstile {
    pub fn new(conn: Database) -> Self {
        Self {
            conn,
            http: crate::shared::http_client::outbound(),
            verify_url: VERIFY_URL.to_string(),
            allowed: env_bool("THORN_TURNSTILE", true),
        }
    }

    pub fn load(&self) -> AppResult<TurnstileSettings> {
        let row = self
            .conn
            .query_one(
                "SELECT value FROM system_settings WHERE key = ?1",
                &[SqlValue::from(SETTINGS_KEY)],
            )
            .map_err(AppError::internal)?;
        let Some(row) = row else {
            return Ok(TurnstileSettings::default());
        };
        let raw = row.get_string(0).map_err(AppError::internal)?;
        serde_json::from_str(&raw)
            .map_err(|e| AppError::internal(format!("stored turnstile settings are invalid: {e}")))
    }

    fn save(&self, settings: &TurnstileSettings) -> AppResult<()> {
        let raw = serde_json::to_string(settings).map_err(|e| AppError::internal(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO system_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                &[
                    SqlValue::from(SETTINGS_KEY),
                    SqlValue::from(raw),
                    SqlValue::from(chrono::Utc::now().timestamp()),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    /// The settings, while the check is on.
    fn active(&self) -> AppResult<Option<TurnstileSettings>> {
        if !self.allowed {
            return Ok(None);
        }
        Ok(Some(self.load()?).filter(|s| s.enabled))
    }

    /// The key public pages show the widget with; empty while the check is off.
    pub fn public_site_key(&self) -> AppResult<String> {
        Ok(self.active()?.map(|s| s.site_key).unwrap_or_default())
    }

    /// Asks Cloudflare about a token. The visitor's address is left out: behind a proxy
    /// that hides it, a wrong one would only get people turned away.
    async fn verify(&self, secret: &str, token: &str) -> AppResult<Outcome> {
        if token.is_empty() || token.len() > MAX_TOKEN_LEN {
            return Ok(Outcome::Rejected);
        }
        let unreachable = |e: reqwest::Error| {
            tracing::warn!(event = "turnstile.unreachable", error = %e, "cannot check a turnstile token");
            AppError::internal("无法连接 Cloudflare 人机验证服务，请稍后再试")
        };
        let verdict: Verdict = self
            .http
            .post(&self.verify_url)
            .timeout(VERIFY_TIMEOUT)
            .json(&serde_json::json!({ "secret": secret, "response": token }))
            .send()
            .await
            .map_err(unreachable)?
            .json()
            .await
            .map_err(unreachable)?;
        if verdict.success {
            return Ok(Outcome::Passed);
        }
        if verdict
            .error_codes
            .iter()
            .any(|c| c == "invalid-input-secret" || c == "missing-input-secret")
        {
            return Ok(Outcome::WrongSecret);
        }
        Ok(Outcome::Rejected)
    }

    async fn check(&self, token: &str) -> AppResult<()> {
        let Some(settings) = self.active()? else {
            return Ok(());
        };
        if token.is_empty() {
            return Err(AppError::bad_request("请先完成人机验证"));
        }
        match self.verify(&settings.secret_key, token).await? {
            Outcome::Passed => Ok(()),
            Outcome::Rejected => Err(AppError::bad_request("人机验证没有通过，请重试")),
            Outcome::WrongSecret => Err(AppError::internal("人机验证的密钥已失效，请联系管理员")),
        }
    }

    pub fn view(&self) -> AppResult<TurnstileView> {
        Ok(self.load()?.into())
    }

    /// Saves the settings. New keys only take effect together with a token solved with
    /// them: keys that do not work would lock everyone out, admins included.
    pub async fn update(&self, req: TurnstileReq) -> AppResult<TurnstileView> {
        let old = self.load()?;
        let next = TurnstileSettings {
            enabled: req.enabled,
            site_key: req.site_key.trim().to_string(),
            secret_key: match req.secret_key.trim() {
                "" => old.secret_key.clone(),
                secret => secret.to_string(),
            },
        };
        if next.enabled {
            if next.site_key.is_empty() || next.secret_key.is_empty() {
                return Err(AppError::bad_request(
                    "请填写 Turnstile 的 Site Key 和 Secret Key",
                ));
            }
            if next != old {
                if req.token.is_empty() {
                    return Err(AppError::bad_request("请先完成人机验证，再保存"));
                }
                match self.verify(&next.secret_key, &req.token).await? {
                    Outcome::Passed => {}
                    Outcome::Rejected => {
                        return Err(AppError::bad_request(
                            "人机验证没有通过，请检查两个 Key 是不是同一个站点的",
                        ));
                    }
                    Outcome::WrongSecret => {
                        return Err(AppError::bad_request("Turnstile 的 Secret Key 不正确"));
                    }
                }
            }
        }
        self.save(&next)?;
        Ok(next.into())
    }
}

/// Proof that the request passed Turnstile, or that the check is off.
pub struct HumanCheck;

impl FromRequestParts<AppState> for HumanCheck {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<Self> {
        let token = parts
            .headers
            .get(TOKEN_HEADER)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        state.turnstile.check(token).await?;
        Ok(Self)
    }
}
