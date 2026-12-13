//! Telegram Bot API `sendMessage` over rustls (ring) with the bundled root certificates.
//! Honours `HTTPS_PROXY` / `ALL_PROXY` like other reqwest clients.

use super::contracts::TelegramSettings;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_API_BASE: &str = "https://api.telegram.org";

/// The rustls crypto provider for outgoing mail and Bot API connections.
///
/// rustls 0.23.48 deprecated the ring provider because it has no post-quantum key
/// exchange. aws-lc-rs has it but needs a C/CMake build (painful for the aarch64 cross
/// build); for short client connections to SMTP servers and Telegram, ring is enough.
#[allow(deprecated)]
pub fn crypto_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

#[derive(Clone)]
pub struct TelegramClient {
    http: reqwest::Client,
}

impl Default for TelegramClient {
    fn default() -> Self {
        Self::new()
    }
}

impl TelegramClient {
    pub fn new() -> Self {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(crypto_provider()))
            .with_safe_default_protocol_versions()
            .expect("ring supports the default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        tls.alpn_protocols = vec![b"http/1.1".to_vec()];
        let http = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("thorn-panel/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("reqwest client with a preconfigured rustls backend");
        Self { http }
    }

    /// Sends an HTML-formatted message to the configured chat.
    pub async fn send(&self, cfg: &TelegramSettings, html: &str) -> Result<(), String> {
        validate(cfg)?;
        let base = match cfg.api_base.trim().trim_end_matches('/') {
            "" => DEFAULT_API_BASE,
            other => other,
        };
        let url = format!("{base}/bot{}/sendMessage", cfg.bot_token.trim());
        let resp = self
            .http
            .post(url)
            .json(&json!({
                "chat_id": cfg.chat_id.trim(),
                "text": html,
                "parse_mode": "HTML",
                "disable_web_page_preview": true,
            }))
            .send()
            .await
            // The URL holds the bot token; keep it out of errors and logs.
            .map_err(|e| format!("无法连接 Telegram: {}", e.without_url()))?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if body["ok"].as_bool() == Some(true) {
            return Ok(());
        }
        let reason = body["description"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("HTTP {status}"));
        Err(format!("Telegram 拒绝了请求: {reason}"))
    }
}

pub fn validate(cfg: &TelegramSettings) -> Result<(), String> {
    if cfg.bot_token.trim().is_empty() {
        return Err("请填写 Bot Token".into());
    }
    if cfg.chat_id.trim().is_empty() {
        return Err("请填写 Chat ID".into());
    }
    let base = cfg.api_base.trim();
    if !base.is_empty() && !(base.starts_with("https://") || base.starts_with("http://")) {
        return Err("API 地址需以 https:// 或 http:// 开头".into());
    }
    Ok(())
}

/// Escapes text for Telegram's HTML parse mode.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
