use super::common::enforce_user_privilege_boundary;
use crate::AppState;
use crate::modules::iam::contracts::{DeleteUsersReq, SetUsersEnabledReq};
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use std::collections::{BTreeMap, HashSet};

/// Switches many accounts on or off, under the same rules as editing them one by one.
/// Returns how many changed.
pub fn set_users_enabled(
    state: &AppState,
    actor: &AuthPrincipal,
    req: SetUsersEnabledReq,
) -> AppResult<usize> {
    let users = manageable_by_group(state, actor, req.user_ids)?;
    let changed = state.iam.set_users_enabled(&users, req.enabled)?;
    if changed > 0 {
        state.sync.changed(if req.enabled {
            "users re-enabled"
        } else {
            "users disabled"
        });
    }
    Ok(changed)
}

/// Deletes many accounts, under the same rules as deleting them one by one. Returns how
/// many were deleted.
pub fn delete_users(
    state: &AppState,
    actor: &AuthPrincipal,
    req: DeleteUsersReq,
) -> AppResult<usize> {
    let users = manageable_by_group(state, actor, req.user_ids)?;
    let ids: Vec<i64> = users.values().flatten().copied().collect();
    state.idc.before_users_go(&ids)?;
    let deleted = state.iam.delete_users(&users)?;
    if deleted > 0 {
        state.sync.changed("users deleted");
    }
    Ok(deleted)
}

/// The chosen users that still exist, by group. One the actor may not manage refuses them
/// all.
///
/// The last administrator is never among them: the actor is one, and may not be chosen.
fn manageable_by_group(
    state: &AppState,
    actor: &AuthPrincipal,
    user_ids: Vec<i64>,
) -> AppResult<BTreeMap<i64, Vec<i64>>> {
    let ids: HashSet<i64> = user_ids.into_iter().collect();
    if ids.is_empty() {
        return Err(AppError::bad_request("请选择用户"));
    }
    if ids.contains(&actor.user.id) {
        return Err(AppError::bad_request("不能包含当前正在登录的账户"));
    }
    let mut by_group: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for user in state.iam.list_users()? {
        if ids.contains(&user.id) {
            by_group.entry(user.group_id).or_default().push(user.id);
        }
    }
    for &group_id in by_group.keys() {
        let group = state.iam.require_group(group_id)?;
        enforce_user_privilege_boundary(state, actor, Some(&group), &group)?;
    }
    Ok(by_group)
}
