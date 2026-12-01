use super::common::group_to_view;
use crate::AppState;
use crate::modules::iam::contracts::PermissionGroupView;
use crate::shared::errors::AppResult;

pub fn list_groups(state: &AppState) -> AppResult<Vec<PermissionGroupView>> {
    let groups = state.iam.list_groups()?;
    let mut grants_map = state.iam.list_all_grants()?;
    let counts = state.iam.count_users_by_group()?;

    Ok(groups
        .into_iter()
        .map(|g| {
            let gid = g.id;
            let raw_grants = grants_map.remove(&gid).unwrap_or_default();
            let user_count = counts.get(&gid).copied().unwrap_or(0);
            group_to_view(g, raw_grants, user_count)
        })
        .collect())
}
