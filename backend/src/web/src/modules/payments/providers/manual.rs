//! 人工确认：生成待支付订单，管理员在订单管理里「确认收款并开通」。
use crate::modules::payments::contracts::{FieldSpec, GatewayMeta};
use crate::modules::payments::gateway::{
    BoxFuture, CheckoutRequest, CheckoutResult, PaymentGateway, WebhookContext, WebhookOutcome,
    money,
};
use crate::shared::errors::{AppError, AppResult};
use serde_json::json;

pub struct Manual;

impl PaymentGateway for Manual {
    fn meta(&self) -> GatewayMeta {
        GatewayMeta {
            kind: "manual",
            label: "人工确认",
            description: "用户下单后按你写的付款说明转账，你在订单管理里确认收款并开通。",
            docs_url: "",
            uses_webhook: false,
            webhook_help: "",
            currencies: vec![],
            fields: vec![
                FieldSpec::textarea("instructions", "付款说明")
                    .placeholder("例如：请转账到 xxx 并在备注里写上订单号 {order_no}，金额 {amount}")
                    .help("下单后显示给用户。可用 {order_no} 和 {amount}；留空则提示用户联系管理员确认收款。"),
            ],
        }
    }

    fn create_checkout<'a>(
        &'a self,
        req: CheckoutRequest<'a>,
    ) -> BoxFuture<'a, AppResult<CheckoutResult>> {
        Box::pin(async move {
            let order = req.invoice;
            let amount = format!("{} {}", order.currency, money(order.amount_cents));
            let custom = req.channel.get("instructions");
            let instructions = if custom.is_empty() {
                format!(
                    "订单 {} 已创建（{amount}），请联系管理员确认收款或在支付网关接入后自动结算。",
                    order.order_no
                )
            } else {
                custom
                    .replace("{order_no}", &order.order_no)
                    .replace("{amount}", &amount)
            };
            Ok(CheckoutResult {
                checkout_url: None,
                instructions: Some(instructions),
                provider_trade_no: None,
                metadata: json!({ "mode": "manual_confirm" }),
            })
        })
    }

    fn handle_webhook<'a>(
        &'a self,
        _ctx: WebhookContext<'a>,
    ) -> BoxFuture<'a, AppResult<WebhookOutcome>> {
        Box::pin(async move {
            Err(AppError::bad_request(
                "manual payments are confirmed in the admin console, not by webhook",
            ))
        })
    }
}
