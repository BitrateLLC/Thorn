use super::common::user_to_view;
use crate::AppState;
use crate::modules::iam::contracts::UserView;
use crate::shared::errors::AppResult;
use std::collections::HashMap;
use thorn_data::entities::PermissionGroupEntity;

pub fn list_users(state: &AppState) -> AppResult<Vec<UserView>> {
    let users = state.iam.list_users()?;
    let groups: HashMap<i64, PermissionGroupEntity> = state
        .iam
        .list_groups()?
        .into_iter()
        .map(|g| (g.id, g))
        .collect();
    Ok(users
        .into_iter()
        .map(|u| {
            let g = groups.get(&u.group_id);
            user_to_view(u, g)
        })
        .collect())
}
