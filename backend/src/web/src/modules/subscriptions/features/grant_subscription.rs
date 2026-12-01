use super::common::{
    activate_plan_for_user, to_sub_view, validate_duration_days, validate_opt_traffic_limit,
};
use crate::AppState;
use crate::modules::subscriptions::contracts::{GrantSubscriptionReq, UserSubscriptionView};
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;

pub async fn grant_subscription(
    state: &AppState,
    req: GrantSubscriptionReq,
) -> AppResult<UserSubscriptionView> {
    let user = state.iam.require_user(req.user_id)?;
    let plan = state.subscriptions.require_plan(req.plan_id)?;
    if !plan.enabled {
        return Err(AppError::bad_request("该套餐已停用，无法新发放"));
    }
    let duration_override = match req.duration_days {
        Some(d) => Some(validate_duration_days(d)?),
        None => None,
    };
    let traffic_override = validate_opt_traffic_limit(req.traffic_limit_bytes)?;
    let sub = activate_plan_for_user(
        state,
        user.id,
        &plan,
        duration_override,
        traffic_override,
        req.reset_usage,
    )
    .await?;
    let now = Utc::now().timestamp();
    Ok(to_sub_view(
        sub,
        Some(&user.username),
        Some(&user.display_name),
        Some(&plan),
        now,
    ))
}
