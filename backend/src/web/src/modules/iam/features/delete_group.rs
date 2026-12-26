use super::common::{SYSTEM_ADMIN_GROUP_SLUG, enforce_group_within_actor};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};

pub fn delete_group(state: &AppState, actor: &AuthPrincipal, group_id: i64) -> AppResult<()> {
    let existing = state.iam.require_group(group_id)?;
    if existing.is_system || existing.slug == SYSTEM_ADMIN_GROUP_SLUG {
        return Err(AppError::bad_request(
            "超级管理员组是系统内置权限组，不可删除",
        ));
    }
    enforce_group_within_actor(state, actor, &existing)?;
    if existing.register_default {
        return Err(AppError::conflict(
            "这是注册默认的权限组，请先把其他组设为注册默认",
        ));
    }
    let counts = state.iam.count_users_by_group()?;
    if counts.get(&group_id).copied().unwrap_or(0) > 0 {
        return Err(AppError::conflict(
            "该权限组下仍有用户，请先将用户转移到其他权限组后再删除",
        ));
    }
    state.iam.delete_group(group_id)
}
