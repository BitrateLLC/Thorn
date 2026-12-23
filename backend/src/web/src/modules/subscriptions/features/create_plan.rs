use super::common::{to_plan_view, validate_plan_req};
use crate::AppState;
use crate::modules::subscriptions::contracts::{SubPlanView, UpsertPlanReq};
use crate::shared::errors::AppResult;

pub async fn create_plan(state: &AppState, req: UpsertPlanReq) -> AppResult<SubPlanView> {
    let v = validate_plan_req(state, req)?;
    let plan = state.subscriptions.insert_plan(
        &v.slug,
        &v.name,
        &v.description,
        v.price_cents,
        &v.currency,
        v.duration_days,
        v.traffic_limit_bytes,
        v.speed_limit_bps,
        v.device_limit,
        &v.endpoint_ids_json,
        v.visible,
        v.enabled,
        v.sort_order,
        &v.billing_json,
    )?;
    Ok(to_plan_view(plan))
}
