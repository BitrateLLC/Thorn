use crate::AppState;
use crate::modules::subscriptions::contracts::{
    ExtendSubscriptionsReq, ResetTrafficReq, SetLimitsReq,
};
use crate::shared::errors::{AppError, AppResult};

/// 1 Tbps in bytes per second.
const MAX_SPEED_BPS: u64 = 125_000_000_000;

/// Gives many users more time on their subscriptions. Returns how many got it; users
/// without a subscription or with an endless one do not count.
pub fn extend_subscriptions(state: &AppState, req: ExtendSubscriptionsReq) -> AppResult<usize> {
    if !(1..=3650).contains(&req.days) {
        return Err(AppError::bad_request("延长天数需在 1~3650 之间"));
    }
    let users = chosen(req.user_ids)?;
    let extended = state
        .subscriptions
        .extend_subscriptions(&users, req.days * 86_400)?;
    if extended > 0 {
        state.sync.changed("subscriptions extended");
    }
    Ok(extended)
}

/// Sets the used traffic of many users back to zero. Returns how many have a subscription.
pub fn reset_traffic(state: &AppState, req: ResetTrafficReq) -> AppResult<usize> {
    let reset = state.subscriptions.reset_traffic(&chosen(req.user_ids)?)?;
    if reset > 0 {
        state.sync.changed("traffic reset");
    }
    Ok(reset)
}

/// Gives many users speed and device limits of their own, or takes them back. Returns how
/// many have a subscription.
pub fn set_limits(state: &AppState, req: SetLimitsReq) -> AppResult<usize> {
    if req.speed_limit_bps.flatten() > Some(MAX_SPEED_BPS) {
        return Err(AppError::bad_request("限速超出允许范围"));
    }
    let changed = state.subscriptions.set_own_limits(
        &chosen(req.user_ids)?,
        req.speed_limit_bps,
        req.device_limit,
    )?;
    if changed > 0 {
        state.sync.changed("user limits changed");
    }
    Ok(changed)
}

/// Each user once: the same id in two statements would be extended twice.
fn chosen(mut user_ids: Vec<i64>) -> AppResult<Vec<i64>> {
    user_ids.sort_unstable();
    user_ids.dedup();
    if user_ids.is_empty() {
        return Err(AppError::bad_request("请选择用户"));
    }
    Ok(user_ids)
}
