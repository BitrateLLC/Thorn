use super::common::{
    activate_plan_for_user, to_sub_view, validate_duration_days, validate_opt_traffic_limit,
};
use crate::AppState;
use crate::modules::subscriptions::contracts::{GrantSubscriptionReq, UserSubscriptionView};
use crate::modules::subscriptions::terms::{BillingMode, MAX_MONTHS, PlanBilling, Term};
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
    let term = match (req.duration_days, PlanBilling::of(&plan).mode) {
        (Some(days), _) => Term::Days(validate_duration_days(days)?),
        (None, BillingMode::Fixed) => Term::Days(plan.duration_days.max(0)),
        (None, BillingMode::Monthly) => match req.months.unwrap_or(1) {
            months if (1..=MAX_MONTHS).contains(&months) => Term::Months(months),
            _ => {
                return Err(AppError::bad_request(format!(
                    "月数需在 1~{MAX_MONTHS} 之间"
                )));
            }
        },
    };
    let traffic_override = validate_opt_traffic_limit(req.traffic_limit_bytes)?;
    let sub = activate_plan_for_user(
        state,
        user.id,
        &plan,
        term,
        traffic_override,
        req.reset_usage,
    )?;
    let now = Utc::now().timestamp();
    Ok(to_sub_view(
        sub,
        Some(&user.username),
        Some(&user.display_name),
        Some(&plan),
        now,
    ))
}
