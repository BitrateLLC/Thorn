//! NOWPayments（托管的加密货币收款：BTC、ETH、USDT 等上百种币）：建发票跳转付款，IPN 回调开通。
//! <https://documenter.getpostman.com/view/7907941/2s93JusNJt>
use crate::modules::payments::contracts::{FieldSpec, GatewayMeta, PaymentChannel};
use crate::modules::payments::crypto::{hex_eq, hmac_sha512};
use crate::modules::payments::gateway::{
    BoxFuture, CheckoutRequest, CheckoutResult, PaidEvent, PaymentGateway, WebhookContext,
    WebhookEvent, WebhookOutcome, WebhookReply, json_money, read_json, request_failed,
};
use crate::shared::errors::{AppError, AppResult};
use serde_json::{Value, json};

const DEFAULT_API: &str = "https://api.nowpayments.io";

pub struct NowPayments;

fn api_base(ch: &PaymentChannel) -> String {
    match ch.get("api_base").trim_end_matches('/') {
        "" => DEFAULT_API.to_string(),
        other => other.to_string(),
    }
}

fn id_string(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// `x-nowpayments-sig` 是对「键按字母排序、无空白的 JSON」做 HMAC-SHA512。
/// 先按原始请求体算（官方发来的本来就是排好序的），再按重新排序的 JSON 算。
pub fn verify_signature(header: &str, body: &[u8], secret: &str) -> AppResult<Value> {
    let value: Value =
        serde_json::from_slice(body).map_err(|_| AppError::bad_request("IPN body is not JSON"))?;
    let raw_ok = hex_eq(&hmac_sha512(secret.as_bytes(), body), header);
    // serde_json 的对象默认按键排序，to_string 输出无空白
    let sorted = serde_json::to_string(&value).unwrap_or_default();
    if raw_ok || hex_eq(&hmac_sha512(secret.as_bytes(), sorted.as_bytes()), header) {
        Ok(value)
    } else {
        Err(AppError::bad_request("x-nowpayments-sig does not match"))
    }
}

/// 只有 `finished` 才算付清（`partially_paid` 等不开通）。
pub fn payment_event(payment: &Value) -> WebhookEvent {
    let status = payment
        .get("payment_status")
        .and_then(Value::as_str)
        .unwrap_or("");
    if status != "finished" {
        return WebhookEvent::Ignored(format!("payment_status={status}"));
    }
    let Some(order_no) = id_string(payment.get("order_id")) else {
        return WebhookEvent::Ignored("payment without order_id".into());
    };
    WebhookEvent::Paid(PaidEvent {
        order_no,
        provider_trade_no: id_string(payment.get("payment_id")),
        amount_cents: payment.get("price_amount").and_then(json_money),
        currency: payment
            .get("price_currency")
            .and_then(Value::as_str)
            .map(str::to_ascii_uppercase),
    })
}

impl PaymentGateway for NowPayments {
    fn meta(&self) -> GatewayMeta {
        GatewayMeta {
            kind: "nowpayments",
            label: "NOWPayments",
            description: "托管的加密货币收款，支持 BTC、ETH、USDT（TRC20/ERC20）等，无需自建节点。",
            docs_url: "https://account.nowpayments.io/store-settings",
            uses_webhook: true,
            webhook_help: "下单时会把这个地址作为 ipn_callback_url 发过去；IPN Secret 在 NOWPayments 后台 Store Settings → Instant payment notifications 生成。",
            currencies: vec![],
            fields: vec![
                FieldSpec::secret("api_key", "API Key").required(),
                FieldSpec::secret("ipn_secret", "IPN Secret").required(),
                FieldSpec::text("pay_currency", "指定币种")
                    .placeholder("留空由用户在付款页选择")
                    .help("例如 btc、usdttrc20；填了就只收这一种。"),
                FieldSpec::url("api_base", "API 地址")
                    .placeholder(DEFAULT_API)
                    .help("测试时可填 https://api-sandbox.nowpayments.io。"),
            ],
        }
    }

    fn create_checkout<'a>(
        &'a self,
        req: CheckoutRequest<'a>,
    ) -> BoxFuture<'a, AppResult<CheckoutResult>> {
        Box::pin(async move {
            let order = req.order;
            let mut body = json!({
                "price_amount": order.amount_cents as f64 / 100.0,
                "price_currency": order.currency.to_ascii_lowercase(),
                "order_id": order.order_no,
                "order_description": req.plan_name,
                "ipn_callback_url": req.notify_url,
                "success_url": req.return_url,
                "cancel_url": req.return_url,
            });
            let pay_currency = req.channel.get("pay_currency");
            if !pay_currency.is_empty() {
                body["pay_currency"] = json!(pay_currency.to_ascii_lowercase());
            }
            let resp = req
                .http
                .post(format!("{}/v1/invoice", api_base(req.channel)))
                .header("x-api-key", req.channel.get("api_key"))
                .json(&body)
                .send()
                .await
                .map_err(|e| request_failed("NOWPayments", e))?;
            let invoice = read_json(resp, "NOWPayments").await?;
            let url = invoice.get("invoice_url").and_then(Value::as_str);
            let Some(url) = url else {
                return Err(AppError::bad_request("NOWPayments 没有返回付款页地址"));
            };
            let id = id_string(invoice.get("id"));
            Ok(CheckoutResult {
                checkout_url: Some(url.to_string()),
                instructions: None,
                provider_trade_no: id.clone(),
                metadata: json!({ "invoice_id": id }),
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
                .header("x-nowpayments-sig")
                .ok_or_else(|| AppError::bad_request("missing x-nowpayments-sig header"))?;
            let ipn = verify_signature(header, &ctx.request.body, ctx.channel.get("ipn_secret"))?;
            let reply = WebhookReply::Json(json!({ "received": true }));
            let event = payment_event(&ipn);
            if !matches!(event, WebhookEvent::Paid(_)) {
                return Ok(WebhookOutcome { event, reply });
            }
            // 回查付款状态再开通。
            let payment_id = id_string(ipn.get("payment_id"))
                .ok_or_else(|| AppError::bad_request("IPN has no payment_id"))?;
            let resp = ctx
                .http
                .get(format!("{}/v1/payment/{payment_id}", api_base(ctx.channel)))
                .header("x-api-key", ctx.channel.get("api_key"))
                .send()
                .await
                .map_err(|e| request_failed("NOWPayments", e))?;
            let payment = read_json(resp, "NOWPayments").await?;
            Ok(WebhookOutcome {
                event: payment_event(&payment),
                reply,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::payments::crypto::hex;

    #[test]
    fn signatures_accept_raw_or_resorted_bodies() {
        let unsorted = br#"{"payment_status":"finished","order_id":"TH1","payment_id":5077125051}"#;
        let sorted = br#"{"order_id":"TH1","payment_id":5077125051,"payment_status":"finished"}"#;
        let sig = hex(&hmac_sha512(b"ipn", sorted));
        assert!(verify_signature(&sig, sorted, "ipn").is_ok());
        assert!(verify_signature(&sig, unsorted, "ipn").is_ok());
        assert!(verify_signature(&sig, sorted, "other").is_err());
    }

    #[test]
    fn only_finished_payments_settle() {
        let finished = json!({
            "payment_id": 5077125051u64, "payment_status": "finished", "order_id": "TH1",
            "price_amount": 35, "price_currency": "usd"
        });
        assert_eq!(
            payment_event(&finished),
            WebhookEvent::Paid(PaidEvent {
                order_no: "TH1".into(),
                provider_trade_no: Some("5077125051".into()),
                amount_cents: Some(3500),
                currency: Some("USD".into()),
            })
        );
        let mut partial = finished.clone();
        partial["payment_status"] = json!("partially_paid");
        assert!(matches!(payment_event(&partial), WebhookEvent::Ignored(_)));
    }
}
