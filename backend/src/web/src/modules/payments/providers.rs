//! 内置的支付网关。新增一家：写一个实现 [`PaymentGateway`] 的类型，加到 [`builtin`]。
pub mod btcpay;
pub mod epay;
pub mod manual;
pub mod nowpayments;
pub mod stripe;

use super::gateway::PaymentGateway;
use std::sync::Arc;

/// 设置页「添加支付方式」按这个顺序列出。
pub fn builtin() -> Vec<Arc<dyn PaymentGateway>> {
    vec![
        Arc::new(manual::Manual),
        Arc::new(stripe::Stripe),
        Arc::new(epay::EPay),
        Arc::new(btcpay::BtcPay),
        Arc::new(nowpayments::NowPayments),
    ]
}
