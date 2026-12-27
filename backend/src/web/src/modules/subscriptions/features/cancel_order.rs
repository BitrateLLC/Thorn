use super::common::to_order_view;
use crate::AppState;
use crate::modules::subscriptions::contracts::SubOrderView;
use crate::shared::errors::{AppError, AppResult};
use std::collections::HashMap;

pub fn cancel_order(
    state: &AppState,
    order_no: &str,
    owner_user_id: Option<i64>,
) -> AppResult<SubOrderView> {
    let existing = state.subscriptions.require_order_by_no(order_no)?;
    if owner_user_id.is_some() && existing.user_id != owner_user_id {
        return Err(AppError::forbidden("无权操作他人订单"));
    }
    let order = state.subscriptions.mark_order_cancelled(order_no)?;
    let plan = state.subscriptions.require_plan(order.plan_id)?;
    let users_by_id = match order.user_id {
        Some(id) => HashMap::from([(id, state.iam.require_user(id)?.username)]),
        None => HashMap::new(),
    };
    let plans_by_id = HashMap::from([(plan.id, plan.name)]);
    Ok(to_order_view(order, &users_by_id, &plans_by_id))
}
