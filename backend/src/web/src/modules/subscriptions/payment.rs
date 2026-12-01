use crate::modules::subscriptions::contracts::PaymentProviderInfo;
use crate::shared::errors::{AppError, AppResult};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use thorn_data::entities::SubOrderEntity;

/// Checkout result returned when an order is initiated with a payment gateway.
#[derive(Debug, Clone)]
pub struct PaymentCheckoutResult {
    pub checkout_url: Option<String>,
    pub instructions: Option<String>,
    pub provider_trade_no: Option<String>,
    /// True if the provider settled payment synchronously (e.g. zero-cost plan or sandbox).
    pub auto_paid: bool,
    pub metadata: Value,
}

/// Verified webhook callback payload returned by a payment gateway implementation.
#[derive(Debug, Clone)]
pub struct VerifiedWebhook {
    pub order_no: String,
    pub provider_trade_no: Option<String>,
    pub paid: bool,
}

/// Pluggable payment gateway contract.
///
/// New payment providers (Alipay, WeChat Pay, EPay, Stripe, USDT, etc.) can be registered
/// in [`PaymentRegistry`] without modifying subscription order or activation logic.
pub trait PaymentGateway: Send + Sync {
    fn info(&self) -> PaymentProviderInfo;

    fn create_checkout(
        &self,
        order: &SubOrderEntity,
        plan_name: &str,
    ) -> AppResult<PaymentCheckoutResult>;

    fn verify_webhook(
        &self,
        headers: &HashMap<String, String>,
        body: &[u8],
    ) -> AppResult<VerifiedWebhook>;
}

/// Built-in default provider: zero-cost plans settle immediately; paid plans await admin confirmation
/// (or future external gateway settlement).
pub struct ManualPaymentGateway;

impl PaymentGateway for ManualPaymentGateway {
    fn info(&self) -> PaymentProviderInfo {
        PaymentProviderInfo {
            code: "manual".to_string(),
            name: "人工审核 / 预留支付渠道".to_string(),
            description: "0 元套餐立即开通；付费订单生成待支付单据，支持管理员后台确认开通，或后续挂载第三方支付网关自动回调。".to_string(),
            enabled: true,
            requires_redirect: false,
        }
    }

    fn create_checkout(
        &self,
        order: &SubOrderEntity,
        plan_name: &str,
    ) -> AppResult<PaymentCheckoutResult> {
        if order.amount_cents <= 0 {
            return Ok(PaymentCheckoutResult {
                checkout_url: None,
                instructions: Some(format!("免费套餐「{plan_name}」已自动开通")),
                provider_trade_no: Some(format!("FREE-{}", order.order_no)),
                auto_paid: true,
                metadata: json!({ "auto_settled": true, "reason": "free_plan" }),
            });
        }
        Ok(PaymentCheckoutResult {
            checkout_url: None,
            instructions: Some(format!(
                "订单 {} 已创建（{} {:.2}），请联系管理员确认收款或在支付网关接入后自动结算。",
                order.order_no,
                order.currency,
                order.amount_cents as f64 / 100.0
            )),
            provider_trade_no: None,
            auto_paid: false,
            metadata: json!({ "mode": "manual_confirm" }),
        })
    }

    fn verify_webhook(
        &self,
        _headers: &HashMap<String, String>,
        _body: &[u8],
    ) -> AppResult<VerifiedWebhook> {
        Err(AppError::bad_request(
            "manual payment provider does not accept external webhooks; confirm via admin API or register a payment gateway",
        ))
    }
}

#[derive(Clone)]
pub struct PaymentRegistry {
    providers: Arc<HashMap<String, Arc<dyn PaymentGateway>>>,
}

impl Default for PaymentRegistry {
    fn default() -> Self {
        let mut map: HashMap<String, Arc<dyn PaymentGateway>> = HashMap::new();
        let manual = Arc::new(ManualPaymentGateway);
        map.insert(manual.info().code, manual);
        Self {
            providers: Arc::new(map),
        }
    }
}

impl PaymentRegistry {
    pub fn list(&self) -> Vec<PaymentProviderInfo> {
        let mut out: Vec<_> = self.providers.values().map(|g| g.info()).collect();
        out.sort_by(|a, b| a.code.cmp(&b.code));
        out
    }

    pub fn get(&self, code: &str) -> Option<Arc<dyn PaymentGateway>> {
        self.providers.get(code).cloned()
    }
}
