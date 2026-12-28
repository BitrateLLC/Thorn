use super::common::enforce_user_privilege_boundary;
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};

pub fn delete_user(state: &AppState, actor: &AuthPrincipal, user_id: i64) -> AppResult<()> {
    if user_id == actor.user.id {
        return Err(AppError::bad_request("不能删除当前正在登录的账户"));
    }
    let existing = state.iam.require_user(user_id)?;
    let group = state.iam.require_group(existing.group_id)?;
    enforce_user_privilege_boundary(state, actor, Some(&group), &group)?;

    if existing.enabled
        && group.enabled
        && group.is_admin
        && state.iam.count_enabled_admin_users()? <= 1
    {
        return Err(AppError::bad_request("不能删除最后一个启用的管理员账户"));
    }
    state.idc.before_users_go(&[user_id])?;
    state.iam.delete_user(user_id)
}
