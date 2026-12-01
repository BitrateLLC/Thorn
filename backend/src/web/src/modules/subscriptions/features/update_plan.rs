use super::common::{to_plan_view, validate_plan_req};
use crate::AppState;
use crate::modules::subscriptions::contracts::{SubPlanView, UpsertPlanReq};
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn update_plan(state: &AppState, id: i64, req: UpsertPlanReq) -> AppResult<SubPlanView> {
    let _ = state.subscriptions.require_plan(id)?;
    let v = validate_plan_req(state, req)?;
    let plan = state.subscriptions.update_plan(
        id,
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
    )?;
    let _ = sync_online_node_users(state, None, "plan updated").await;
    Ok(to_plan_view(plan))
}
