use super::common::{enforce_user_privilege_boundary, user_to_view, validate_password};
use crate::AppState;
use crate::modules::iam::contracts::{UpdateUserReq, UserView};
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::hash_password;

pub fn update_user(
    state: &AppState,
    actor: &AuthPrincipal,
    user_id: i64,
    req: UpdateUserReq,
) -> AppResult<UserView> {
    let existing = state.iam.require_user(user_id)?;
    let existing_group = state.iam.require_group(existing.group_id)?;
    let target_group = state.iam.require_group(req.group_id)?;

    if user_id == actor.user.id && req.group_id != existing.group_id {
        return Err(AppError::forbidden("不能自行修改当前登录账户的所属权限组"));
    }
    enforce_user_privilege_boundary(state, actor, Some(&existing_group), &target_group)?;

    let display_name = req.display_name.trim().to_string();
    if display_name.is_empty() {
        return Err(AppError::bad_request("display_name must not be empty"));
    }

    let was_active_admin = existing.enabled && existing_group.enabled && existing_group.is_admin;
    let will_be_active_admin = req.enabled && target_group.enabled && target_group.is_admin;

    if was_active_admin && !will_be_active_admin && state.iam.count_enabled_admin_users()? <= 1 {
        return Err(AppError::bad_request(
            "不能禁用或降级最后一个启用的管理员账户",
        ));
    }
    if user_id == actor.user.id && !req.enabled {
        return Err(AppError::bad_request("不能禁用当前正在登录的账户"));
    }

    let new_hash = match req
        .password
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(pw) => {
            validate_password(pw)?;
            Some(hash_password(pw))
        }
        None => None,
    };

    let updated = state.iam.update_user(
        user_id,
        &display_name,
        req.email.trim(),
        target_group.id,
        req.enabled,
        req.remark.trim(),
        new_hash.as_deref(),
    )?;

    // A password someone else sets hands the account back to its owner.
    if new_hash.is_some() && user_id != actor.user.id {
        state.iam.delete_passkeys_for_user(user_id)?;
    }
    if !req.enabled || new_hash.is_some() || (was_active_admin && !will_be_active_admin) {
        if user_id == actor.user.id && req.enabled && will_be_active_admin {
            let _ = state
                .iam
                .delete_other_sessions_for_user(user_id, actor.session_id);
        } else {
            let _ = state.iam.delete_sessions_for_user(user_id);
        }
    }

    Ok(user_to_view(updated, Some(&target_group)))
}
