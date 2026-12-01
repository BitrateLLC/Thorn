use super::common::to_sub_view;
use crate::AppState;
use crate::modules::subscriptions::contracts::UserSubscriptionView;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;
use chrono::Utc;
use std::collections::HashMap;
use thorn_data::entities::SubPlanEntity;

pub async fn list_subscriptions(state: &AppState) -> AppResult<Vec<UserSubscriptionView>> {
    if state.subscriptions.expire_due_subscriptions().unwrap_or(0) > 0 {
        let _ = sync_online_node_users(state, None, "expired subscription eviction").await;
    }
    let subs = state.subscriptions.list_subscriptions()?;
    let users = state.iam.list_users()?;
    let plans = state.subscriptions.list_plans(false)?;

    let users_by_id: HashMap<i64, _> = users.into_iter().map(|u| (u.id, u)).collect();
    let plans_by_id: HashMap<i64, SubPlanEntity> = plans.into_iter().map(|p| (p.id, p)).collect();
    let now = Utc::now().timestamp();

    Ok(subs
        .into_iter()
        .map(|s| {
            let user = users_by_id.get(&s.user_id);
            let plan = s.plan_id.and_then(|pid| plans_by_id.get(&pid));
            to_sub_view(
                s,
                user.map(|u| u.username.as_str()),
                user.map(|u| u.display_name.as_str()),
                plan,
                now,
            )
        })
        .collect())
}
