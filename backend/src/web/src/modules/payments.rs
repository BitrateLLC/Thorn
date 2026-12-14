//! 支付：渠道配置（系统设置 → 支付设置）、可插拔的支付网关实现与回调入口。
//!
//! 接一家新的支付只需要在 `providers` 下实现 [`gateway::PaymentGateway`]，再在
//! [`providers::builtin`] 里注册；设置页会按网关声明的字段自动生成表单。
pub mod contracts;
pub mod controller;
pub mod crypto;
pub mod features;
pub mod gateway;
pub mod providers;
pub mod repositories;

use gateway::PaymentGateways;
use repositories::PaymentRepository;

/// 支付在 `AppState` 里的入口：已注册的网关与渠道配置。
#[derive(Clone)]
pub struct Payments {
    pub gateways: PaymentGateways,
    pub settings: PaymentRepository,
}
