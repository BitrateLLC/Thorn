//! 易支付（彩虹易支付及兼容接口）：跳转 `submit.php`，异步通知用 MD5 签名，应答 `success`。
//! 很多支付宝、微信和 USDT 收款服务都兼容这套接口。
use crate::modules::payments::contracts::{FieldSpec, GatewayMeta, PaymentChannel};
use crate::modules::payments::crypto::{ct_eq, form_encode, hex, md5, parse_form};
use crate::modules::payments::gateway::{
    BoxFuture, CheckoutRequest, CheckoutResult, PaidEvent, PaymentGateway, WebhookContext,
    WebhookEvent, WebhookOutcome, WebhookReply, money, parse_money,
};
use crate::shared::errors::{AppError, AppResult};
use serde_json::json;
use std::collections::BTreeMap;

pub struct EPay;

/// 去掉 `sign`、`sign_type` 和空值，按键排序拼成 `a=1&b=2`，末尾接商户密钥后取 MD5。
pub fn sign(params: &BTreeMap<String, String>, key: &str) -> String {
    let joined = params
        .iter()
        .filter(|(k, v)| k.as_str() != "sign" && k.as_str() != "sign_type" && !v.is_empty())
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    hex(&md5(format!("{joined}{key}").as_bytes()))
}

fn submit_url(channel: &PaymentChannel) -> String {
    let base = channel.get("api_url").trim_end_matches('/');
    if base.ends_with(".php") {
        base.to_string()
    } else {
        format!("{base}/submit.php")
    }
}

/// 校验通知参数并取出付款结果。
pub fn parse_notify(
    params: &BTreeMap<String, String>,
    pid: &str,
    key: &str,
) -> AppResult<WebhookEvent> {
    let given = params
        .get("sign")
        .ok_or_else(|| AppError::bad_request("epay notify has no sign"))?;
    let expected = sign(params, key);
    if !ct_eq(
        expected.as_bytes(),
        given.trim().to_ascii_lowercase().as_bytes(),
    ) {
        return Err(AppError::bad_request("epay sign does not match"));
    }
    if params.get("pid").map(String::as_str) != Some(pid) {
        return Err(AppError::bad_request("epay notify is for another merchant"));
    }
    let status = params.get("trade_status").map(String::as_str).unwrap_or("");
    if status != "TRADE_SUCCESS" {
        return Ok(WebhookEvent::Ignored(format!("trade_status={status}")));
    }
    let order_no = params
        .get("out_trade_no")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| AppError::bad_request("epay notify has no out_trade_no"))?;
    Ok(WebhookEvent::Paid(PaidEvent {
        order_no: order_no.clone(),
        provider_trade_no: params.get("trade_no").filter(|v| !v.is_empty()).cloned(),
        amount_cents: params.get("money").and_then(|m| parse_money(m)),
        currency: Some("CNY".into()),
    }))
}

impl PaymentGateway for EPay {
    fn meta(&self) -> GatewayMeta {
        GatewayMeta {
            kind: "epay",
            label: "易支付",
            description: "兼容彩虹易支付接口的聚合收款：支付宝、微信支付、QQ 钱包，部分服务商也支持 USDT。",
            docs_url: "",
            uses_webhook: true,
            webhook_help: "下单时会把这个地址作为 notify_url 发给易支付，一般不用在对方后台另外填写。",
            currencies: vec!["CNY"],
            fields: vec![
                FieldSpec::url("api_url", "接口地址")
                    .required()
                    .placeholder("https://pay.example.com")
                    .help("填到域名即可，会自动加上 /submit.php；也可以直接填完整的 submit.php 地址。"),
                FieldSpec::text("pid", "商户 ID").required().placeholder("1000"),
                FieldSpec::secret("key", "商户密钥").required(),
                FieldSpec::select(
                    "pay_type",
                    "付款方式",
                    &[
                        ("alipay", "支付宝"),
                        ("wxpay", "微信支付"),
                        ("qqpay", "QQ 钱包"),
                        ("usdt", "USDT"),
                        ("cashier", "由用户在收银台选择"),
                    ],
                )
                .help("想同时提供支付宝和微信，可以添加两个易支付渠道，分别选不同的付款方式。"),
            ],
        }
    }

    fn create_checkout<'a>(
        &'a self,
        req: CheckoutRequest<'a>,
    ) -> BoxFuture<'a, AppResult<CheckoutResult>> {
        Box::pin(async move {
            let order = req.order;
            if !order.currency.eq_ignore_ascii_case("CNY") {
                return Err(AppError::bad_request("易支付只支持人民币（CNY）计价的套餐"));
            }
            let ch = req.channel;
            let mut params: BTreeMap<String, String> = BTreeMap::new();
            params.insert("pid".into(), ch.get("pid").into());
            // cashier：不传 type，由用户在易支付收银台自己选
            let pay_type = match ch.get("pay_type") {
                "cashier" => "",
                other => other,
            };
            params.insert("type".into(), pay_type.into());
            params.insert("out_trade_no".into(), order.order_no.clone());
            params.insert("notify_url".into(), req.notify_url.clone());
            params.insert("return_url".into(), req.return_url.clone());
            params.insert("name".into(), req.plan_name.chars().take(60).collect());
            params.insert("money".into(), money(order.amount_cents));
            params.retain(|_, v| !v.is_empty());
            let signature = sign(&params, ch.get("key"));
            params.insert("sign".into(), signature);
            params.insert("sign_type".into(), "MD5".into());
            let pairs: Vec<(&String, &String)> = params.iter().collect();
            let url = format!("{}?{}", submit_url(ch), form_encode(&pairs));
            Ok(CheckoutResult {
                checkout_url: Some(url),
                instructions: None,
                provider_trade_no: None,
                metadata: json!({ "pay_type": ch.get("pay_type") }),
            })
        })
    }

    fn handle_webhook<'a>(
        &'a self,
        ctx: WebhookContext<'a>,
    ) -> BoxFuture<'a, AppResult<WebhookOutcome>> {
        Box::pin(async move {
            // 有的实现用 GET 查询串，有的用 POST 表单；都收。
            let mut params: BTreeMap<String, String> =
                parse_form(&ctx.request.query).into_iter().collect();
            if let Ok(body) = std::str::from_utf8(&ctx.request.body) {
                params.extend(parse_form(body.trim()));
            }
            let event = parse_notify(&params, ctx.channel.get("pid"), ctx.channel.get("key"))?;
            Ok(WebhookOutcome {
                event,
                reply: WebhookReply::Text("success"),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notify(extra: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut p: BTreeMap<String, String> = [
            ("pid", "1001"),
            ("trade_no", "2026121412345"),
            ("out_trade_no", "TH1"),
            ("type", "alipay"),
            ("name", "Pro"),
            ("money", "35.00"),
            ("trade_status", "TRADE_SUCCESS"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        for (k, v) in extra {
            p.insert(k.to_string(), v.to_string());
        }
        let s = sign(&p, "secret");
        p.insert("sign".into(), s);
        p.insert("sign_type".into(), "MD5".into());
        p
    }

    #[test]
    fn sign_skips_empty_values_and_sign_fields() {
        let mut p = BTreeMap::new();
        p.insert("b".to_string(), "2".to_string());
        p.insert("a".to_string(), "1".to_string());
        p.insert("c".to_string(), String::new());
        p.insert("sign_type".to_string(), "MD5".to_string());
        assert_eq!(sign(&p, "KEY"), hex(&md5(b"a=1&b=2KEY")));
    }

    #[test]
    fn notifications_are_verified() {
        let ok = parse_notify(&notify(&[]), "1001", "secret").unwrap();
        assert_eq!(
            ok,
            WebhookEvent::Paid(PaidEvent {
                order_no: "TH1".into(),
                provider_trade_no: Some("2026121412345".into()),
                amount_cents: Some(3500),
                currency: Some("CNY".into()),
            })
        );
        assert!(parse_notify(&notify(&[]), "1001", "wrong").is_err());
        assert!(parse_notify(&notify(&[]), "9999", "secret").is_err());
        let mut tampered = notify(&[]);
        tampered.insert("money".into(), "0.01".into());
        assert!(parse_notify(&tampered, "1001", "secret").is_err());
        let waiting = parse_notify(
            &notify(&[("trade_status", "WAIT_BUYER_PAY")]),
            "1001",
            "secret",
        );
        assert!(matches!(waiting, Ok(WebhookEvent::Ignored(_))));
    }
}
