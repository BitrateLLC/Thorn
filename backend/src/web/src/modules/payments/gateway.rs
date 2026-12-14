use super::contracts::{GatewayMeta, PaymentChannel};
use crate::shared::errors::{AppError, AppResult};
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use thorn_data::entities::SubOrderEntity;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 发起支付时网关拿到的信息。
pub struct CheckoutRequest<'a> {
    pub channel: &'a PaymentChannel,
    pub order: &'a SubOrderEntity,
    pub plan_name: &'a str,
    /// 用户付完款回到的页面。
    pub return_url: String,
    /// 支付平台异步通知的地址。
    pub notify_url: String,
    pub http: &'a reqwest::Client,
}

#[derive(Debug, Clone, Default)]
pub struct CheckoutResult {
    /// 跳转去付款的页面；为空表示不需要跳转（例如人工确认）。
    pub checkout_url: Option<String>,
    /// 给用户看的付款说明。
    pub instructions: Option<String>,
    /// 支付平台的单号（Stripe Session、BTCPay Invoice 等）。
    pub provider_trade_no: Option<String>,
    pub metadata: Value,
}

/// 支付平台打到回调地址的原始请求。
#[derive(Debug, Clone)]
pub struct WebhookRequest {
    pub method: String,
    /// 原始查询串（不含 `?`）。
    pub query: String,
    /// 头名称一律小写。
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl WebhookRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

pub struct WebhookContext<'a> {
    pub channel: &'a PaymentChannel,
    pub request: &'a WebhookRequest,
    pub http: &'a reqwest::Client,
}

/// 验签通过、确认已付款的通知。
#[derive(Debug, Clone, PartialEq)]
pub struct PaidEvent {
    pub order_no: String,
    pub provider_trade_no: Option<String>,
    /// 实付金额（分）；网关给了就会和订单核对。
    pub amount_cents: Option<i64>,
    pub currency: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WebhookEvent {
    Paid(PaidEvent),
    /// 验签通过但与付款无关（或尚未完成），照常应答，避免对方重试。
    Ignored(String),
}

/// 回给支付平台的应答。
#[derive(Debug, Clone, PartialEq)]
pub enum WebhookReply {
    Json(Value),
    Text(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct WebhookOutcome {
    pub event: WebhookEvent,
    pub reply: WebhookReply,
}

/// 一种支付网关。实现无状态，渠道配置随每次调用传入。
pub trait PaymentGateway: Send + Sync {
    fn meta(&self) -> GatewayMeta;

    fn create_checkout<'a>(
        &'a self,
        req: CheckoutRequest<'a>,
    ) -> BoxFuture<'a, AppResult<CheckoutResult>>;

    /// 验签并解析回调。验签失败必须返回错误。
    fn handle_webhook<'a>(
        &'a self,
        ctx: WebhookContext<'a>,
    ) -> BoxFuture<'a, AppResult<WebhookOutcome>>;
}

/// 已注册的网关，按注册顺序列出。
#[derive(Clone)]
pub struct PaymentGateways {
    list: Arc<Vec<Arc<dyn PaymentGateway>>>,
    http: reqwest::Client,
}

impl PaymentGateways {
    pub fn new(list: Vec<Arc<dyn PaymentGateway>>) -> Self {
        Self {
            list: Arc::new(list),
            http: http_client(),
        }
    }

    pub fn get(&self, kind: &str) -> Option<Arc<dyn PaymentGateway>> {
        self.list.iter().find(|g| g.meta().kind == kind).cloned()
    }

    pub fn metas(&self) -> Vec<GatewayMeta> {
        self.list.iter().map(|g| g.meta()).collect()
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }
}

fn http_client() -> reqwest::Client {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        crate::modules::notify::telegram::crypto_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("ring supports the default TLS versions")
    .with_root_certificates(roots)
    .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .user_agent(concat!("thorn-panel/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("reqwest client with a preconfigured rustls backend")
}

/// 分 → `"35.00"`。
pub fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let c = cents.abs();
    format!("{sign}{}.{:02}", c / 100, c % 100)
}

/// `"35"`、`"35.5"`、`"35.00"` → 分；超过两位小数或格式不对返回 `None`。
pub fn parse_money(s: &str) -> Option<i64> {
    let s = s.trim();
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let frac = frac.trim_end_matches('0');
    if frac.len() > 2 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let cents: i64 = format!("{frac:0<2}").parse().ok()?;
    whole
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(cents)
}

/// JSON 里的金额可能是字符串也可能是数字。
pub fn json_money(v: &Value) -> Option<i64> {
    match v {
        Value::String(s) => parse_money(s),
        Value::Number(n) => n.as_f64().map(|f| (f * 100.0).round() as i64),
        _ => None,
    }
}

/// 把支付平台返回的错误整理成一句话。
pub async fn read_json(resp: reqwest::Response, who: &str) -> AppResult<Value> {
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| AppError::bad_request(format!("{who} 响应读取失败：{e}")))?;
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !status.is_success() {
        let msg = body
            .pointer("/error/message")
            .or_else(|| body.get("message"))
            .or_else(|| body.get("error"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| text.chars().take(200).collect());
        return Err(AppError::bad_request(format!(
            "{who} 返回错误（{status}）：{msg}"
        )));
    }
    if body.is_null() {
        return Err(AppError::bad_request(format!("{who} 返回的不是 JSON")));
    }
    Ok(body)
}

pub fn request_failed(who: &str, e: reqwest::Error) -> AppError {
    AppError::bad_request(format!("无法连接 {who}：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn money_round_trips() {
        assert_eq!(money(3500), "35.00");
        assert_eq!(money(5), "0.05");
        assert_eq!(parse_money("35"), Some(3500));
        assert_eq!(parse_money("35.5"), Some(3550));
        assert_eq!(parse_money("35.00"), Some(3500));
        assert_eq!(parse_money("0.05"), Some(5));
        assert_eq!(parse_money("35.001"), None);
        assert_eq!(parse_money("-1"), None);
        assert_eq!(parse_money("abc"), None);
        assert_eq!(json_money(&json!(54.4)), Some(5440));
        assert_eq!(json_money(&json!("54.40")), Some(5440));
    }
}
