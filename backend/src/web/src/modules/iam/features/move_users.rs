use super::common::enforce_user_privilege_boundary;
use crate::AppState;
use crate::modules::iam::contracts::MoveUsersReq;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use std::collections::{BTreeMap, HashSet};

/// Moves many users into one group, all or nothing, under the same rules as editing them
/// one by one. Returns how many changed group; users who are gone or already there do not
/// count.
///
/// The last administrator cannot be moved away: the actor is one, and stays put.
pub fn move_users(state: &AppState, actor: &AuthPrincipal, req: MoveUsersReq) -> AppResult<usize> {
    let ids: HashSet<i64> = req.user_ids.into_iter().collect();
    if ids.is_empty() {
        return Err(AppError::bad_request("请选择要转移的用户"));
    }
    let target = state.iam.require_group(req.group_id)?;
    if !target.enabled {
        return Err(AppError::bad_request("不能把用户转移到已停用的权限组"));
    }

    let mut by_group: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for user in state.iam.list_users()? {
        if ids.contains(&user.id) && user.group_id != target.id {
            by_group.entry(user.group_id).or_default().push(user.id);
        }
    }
    if by_group.values().flatten().any(|id| *id == actor.user.id) {
        return Err(AppError::forbidden("不能自行修改当前登录账户的所属权限组"));
    }
    let mut moves = Vec::with_capacity(by_group.len());
    for (group_id, users) in by_group {
        let source = state.iam.require_group(group_id)?;
        enforce_user_privilege_boundary(state, actor, Some(&source), &target)?;
        moves.push((source, users));
    }
    state.iam.move_users(&moves, &target)
}
