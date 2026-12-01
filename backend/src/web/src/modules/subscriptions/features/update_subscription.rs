use super::common::{to_sub_view, validate_opt_traffic_limit};
use crate::AppState;
use crate::modules::subscriptions::contracts::{UpdateSubscriptionReq, UserSubscriptionView};
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;

pub async fn update_subscription(
    state: &AppState,
    user_id: i64,
    req: UpdateSubscriptionReq,
) -> AppResult<UserSubscriptionView> {
    let user = state.iam.require_user(user_id)?;
    let existing = state
        .subscriptions
        .get_subscription_by_user(user_id)?
        .ok_or_else(|| AppError::not_found(format!("user #{user_id} has no subscription")))?;
    let status = req.status.trim().to_ascii_lowercase();
    if !matches!(
        status.as_str(),
        "active" | "expired" | "quota_exceeded" | "suspended"
    ) {
        return Err(AppError::bad_request(
            "status 仅支持 active / expired / quota_exceeded / suspended",
        ));
    }
    let plan = match req.plan_id {
        Some(pid) => Some(state.subscriptions.require_plan(pid)?),
        None => None,
    };
    let traffic_limit_bytes = validate_opt_traffic_limit(req.traffic_limit_bytes)?;
    let speed_limit_bps = req.speed_limit_bps.filter(|&v| v > 0);
    let device_limit = req.device_limit.filter(|&v| v > 0);

    let sub = state.subscriptions.upsert_subscription(
        user_id,
        req.plan_id,
        &status,
        &existing.sub_token,
        &existing.proxy_uuid,
        &existing.proxy_password,
        &existing.ss2022_key_16,
        &existing.ss2022_key_32,
        traffic_limit_bytes,
        speed_limit_bps,
        device_limit,
        existing.started_at,
        req.expires_at.filter(|&v| v > 0),
        req.reset_usage,
    )?;
    let _ = sync_online_node_users(state, None, "subscription updated").await;
    let now = Utc::now().timestamp();
    Ok(to_sub_view(
        sub,
        Some(&user.username),
        Some(&user.display_name),
        plan.as_ref(),
        now,
    ))
}
