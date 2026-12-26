use super::common::{enforce_group_within_actor, group_to_view};
use crate::AppState;
use crate::modules::iam::contracts::PermissionGroupView;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use thorn_data::entities::PermissionGroupEntity;

/// The group people who sign themselves up join.
pub fn register_group(state: &AppState) -> AppResult<PermissionGroupEntity> {
    state
        .iam
        .get_register_group()?
        .filter(|g| g.enabled && !g.is_admin)
        .ok_or_else(|| AppError::conflict("还没有设置注册默认的权限组，请联系管理员"))
}

/// Makes `group_id` the group new users join, in place of the current one.
pub fn set_register_group(
    state: &AppState,
    actor: &AuthPrincipal,
    group_id: i64,
) -> AppResult<PermissionGroupView> {
    let group = state.iam.require_group(group_id)?;
    enforce_group_within_actor(state, actor, &group)?;
    if group.is_admin {
        return Err(AppError::bad_request("管理员组不能设为注册默认"));
    }
    if !group.enabled {
        return Err(AppError::bad_request("已停用的权限组不能设为注册默认"));
    }
    state.iam.set_register_group(group_id)?;

    let group = state.iam.require_group(group_id)?;
    let grants = state.iam.list_group_grants(group_id)?;
    let counts = state.iam.count_users_by_group()?;
    let user_count = counts.get(&group_id).copied().unwrap_or(0);
    Ok(group_to_view(group, grants, user_count))
}
