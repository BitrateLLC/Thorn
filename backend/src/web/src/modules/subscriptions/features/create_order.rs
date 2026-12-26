use super::common::{MAX_PENDING_ORDERS_PER_USER, order_title, to_order_view};
use super::coupons::{blocked_by_term, resolve_coupon};
use crate::AppState;
use crate::modules::payments::features::{FREE_CHANNEL, resolve_channel, start_checkout};
use crate::modules::payments::gateway::CheckoutResult;
use crate::modules::subscriptions::contracts::{CreateOrderReq, SubOrderView};
use crate::modules::subscriptions::repositories::{NewOrder, OrderCoupon};
use crate::modules::subscriptions::terms::{self, PlanBilling, Term};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{
    generate_base64_bytes, generate_order_no, generate_random_password, generate_sub_token,
    generate_uuid_v4,
};
use chrono::Utc;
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
    let billing = PlanBilling::of(&plan);
    let months = billing.check_months(req.months)?;
    let price = billing.price(plan.price_cents, months);
    let held = state.subscriptions.get_subscription_by_user(user.id)?;
    if !Term::of_order(months, &plan).is_forever()
        && held.is_some_and(|h| {
            h.expires_at.is_none() && terms::continues(&h, &plan, Utc::now().timestamp())
        })
    {
        return Err(AppError::conflict("你的这个套餐永久有效，不需要续费"));
    }
    let coupon = match req.coupon_code.as_deref().map(str::trim) {
        Some(code) if !code.is_empty() => {
            Some(resolve_coupon(state, user.id, &plan, price, months, code)?)
        }
        _ => None,
    };
    if coupon
        .as_ref()
        .is_some_and(|(c, _)| blocked_by_term(c, &billing, months))
    {
        return Err(AppError::conflict("这个优惠码不能和长期折扣一起用"));
    }
    let discount = coupon.as_ref().map_or(0, |(_, d)| *d);
    let amount = price - discount;

    // 0 元订单（免费套餐或全额优惠）直接开通，不经过任何支付渠道
    let channel = if amount <= 0 {
        None
    } else {
        Some(resolve_channel(
            state,
            &req.payment_provider.trim().to_ascii_lowercase(),
            &plan.currency,
        )?)
    };
    let provider_code = channel
        .as_ref()
        .map_or(FREE_CHANNEL.to_string(), |c| c.channel.code.clone());

    let order_no = generate_order_no();
    let mut order = state.subscriptions.insert_order_checked(&NewOrder {
        order_no: &order_no,
        user_id: user.id,
        plan_id: plan.id,
        list_price_cents: plan.price_cents,
        amount_cents: amount,
        currency: &plan.currency,
        months,
        payment_provider: &provider_code,
        metadata_json: "{}",
        max_pending_per_user: MAX_PENDING_ORDERS_PER_USER,
        coupon: coupon.as_ref().map(|(c, d)| OrderCoupon {
            id: c.id,
            code: &c.code,
            discount_cents: *d,
            max_uses: c.max_uses,
            per_user_limit: c.per_user_limit,
        }),
    })?;

    let title = order_title(&plan.name, months);
    let checkout = match &channel {
        Some(resolved) => match start_checkout(state, resolved, &order, &title).await {
            Ok(c) => c,
            Err(e) => {
                // 支付平台下单失败：取消这笔订单，不占用待支付名额和优惠码次数
                let _ = state.subscriptions.mark_order_cancelled(&order.order_no);
                return Err(e);
            }
        },
        None => CheckoutResult {
            instructions: Some(format!("免费套餐「{}」已自动开通", plan.name)),
            provider_trade_no: Some(format!("FREE-{}", order.order_no)),
            metadata: json!({ "auto_settled": true }),
            ..Default::default()
        },
    };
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

    if channel.is_none() {
        let (settled_order, _) = state.subscriptions.settle_order_and_activate(
            &order.order_no,
            checkout.provider_trade_no.as_deref(),
            &plan,
            &generate_sub_token(),
            &generate_uuid_v4(),
            &generate_random_password(24),
            &generate_base64_bytes(16),
            &generate_base64_bytes(32),
        )?;
        order = settled_order;
        state.sync.changed("free order auto-activated");
    }

    let users_by_id = HashMap::from([(user.id, user.username)]);
    let plans_by_id = HashMap::from([(plan.id, plan.name)]);
    Ok(to_order_view(order, &users_by_id, &plans_by_id))
}
