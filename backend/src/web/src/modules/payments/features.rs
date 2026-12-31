use super::contracts::{
    FieldKind, GatewayMeta, PaymentChannel, PaymentChannelView, PaymentSettings,
    PaymentSettingsView, UpdatePaymentSettingsReq,
};
use super::gateway::{
    CheckoutRequest, CheckoutResult, Invoice, PaidEvent, PaymentGateway, PaymentGateways,
    WebhookContext, WebhookEvent, WebhookReply, WebhookRequest,
};
use crate::AppState;
use crate::modules::subscriptions::contracts::{ConfirmOrderReq, PaymentProviderInfo};
use crate::modules::subscriptions::features::{confirm_order_paid, order_title};
use crate::modules::subscriptions::repositories::BUYER_IS_GONE;
use crate::modules::{balance, idc};
use crate::shared::errors::{AppError, AppResult};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use thorn_data::entities::SubOrderEntity;

/// 免费订单（0 元套餐或全额优惠）的渠道代码，不对应任何网关。
pub const FREE_CHANNEL: &str = "free";

pub fn webhook_path(code: &str) -> String {
    format!("/api/v1/payments/webhook/{code}")
}

fn is_http_url(s: &str) -> bool {
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.starts_with('/') && !r.contains(char::is_whitespace))
}

fn secret_keys(meta: &GatewayMeta) -> Vec<&'static str> {
    meta.fields
        .iter()
        .filter(|f| f.kind == FieldKind::Secret)
        .map(|f| f.key)
        .collect()
}

fn to_view(settings: PaymentSettings, gateways: &PaymentGateways) -> PaymentSettingsView {
    let public_url = settings.public_url;
    let channels = settings
        .channels
        .into_iter()
        .map(|ch| {
            let meta = gateways.get(&ch.kind).map(|g| g.meta());
            let secrets = meta.as_ref().map(secret_keys).unwrap_or_default();
            let webhook_url = meta
                .as_ref()
                .filter(|m| m.uses_webhook && !public_url.is_empty())
                .map(|_| format!("{public_url}{}", webhook_path(&ch.code)));
            let secrets_set = secrets
                .iter()
                .filter(|k| ch.config.get(**k).is_some_and(|v| !v.is_empty()))
                .map(|k| k.to_string())
                .collect();
            let config = ch
                .config
                .into_iter()
                .filter(|(k, _)| !secrets.contains(&k.as_str()))
                .collect();
            PaymentChannelView {
                code: ch.code,
                kind: ch.kind,
                name: ch.name,
                description: ch.description,
                enabled: ch.enabled,
                config,
                secrets_set,
                webhook_url,
            }
        })
        .collect();
    PaymentSettingsView {
        public_url,
        channels,
        gateways: gateways.metas(),
    }
}

pub fn get_settings(state: &AppState) -> AppResult<PaymentSettingsView> {
    let settings = state.payments.settings.load()?;
    Ok(to_view(settings, &state.payments.gateways))
}

fn valid_code(code: &str) -> bool {
    (2..=32).contains(&code.len())
        && code.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// 校验并整理提交的设置。留空的密钥沿用同一渠道（代码和类型都相同）已保存的值，
/// 但只在渠道的地址都没变时：能改设置的人看不到密钥，不能靠把地址改成自己的服务器拿到它。
pub fn normalize(
    req: UpdatePaymentSettingsReq,
    stored: &PaymentSettings,
    gateways: &PaymentGateways,
) -> AppResult<PaymentSettings> {
    let public_url = req.public_url.trim().trim_end_matches('/').to_string();
    if !public_url.is_empty() && !is_http_url(&public_url) {
        return Err(AppError::bad_request(
            "站点地址需以 http:// 或 https:// 开头",
        ));
    }
    let mut seen = HashSet::new();
    let mut channels = Vec::with_capacity(req.channels.len());
    for ch in req.channels {
        let code = ch.code.trim().to_ascii_lowercase();
        if !valid_code(&code) {
            return Err(AppError::bad_request(format!(
                "渠道代码「{code}」只能用小写字母、数字、- 和 _，长度 2~32"
            )));
        }
        if [FREE_CHANNEL, balance::CHANNEL].contains(&code.as_str()) {
            return Err(AppError::bad_request(format!(
                "渠道代码 {code} 是系统保留的"
            )));
        }
        if !seen.insert(code.clone()) {
            return Err(AppError::bad_request(format!("渠道代码 {code} 重复了")));
        }
        let kind = ch.kind.trim().to_string();
        let gateway = gateways
            .get(&kind)
            .ok_or_else(|| AppError::bad_request(format!("未知的支付方式: {kind}")))?;
        let meta = gateway.meta();
        let name = ch.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::bad_request(format!(
                "请填写渠道 {code} 的显示名称"
            )));
        }
        if name.chars().count() > 40 {
            return Err(AppError::bad_request("显示名称最多 40 个字"));
        }
        let description = ch.description.trim().to_string();
        if description.chars().count() > 200 {
            return Err(AppError::bad_request("渠道说明最多 200 个字"));
        }
        let old = stored
            .channels
            .iter()
            .find(|o| o.code == code && o.kind == kind);
        let field_value = |key: &str| ch.config.get(key).map(|v| v.trim()).unwrap_or_default();
        let moved = meta.fields.iter().any(|f| {
            f.kind == FieldKind::Url && old.is_some_and(|o| field_value(f.key) != o.get(f.key))
        });
        let mut config = BTreeMap::new();
        for field in &meta.fields {
            let mut value = ch
                .config
                .get(field.key)
                .map(|v| v.trim().to_string())
                .unwrap_or_default();
            if field.kind == FieldKind::Secret && value.is_empty() {
                let kept = old.and_then(|o| o.config.get(field.key)).cloned();
                if kept.is_some() && moved {
                    return Err(AppError::bad_request(format!(
                        "{name}：改了地址后，请重新填写{}",
                        field.label
                    )));
                }
                value = kept.unwrap_or_default();
            }
            if field.kind == FieldKind::Url && !value.is_empty() && !is_http_url(&value) {
                return Err(AppError::bad_request(format!(
                    "{name}：{} 需以 http:// 或 https:// 开头",
                    field.label
                )));
            }
            if field.kind == FieldKind::Select && !field.options.iter().any(|o| o.value == value) {
                return Err(AppError::bad_request(format!(
                    "{name}：{} 不是可选的值",
                    field.label
                )));
            }
            if ch.enabled && field.required && value.is_empty() {
                return Err(AppError::bad_request(format!(
                    "{name}：请填写{}",
                    field.label
                )));
            }
            if !value.is_empty() {
                config.insert(field.key.to_string(), value);
            }
        }
        if ch.enabled && meta.uses_webhook && public_url.is_empty() {
            return Err(AppError::bad_request(format!(
                "启用「{name}」前请先填写站点地址，支付平台要用它回调"
            )));
        }
        channels.push(PaymentChannel {
            code,
            kind,
            name,
            description,
            enabled: ch.enabled,
            config,
        });
    }
    Ok(PaymentSettings {
        public_url,
        channels,
    })
}

pub fn update_settings(
    state: &AppState,
    req: UpdatePaymentSettingsReq,
) -> AppResult<PaymentSettingsView> {
    let stored = state.payments.settings.load()?;
    let next = normalize(req, &stored, &state.payments.gateways)?;
    state.payments.settings.save(&next)?;
    Ok(to_view(next, &state.payments.gateways))
}

/// 用户下单页能选的支付方式。
pub fn portal_providers(state: &AppState) -> AppResult<Vec<PaymentProviderInfo>> {
    let settings = state.payments.settings.load()?;
    Ok(settings
        .channels
        .into_iter()
        .filter(|ch| ch.enabled)
        .filter_map(|ch| {
            let meta = state.payments.gateways.get(&ch.kind)?.meta();
            Some(PaymentProviderInfo {
                code: ch.code,
                kind: ch.kind,
                name: ch.name,
                description: ch.description,
                enabled: true,
                requires_redirect: meta.uses_webhook,
            })
        })
        .collect())
}

/// 下单时选定的渠道：必须已启用、支持该货币；在线支付还需要站点地址。
pub struct ResolvedChannel {
    pub channel: PaymentChannel,
    pub gateway: Arc<dyn PaymentGateway>,
    pub public_url: String,
}

pub fn resolve_channel(state: &AppState, code: &str, currency: &str) -> AppResult<ResolvedChannel> {
    let settings = state.payments.settings.load()?;
    let channel = settings
        .channels
        .into_iter()
        .find(|ch| ch.code == code && ch.enabled)
        .ok_or_else(|| AppError::bad_request("该支付方式暂不可用，请换一种"))?;
    let gateway = state
        .payments
        .gateways
        .get(&channel.kind)
        .ok_or_else(|| AppError::bad_request("该支付方式暂不可用，请换一种"))?;
    let meta = gateway.meta();
    if !meta.currencies.is_empty()
        && !meta
            .currencies
            .iter()
            .any(|c| c.eq_ignore_ascii_case(currency))
    {
        return Err(AppError::bad_request(format!(
            "「{}」不支持 {currency} 计价",
            channel.name
        )));
    }
    if meta.uses_webhook && settings.public_url.is_empty() {
        return Err(AppError::bad_request(
            "管理员还没有填写站点地址，暂时无法在线支付",
        ));
    }
    Ok(ResolvedChannel {
        channel,
        gateway,
        public_url: settings.public_url,
    })
}

pub async fn start_checkout(
    state: &AppState,
    resolved: &ResolvedChannel,
    invoice: &Invoice,
) -> AppResult<CheckoutResult> {
    let base = &resolved.public_url;
    let req = CheckoutRequest {
        channel: &resolved.channel,
        invoice,
        return_url: format!("{base}/portal?tab=orders&order={}", invoice.order_no),
        notify_url: format!("{base}{}", webhook_path(&resolved.channel.code)),
        http: state.payments.gateways.http(),
    };
    resolved.gateway.create_checkout(req).await
}

/// 处理支付平台的回调：验签、核对金额后开通订单，返回给平台的应答。
///
/// 停用的渠道仍然接收回调，免得停用前已付款的订单开通不了。
pub async fn handle_webhook(
    state: &AppState,
    code: &str,
    request: WebhookRequest,
) -> AppResult<WebhookReply> {
    let code = code.trim().to_ascii_lowercase();
    let settings = state.payments.settings.load()?;
    let channel = settings
        .channels
        .into_iter()
        .find(|ch| ch.code == code)
        .ok_or_else(|| AppError::not_found(format!("unknown payment channel '{code}'")))?;
    let gateway = state.payments.gateways.get(&channel.kind).ok_or_else(|| {
        AppError::not_found(format!("unknown payment gateway '{}'", channel.kind))
    })?;
    let outcome = gateway
        .handle_webhook(WebhookContext {
            channel: &channel,
            request: &request,
            http: state.payments.gateways.http(),
        })
        .await
        .inspect_err(|e| tracing::warn!(channel = %code, error = %e, "payment webhook rejected"))?;
    match outcome.event {
        WebhookEvent::Ignored(why) => {
            tracing::info!(channel = %code, event = %why, "payment webhook ignored");
        }
        WebhookEvent::Paid(event) => {
            settle(state, &channel, event).await.inspect_err(
                |e| tracing::warn!(channel = %code, error = %e, "payment webhook not settled"),
            )?;
        }
    }
    Ok(outcome.reply)
}

/// The buyer paid after their account was deleted. There is nothing to open up, but the money
/// is there: the order says so, and the administrators are told to pay it back.
fn settle_without_buyer(
    state: &AppState,
    order: &SubOrderEntity,
    provider_trade_no: Option<&str>,
) -> AppResult<()> {
    tracing::warn!(order = %order.order_no, "an order was paid, but the account is deleted");
    state
        .subscriptions
        .reopen_cancelled_order(&order.order_no)?;
    state
        .subscriptions
        .mark_order_paid(&order.order_no, provider_trade_no)?;
    let plan = state.subscriptions.require_plan(order.plan_id)?;
    state.notify.order_paid(
        &order.order_no,
        &format!(
            "{}（账户已删除，没有开通，需要退款）",
            order.deleted_username
        ),
        &order_title(&plan.name, order.months),
        order.amount_cents,
        &order.currency,
    );
    Ok(())
}

/// Opens a cancelled order again, now that it is paid. `false` if its discount is gone and the
/// money went to the buyer's balance.
fn reopen(
    state: &AppState,
    order: &SubOrderEntity,
    provider_trade_no: Option<&str>,
) -> AppResult<bool> {
    let user_id = order
        .user_id
        .ok_or_else(|| AppError::conflict(BUYER_IS_GONE))?;
    let plan = state.subscriptions.require_plan(order.plan_id)?;
    let title = order_title(&plan.name, order.months);
    let open = state
        .subscriptions
        .reopen_or_credit(order, user_id, provider_trade_no, &title)?;
    if !open {
        let user = state.iam.require_user(user_id)?;
        state.notify.order_paid(
            &order.order_no,
            &format!(
                "{}（取消后才付款，打折卡已用在别的订单，没有开通，已退到余额）",
                user.username
            ),
            &title,
            order.amount_cents,
            &order.currency,
        );
    }
    Ok(open)
}

/// Whether the payment is the one the order asked for: same channel, amount and currency.
fn check_payment(
    channel: &PaymentChannel,
    event: &PaidEvent,
    provider: &str,
    amount_cents: i64,
    currency: &str,
) -> AppResult<()> {
    let order_no = &event.order_no;
    if !provider.eq_ignore_ascii_case(&channel.code) {
        return Err(AppError::forbidden(format!(
            "order {order_no} was placed with '{provider}', not '{}'",
            channel.code
        )));
    }
    if event.amount_cents != Some(amount_cents) {
        return Err(AppError::bad_request(format!(
            "order {order_no} costs {amount_cents} but {} was paid",
            event
                .amount_cents
                .map_or("an unknown amount".to_string(), |a| a.to_string())
        )));
    }
    if let Some(paid_in) = &event.currency
        && !paid_in.eq_ignore_ascii_case(currency)
    {
        return Err(AppError::bad_request(format!(
            "order {order_no} is in {currency} but was paid in {paid_in}"
        )));
    }
    Ok(())
}

async fn settle(state: &AppState, channel: &PaymentChannel, event: PaidEvent) -> AppResult<()> {
    if let Some(order) = idc::orders::find(state, &event.order_no)? {
        check_payment(
            channel,
            &event,
            &order.provider,
            order.amount_cents,
            &order.currency,
        )?;
        return idc::orders::settle(state, &order.order_no, event.provider_trade_no.as_deref());
    }
    if let Some(order) = balance::topups::find(state, &event.order_no)? {
        check_payment(
            channel,
            &event,
            &order.payment_provider,
            order.amount_cents,
            &order.currency,
        )?;
        let trade_no = event.provider_trade_no.as_deref();
        return balance::topups::settle(state, &order.order_no, trade_no);
    }
    let order = state.subscriptions.require_order_by_no(&event.order_no)?;
    check_payment(
        channel,
        &event,
        &order.payment_provider,
        order.amount_cents,
        &order.currency,
    )?;
    let is_open = matches!(order.status.as_str(), "pending" | "cancelled");
    if order.user_id.is_none() && is_open {
        return settle_without_buyer(state, &order, event.provider_trade_no.as_deref());
    }
    match order.status.as_str() {
        // 平台重复投递
        "paid" | "refunded" => return Ok(()),
        "pending" => {}
        // 用户取消后又在支付页付了款：钱已经收到，照样开通
        "cancelled" => {
            tracing::warn!(order = %order.order_no, "cancelled order was paid");
            if !reopen(state, &order, event.provider_trade_no.as_deref())? {
                return Ok(());
            }
        }
        other => {
            tracing::warn!(order = %order.order_no, status = %other, "payment for an order that cannot be settled");
            return Ok(());
        }
    }
    let req = ConfirmOrderReq {
        provider_trade_no: event.provider_trade_no,
    };
    match confirm_order_paid(state, &order.order_no, req).await {
        Ok(_) => {
            tracing::info!(order = %order.order_no, channel = %channel.code, "order paid via webhook");
            Ok(())
        }
        // 同一笔付款的两次投递同时到达，另一次已经处理好了
        Err(e)
            if matches!(
                state
                    .subscriptions
                    .require_order_by_no(&order.order_no)?
                    .status
                    .as_str(),
                "paid" | "refunded"
            ) =>
        {
            tracing::debug!(order = %order.order_no, error = %e, "order already settled");
            Ok(())
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::payments::providers::builtin;
    use serde_json::json;

    fn req(value: serde_json::Value) -> UpdatePaymentSettingsReq {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn settings_keep_secrets_and_check_fields() {
        let gateways = PaymentGateways::new(builtin());
        let first = normalize(
            req(json!({
                "public_url": "https://panel.example.com/",
                "channels": [
                    { "code": "manual", "kind": "manual", "name": "人工确认", "enabled": true },
                    { "code": "Stripe", "kind": "stripe", "name": "信用卡", "enabled": true,
                      "config": { "secret_key": "sk_1", "webhook_secret": "whsec_1", "junk": "x" } }
                ]
            })),
            &PaymentSettings::default(),
            &gateways,
        )
        .unwrap();
        assert_eq!(first.public_url, "https://panel.example.com");
        assert_eq!(first.channels[1].code, "stripe");
        assert!(!first.channels[1].config.contains_key("junk"));

        // 留空的密钥沿用已保存的值，密钥不会出现在返回给浏览器的视图里
        let second = normalize(
            req(json!({
                "public_url": "https://panel.example.com",
                "channels": [{ "code": "stripe", "kind": "stripe", "name": "信用卡", "enabled": true,
                               "config": { "secret_key": "", "webhook_secret": "whsec_2" } }]
            })),
            &first,
            &gateways,
        )
        .unwrap();
        assert_eq!(second.channels[0].get("secret_key"), "sk_1");
        assert_eq!(second.channels[0].get("webhook_secret"), "whsec_2");
        let view = to_view(second.clone(), &gateways);
        assert!(view.channels[0].config.is_empty());
        assert_eq!(
            view.channels[0].secrets_set,
            vec!["secret_key", "webhook_secret"]
        );
        assert_eq!(
            view.channels[0].webhook_url.as_deref(),
            Some("https://panel.example.com/api/v1/payments/webhook/stripe")
        );

        let bad = |value| {
            normalize(req(value), &second, &gateways)
                .unwrap_err()
                .to_string()
        };
        assert!(bad(json!({ "channels": [{ "code": "stripe", "kind": "stripe", "name": "x", "enabled": true }] }))
            .contains("站点地址"));
        // 改了 API 地址，已保存的密钥就不再沿用：否则改成自己的服务器就能收到它
        let moved = |secret_key: &str| {
            normalize(
                req(json!({
                    "public_url": "https://panel.example.com",
                    "channels": [{ "code": "stripe", "kind": "stripe", "name": "信用卡", "enabled": true,
                                   "config": { "api_base": "https://attacker.example",
                                               "secret_key": secret_key, "webhook_secret": "whsec_3" } }]
                })),
                &second,
                &gateways,
            )
        };
        assert!(moved("").unwrap_err().to_string().contains("改了地址"));
        assert_eq!(
            moved("sk_new").unwrap().channels[0].get("secret_key"),
            "sk_new"
        );
        assert!(bad(json!({ "public_url": "https://a.b", "channels": [
            { "code": "ep", "kind": "epay", "name": "支付宝", "enabled": true, "config": { "pid": "1", "key": "k" } }
        ] }))
        .contains("接口地址"));
        assert!(
            bad(json!({ "channels": [
            { "code": "m", "kind": "manual", "name": "x" }
        ] }))
            .contains("渠道代码")
        );
        assert!(bad(json!({ "channels": [
            { "code": "aa", "kind": "manual", "name": "x" }, { "code": "aa", "kind": "manual", "name": "y" }
        ] }))
        .contains("重复"));
        assert!(
            bad(json!({ "channels": [{ "code": "free", "kind": "manual", "name": "x" }] }))
                .contains("保留")
        );
        assert!(
            bad(json!({ "channels": [{ "code": "pp", "kind": "paypal", "name": "x" }] }))
                .contains("未知")
        );
        // 停用的渠道可以先存着不填必填项
        assert!(normalize(
            req(json!({ "channels": [{ "code": "btc", "kind": "btcpay", "name": "BTC", "enabled": false }] })),
            &second,
            &gateways
        )
        .is_ok());
    }
}
