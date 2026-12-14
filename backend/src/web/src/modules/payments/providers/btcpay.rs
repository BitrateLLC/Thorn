//! BTCPay Server（自建，比特币链上与闪电网络）：Greenfield API 建发票，`InvoiceSettled` 回调开通。
//! <https://docs.btcpayserver.org/API/Greenfield/v1/>
use crate::modules::payments::contracts::{FieldSpec, GatewayMeta, PaymentChannel};
use crate::modules::payments::crypto::{hex_eq, hmac_sha256};
use crate::modules::payments::gateway::{
    BoxFuture, CheckoutRequest, CheckoutResult, PaidEvent, PaymentGateway, WebhookContext,
    WebhookEvent, WebhookOutcome, WebhookReply, json_money, money, read_json, request_failed,
};
use crate::shared::errors::{AppError, AppResult};
use serde_json::{Value, json};

pub struct BtcPay;

fn store_url(ch: &PaymentChannel) -> String {
    format!(
        "{}/api/v1/stores/{}",
        ch.get("server_url").trim_end_matches('/'),
        ch.get("store_id")
    )
}

/// `BTCPay-Sig: sha256=<hex>`，对原始请求体做 HMAC-SHA256。
pub fn verify_signature(header: &str, body: &[u8], secret: &str) -> AppResult<()> {
    let given = header
        .trim()
        .strip_prefix("sha256=")
        .unwrap_or(header.trim());
    if hex_eq(&hmac_sha256(secret.as_bytes(), body), given) {
        Ok(())
    } else {
        Err(AppError::bad_request("BTCPay-Sig does not match"))
    }
}

/// 从 Greenfield 发票取出付款结果；只有 `Settled` 才算付清。
pub fn invoice_event(invoice: &Value) -> WebhookEvent {
    let status = invoice.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "Settled" {
        return WebhookEvent::Ignored(format!("invoice status {status}"));
    }
    let Some(order_no) = invoice.pointer("/metadata/orderId").and_then(Value::as_str) else {
        return WebhookEvent::Ignored("invoice without orderId".into());
    };
    WebhookEvent::Paid(PaidEvent {
        order_no: order_no.to_string(),
        provider_trade_no: invoice
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string),
        amount_cents: invoice.get("amount").and_then(json_money),
        currency: invoice
            .get("currency")
            .and_then(Value::as_str)
            .map(str::to_ascii_uppercase),
    })
}

impl PaymentGateway for BtcPay {
    fn meta(&self) -> GatewayMeta {
        GatewayMeta {
            kind: "btcpay",
            label: "BTCPay Server",
            description: "自建的比特币收款（链上和闪电网络），不经过第三方，按套餐的法币价格实时折算。",
            docs_url: "https://docs.btcpayserver.org/API/Greenfield/v1/",
            uses_webhook: true,
            webhook_help: "在 BTCPay 店铺 Settings → Webhooks 新建，Payload URL 填这个地址，事件至少勾选 Invoice settled，再把生成的 Secret 填到上面。",
            currencies: vec![],
            fields: vec![
                FieldSpec::url("server_url", "服务器地址")
                    .required()
                    .placeholder("https://btcpay.example.com"),
                FieldSpec::text("store_id", "Store ID")
                    .required()
                    .help("店铺 Settings → General 里的 Store ID。"),
                FieldSpec::secret("api_key", "API Key")
                    .required()
                    .help("账号 API Keys 里创建，需要 Create invoice 和 View invoices 权限。"),
                FieldSpec::secret("webhook_secret", "Webhook Secret").required(),
            ],
        }
    }

    fn create_checkout<'a>(
        &'a self,
        req: CheckoutRequest<'a>,
    ) -> BoxFuture<'a, AppResult<CheckoutResult>> {
        Box::pin(async move {
            let order = req.order;
            let resp = req
                .http
                .post(format!("{}/invoices", store_url(req.channel)))
                .header(
                    "Authorization",
                    format!("token {}", req.channel.get("api_key")),
                )
                .json(&json!({
                    "amount": money(order.amount_cents),
                    "currency": order.currency.to_ascii_uppercase(),
                    "metadata": { "orderId": order.order_no, "itemDesc": req.plan_name },
                    "checkout": { "redirectURL": req.return_url, "redirectAutomatically": true },
                }))
                .send()
                .await
                .map_err(|e| request_failed("BTCPay", e))?;
            let invoice = read_json(resp, "BTCPay").await?;
            let link = invoice.get("checkoutLink").and_then(Value::as_str);
            let id = invoice.get("id").and_then(Value::as_str);
            let (Some(link), Some(id)) = (link, id) else {
                return Err(AppError::bad_request("BTCPay 没有返回付款页地址"));
            };
            Ok(CheckoutResult {
                checkout_url: Some(link.to_string()),
                instructions: None,
                provider_trade_no: Some(id.to_string()),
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
                .header("btcpay-sig")
                .ok_or_else(|| AppError::bad_request("missing BTCPay-Sig header"))?;
            verify_signature(header, &ctx.request.body, ctx.channel.get("webhook_secret"))?;
            let event: Value = serde_json::from_slice(&ctx.request.body)
                .map_err(|_| AppError::bad_request("BTCPay event is not JSON"))?;
            let reply = WebhookReply::Json(json!({ "received": true }));
            let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
            if kind != "InvoiceSettled" {
                return Ok(WebhookOutcome {
                    event: WebhookEvent::Ignored(kind.to_string()),
                    reply,
                });
            }
            if event.get("storeId").and_then(Value::as_str) != Some(ctx.channel.get("store_id")) {
                return Err(AppError::bad_request("BTCPay event is for another store"));
            }
            let invoice_id = event
                .get("invoiceId")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::bad_request("BTCPay event has no invoiceId"))?;
            // 不只信回调内容：回查发票确认状态和金额。
            let resp = ctx
                .http
                .get(format!("{}/invoices/{invoice_id}", store_url(ctx.channel)))
                .header(
                    "Authorization",
                    format!("token {}", ctx.channel.get("api_key")),
                )
                .send()
                .await
                .map_err(|e| request_failed("BTCPay", e))?;
            let invoice = read_json(resp, "BTCPay").await?;
            Ok(WebhookOutcome {
                event: invoice_event(&invoice),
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
    fn signature_and_invoice_status_are_checked() {
        let body = br#"{"type":"InvoiceSettled"}"#;
        let sig = format!("sha256={}", hex(&hmac_sha256(b"s3cret", body)));
        assert!(verify_signature(&sig, body, "s3cret").is_ok());
        assert!(verify_signature(&sig, body, "other").is_err());
        assert!(verify_signature(&sig, b"{}", "s3cret").is_err());

        let settled = json!({
            "id": "inv1", "status": "Settled", "amount": "54.40", "currency": "CNY",
            "metadata": { "orderId": "TH1" }
        });
        assert_eq!(
            invoice_event(&settled),
            WebhookEvent::Paid(PaidEvent {
                order_no: "TH1".into(),
                provider_trade_no: Some("inv1".into()),
                amount_cents: Some(5440),
                currency: Some("CNY".into()),
            })
        );
        let mut processing = settled.clone();
        processing["status"] = json!("Processing");
        assert!(matches!(
            invoice_event(&processing),
            WebhookEvent::Ignored(_)
        ));
    }
}
