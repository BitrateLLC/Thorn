use super::common::to_plan_view;
use crate::AppState;
use crate::modules::subscriptions::contracts::SubPlanView;
use crate::shared::errors::AppResult;

pub fn list_plans(state: &AppState, only_visible_enabled: bool) -> AppResult<Vec<SubPlanView>> {
    let plans = state.subscriptions.list_plans(only_visible_enabled)?;
    Ok(plans.into_iter().map(to_plan_view).collect())
}
