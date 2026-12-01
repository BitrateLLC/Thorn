use super::common::{MAX_PENDING_ORDERS_PER_USER, to_order_view};
use crate::AppState;
use crate::modules::subscriptions::contracts::{CreateOrderReq, SubOrderView};
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{
    generate_base64_bytes, generate_order_no, generate_random_password, generate_sub_token,
    generate_uuid_v4,
};
use serde_json::json;
use std::collections::HashMap;

pub async fn create_order(
    state: &AppState,
    user_id: i64,
    req: CreateOrderReq,
) -> AppResult<SubOrderView> {
    let user = state.iam.require_user(user_id)?;
    let plan = state.subscriptions.require_plan(req.plan_id)?;
    if !plan.enabled || !plan.visible {
        return Err(AppError::bad_request("该套餐当前不可购买"));
    }
    let provider_code = req.payment_provider.trim().to_ascii_lowercase();
    let gateway = state
        .payments
        .get(&provider_code)
        .ok_or_else(|| AppError::bad_request(format!("未注册的支付渠道: {provider_code}")))?;

    let order_no = generate_order_no();
    let mut order = state.subscriptions.insert_order_checked(
        &order_no,
        user.id,
        plan.id,
        plan.price_cents,
        &plan.currency,
        &provider_code,
        "{}",
        MAX_PENDING_ORDERS_PER_USER,
    )?;

    let checkout = gateway.create_checkout(&order, &plan.name)?;
    let meta = json!({
        "instructions": checkout.instructions,
        "checkout_url": checkout.checkout_url,
        "provider": checkout.metadata,
    });
    order = state.subscriptions.update_order_checkout(
        &order.order_no,
        checkout.provider_trade_no.as_deref(),
        &meta.to_string(),
    )?;

    if checkout.auto_paid {
        let (settled_order, _) = state.subscriptions.settle_order_and_activate(
            &order.order_no,
            checkout.provider_trade_no.as_deref(),
            &plan,
            &generate_sub_token(),
            &generate_uuid_v4(),
            &generate_random_password(24),
            &generate_base64_bytes(16),
            &generate_base64_bytes(32),
            true,
        )?;
        order = settled_order;
        let _ = sync_online_node_users(state, None, "free order auto-activated").await;
    }

    let users_by_id = HashMap::from([(user.id, user.username)]);
    let plans_by_id = HashMap::from([(plan.id, plan.name)]);
    Ok(to_order_view(order, &users_by_id, &plans_by_id))
}
