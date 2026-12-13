use super::common::to_order_view;
use crate::AppState;
use crate::modules::subscriptions::contracts::{ConfirmOrderReq, SubOrderView};
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;
use crate::shared::security::{
    generate_base64_bytes, generate_random_password, generate_sub_token, generate_uuid_v4,
};
use std::collections::HashMap;

pub async fn confirm_order_paid(
    state: &AppState,
    order_no: &str,
    req: ConfirmOrderReq,
) -> AppResult<SubOrderView> {
    let existing = state.subscriptions.require_order_by_no(order_no)?;
    let plan = state.subscriptions.require_plan(existing.plan_id)?;
    let user = state.iam.require_user(existing.user_id)?;
    let (order, _) = state.subscriptions.settle_order_and_activate(
        order_no,
        req.provider_trade_no.as_deref(),
        &plan,
        &generate_sub_token(),
        &generate_uuid_v4(),
        &generate_random_password(24),
        &generate_base64_bytes(16),
        &generate_base64_bytes(32),
        true,
    )?;
    let _ = sync_online_node_users(state, None, "order confirmed paid").await;
    state.notify.order_paid(
        &order.order_no,
        &user.username,
        &plan.name,
        order.amount_cents,
        &order.currency,
    );

    let users_by_id = HashMap::from([(user.id, user.username)]);
    let plans_by_id = HashMap::from([(plan.id, plan.name)]);
    Ok(to_order_view(order, &users_by_id, &plans_by_id))
}
