use super::common::to_order_view;
use crate::AppState;
use crate::modules::subscriptions::contracts::SubOrderView;
use crate::shared::errors::AppResult;
use std::collections::HashMap;

pub fn list_orders(state: &AppState, user_id: Option<i64>) -> AppResult<Vec<SubOrderView>> {
    let orders = state.subscriptions.list_orders(user_id)?;
    let users = state.iam.list_users()?;
    let plans = state.subscriptions.list_plans(false)?;
    let users_by_id: HashMap<i64, String> = users.into_iter().map(|u| (u.id, u.username)).collect();
    let plans_by_id: HashMap<i64, String> = plans.into_iter().map(|p| (p.id, p.name)).collect();

    Ok(orders
        .into_iter()
        .map(|o| to_order_view(o, &users_by_id, &plans_by_id))
        .collect())
}
