//! Stripe Checkout：跳转到 Stripe 托管的付款页，`checkout.session.completed` 回调开通。
//! <https://docs.stripe.com/api/checkout/sessions/create>，
//! 验签见 <https://docs.stripe.com/webhooks#verify-manually>。
use crate::modules::payments::contracts::{FieldSpec, GatewayMeta, PaymentChannel};
use crate::modules::payments::crypto::{form_encode, hex_eq, hmac_sha256};
use crate::modules::payments::gateway::{
    BoxFuture, CheckoutRequest, CheckoutResult, PaidEvent, PaymentGateway, WebhookContext,
    WebhookEvent, WebhookOutcome, WebhookReply, read_json, request_failed,
};
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use serde_json::{Value, json};

const DEFAULT_API: &str = "https://api.stripe.com";
/// 签名时间与当前时间最多相差 5 分钟（Stripe 官方库的默认值）。
const TOLERANCE_SECS: i64 = 300;
/// Stripe 不带小数位的货币，金额单位是元而不是分。
const ZERO_DECIMAL: &[&str] = &[
    "BIF", "CLP", "DJF", "GNF", "JPY", "KMF", "KRW", "MGA", "PYG", "RWF", "UGX", "VND", "VUV",
    "XAF", "XOF", "XPF",
];

pub struct Stripe;

fn is_zero_decimal(currency: &str) -> bool {
    ZERO_DECIMAL.contains(&currency.to_ascii_uppercase().as_str())
}

fn api_base(channel: &PaymentChannel) -> String {
    match channel.get("api_base").trim_end_matches('/') {
        "" => DEFAULT_API.to_string(),
        other => other.to_string(),
    }
}

/// 校验 `Stripe-Signature: t=...,v1=...,v1=...`。
pub fn verify_signature(header: &str, body: &[u8], secret: &str, now: i64) -> AppResult<()> {
    let mut timestamp = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", v)) => timestamp = v.parse::<i64>().ok(),
            Some(("v1", v)) => signatures.push(v),
            _ => {}
        }
    }
    let t = timestamp.ok_or_else(|| AppError::bad_request("Stripe-Signature has no timestamp"))?;
    if (now - t).abs() > TOLERANCE_SECS {
        return Err(AppError::bad_request(
            "Stripe-Signature timestamp is too old",
        ));
    }
    let mut payload = format!("{t}.").into_bytes();
    payload.extend_from_slice(body);
    let expected = hmac_sha256(secret.as_bytes(), &payload);
    if signatures.iter().any(|s| hex_eq(&expected, s)) {
        Ok(())
    } else {
        Err(AppError::bad_request("Stripe-Signature does not match"))
    }
}

/// 从已验签的事件里取出付款结果。
pub fn parse_event(event: &Value) -> WebhookEvent {
    let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
    let obj = event
        .pointer("/data/object")
        .cloned()
        .unwrap_or(Value::Null);
    let settled = matches!(
        kind,
        "checkout.session.completed" | "checkout.session.async_payment_succeeded"
    );
    if !settled || obj.get("payment_status").and_then(Value::as_str) != Some("paid") {
        return WebhookEvent::Ignored(kind.to_string());
    }
    let order_no = obj
        .get("client_reference_id")
        .and_then(Value::as_str)
        .or_else(|| obj.pointer("/metadata/order_no").and_then(Value::as_str));
    let Some(order_no) = order_no else {
        return WebhookEvent::Ignored(format!("{kind} without an order number"));
    };
    let currency = obj
        .get("currency")
        .and_then(Value::as_str)
        .map(str::to_ascii_uppercase);
    let amount = obj.get("amount_total").and_then(Value::as_i64).map(|a| {
        if currency.as_deref().is_some_and(is_zero_decimal) {
            a * 100
        } else {
            a
        }
    });
    let trade_no = obj
        .get("payment_intent")
        .and_then(Value::as_str)
        .or_else(|| obj.get("id").and_then(Value::as_str))
        .map(str::to_string);
    WebhookEvent::Paid(PaidEvent {
        order_no: order_no.to_string(),
        provider_trade_no: trade_no,
        amount_cents: amount,
        currency,
    })
}

impl PaymentGateway for Stripe {
    fn meta(&self) -> GatewayMeta {
        GatewayMeta {
            kind: "stripe",
            label: "Stripe",
            description: "信用卡、Apple Pay、Google Pay，以及 Stripe 后台开通的支付宝、微信支付等。",
            docs_url: "https://dashboard.stripe.com/apikeys",
            uses_webhook: true,
            webhook_help: "在 Stripe 后台 Developers → Webhooks 添加这个地址，事件选 checkout.session.completed 和 checkout.session.async_payment_succeeded，再把 Signing secret 填到上面。",
            currencies: vec![],
            fields: vec![
                FieldSpec::secret("secret_key", "Secret key")
                    .required()
                    .placeholder("sk_live_…")
                    .help("Stripe 后台 Developers → API keys；也可以用只开放 Checkout Sessions 写权限的 Restricted key。"),
                FieldSpec::secret("webhook_secret", "Webhook signing secret")
                    .required()
                    .placeholder("whsec_…"),
                FieldSpec::url("api_base", "API 地址")
                    .placeholder(DEFAULT_API)
                    .help("面板直连不了 Stripe 时，可以填反向代理地址。"),
            ],
        }
    }

    fn create_checkout<'a>(
        &'a self,
        req: CheckoutRequest<'a>,
    ) -> BoxFuture<'a, AppResult<CheckoutResult>> {
        Box::pin(async move {
            let order = req.invoice;
            let currency = order.currency.to_ascii_lowercase();
            let amount = if is_zero_decimal(&currency) {
                order.amount_cents / 100
            } else {
                order.amount_cents
            };
            let body = form_encode(&[
                ("mode", "payment"),
                ("success_url", req.return_url.as_str()),
                ("cancel_url", req.return_url.as_str()),
                ("client_reference_id", order.order_no.as_str()),
                ("metadata[order_no]", order.order_no.as_str()),
                (
                    "payment_intent_data[metadata][order_no]",
                    order.order_no.as_str(),
                ),
                ("line_items[0][quantity]", "1"),
                ("line_items[0][price_data][currency]", currency.as_str()),
                (
                    "line_items[0][price_data][unit_amount]",
                    &amount.to_string(),
                ),
                (
                    "line_items[0][price_data][product_data][name]",
                    order.title.as_str(),
                ),
            ]);
            let resp = req
                .http
                .post(format!("{}/v1/checkout/sessions", api_base(req.channel)))
                .bearer_auth(req.channel.get("secret_key"))
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("Idempotency-Key", format!("thorn-{}", order.order_no))
                .body(body)
                .send()
                .await
                .map_err(|e| request_failed("Stripe", e))?;
            let session = read_json(resp, "Stripe").await?;
            let url = session.get("url").and_then(Value::as_str);
            let id = session.get("id").and_then(Value::as_str);
            let (Some(url), Some(id)) = (url, id) else {
                return Err(AppError::bad_request("Stripe 没有返回付款页地址"));
            };
            Ok(CheckoutResult {
                checkout_url: Some(url.to_string()),
                instructions: None,
                provider_trade_no: Some(id.to_string()),
                metadata: json!({ "session_id": id }),
            })
        })
    }

    fn handle_webhook<'a>(
        &'a self,
        ctx: WebhookContext<'a>,
    ) -> BoxFuture<'a, AppResult<WebhookOutcome>> {
        Box::pin(async move {
            let header = ctx
                .request
                .header("stripe-signature")
                .ok_or_else(|| AppError::bad_request("missing Stripe-Signature header"))?;
            verify_signature(
                header,
                &ctx.request.body,
                ctx.channel.get("webhook_secret"),
                Utc::now().timestamp(),
            )?;
            let event: Value = serde_json::from_slice(&ctx.request.body)
                .map_err(|_| AppError::bad_request("Stripe event is not JSON"))?;
            Ok(WebhookOutcome {
                event: parse_event(&event),
                reply: WebhookReply::Json(json!({ "received": true })),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::payments::crypto::hex;

    fn sign(body: &str, secret: &str, t: i64) -> String {
        let sig = hmac_sha256(secret.as_bytes(), format!("{t}.{body}").as_bytes());
        format!("t={t},v1={},v0=deadbeef", hex(&sig))
    }

    #[test]
    fn signatures_are_checked_with_a_time_window() {
        let body = r#"{"type":"ping"}"#;
        let header = sign(body, "whsec_test", 1_000_000);
        assert!(verify_signature(&header, body.as_bytes(), "whsec_test", 1_000_100).is_ok());
        assert!(verify_signature(&header, body.as_bytes(), "whsec_other", 1_000_100).is_err());
        assert!(verify_signature(&header, b"{}", "whsec_test", 1_000_100).is_err());
        assert!(verify_signature(&header, body.as_bytes(), "whsec_test", 1_000_400).is_err());
        assert!(verify_signature("v1=abc", body.as_bytes(), "whsec_test", 1_000_000).is_err());
    }

    #[test]
    fn only_paid_sessions_settle_orders() {
        let paid = json!({
            "type": "checkout.session.completed",
            "data": { "object": {
                "id": "cs_1", "client_reference_id": "TH1", "payment_status": "paid",
                "amount_total": 3500, "currency": "usd", "payment_intent": "pi_1"
            } }
        });
        assert_eq!(
            parse_event(&paid),
            WebhookEvent::Paid(PaidEvent {
                order_no: "TH1".into(),
                provider_trade_no: Some("pi_1".into()),
                amount_cents: Some(3500),
                currency: Some("USD".into()),
            })
        );
        let mut unpaid = paid.clone();
        unpaid["data"]["object"]["payment_status"] = json!("unpaid");
        assert!(matches!(parse_event(&unpaid), WebhookEvent::Ignored(_)));
        let yen = json!({
            "type": "checkout.session.async_payment_succeeded",
            "data": { "object": {
                "id": "cs_2", "metadata": { "order_no": "TH2" }, "payment_status": "paid",
                "amount_total": 500, "currency": "jpy"
            } }
        });
        let WebhookEvent::Paid(e) = parse_event(&yen) else {
            panic!("yen session should settle")
        };
        assert_eq!((e.order_no.as_str(), e.amount_cents), ("TH2", Some(50_000)));
    }
}
