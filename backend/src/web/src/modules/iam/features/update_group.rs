use super::common::{
    SYSTEM_ADMIN_GROUP_SLUG, enforce_group_within_actor, enforce_rules_within_actor, group_to_view,
    validate_grants, validate_policies,
};
use crate::AppState;
use crate::modules::iam::contracts::{PermissionGroupView, UpdateGroupReq};
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{self, EvalContext, SubjectContext};

pub fn update_group(
    state: &AppState,
    actor: &AuthPrincipal,
    group_id: i64,
    req: UpdateGroupReq,
) -> AppResult<PermissionGroupView> {
    let existing = state.iam.require_group(group_id)?;
    enforce_group_within_actor(state, actor, &existing)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("group name must not be empty"));
    }

    let grants = validate_grants(state, req.grants)?;
    validate_policies(&req.policies)?;
    enforce_rules_within_actor(state, actor, &grants, &req.policies)?;
    // A group is an admin group exactly when it may enter the admin console.
    let is_admin = pbac::grants_admin_entry(&grants, &req.policies);

    if existing.slug == SYSTEM_ADMIN_GROUP_SLUG {
        if !req.enabled {
            return Err(AppError::bad_request("系统内置超级管理员组必须保持启用"));
        }
        let simulated = SubjectContext {
            user_id: 0,
            username: "superadmin-check".to_string(),
            group_id: existing.id,
            group_slug: existing.slug.clone(),
            group_is_admin: true,
            user_enabled: true,
            group_enabled: true,
            grants: grants.clone(),
            statements: req.policies.clone(),
        };
        for &(action, resource) in &[
            ("admin:read", "admin"),
            ("users:update", "users"),
            ("groups:update", "groups"),
        ] {
            let res = pbac::evaluate(
                &simulated,
                &EvalContext {
                    action,
                    resource,
                    scope: Some("admin"),
                    ..Default::default()
                },
            );
            if !res.allowed {
                return Err(AppError::bad_request(format!(
                    "超级管理员组必须保留有效权限 '{action}'，防止系统自锁（当前评估结果：{}）",
                    res.reason
                )));
            }
        }
    }

    let was_active_admin_group = existing.enabled && existing.is_admin;
    let will_be_active_admin_group = req.enabled && is_admin;
    if was_active_admin_group
        && !will_be_active_admin_group
        && state
            .iam
            .count_enabled_admin_users_excluding_group(group_id)?
            == 0
    {
        return Err(AppError::bad_request(
            "该操作将导致系统没有任何可用的管理员账户",
        ));
    }

    if existing.register_default && (!req.enabled || is_admin) {
        return Err(AppError::conflict(
            "这是注册默认的权限组，请先把其他组设为注册默认",
        ));
    }

    let policies_json = serde_json::to_string(&req.policies).unwrap_or_else(|_| "[]".to_string());
    let updated = state.iam.update_group(
        group_id,
        &name,
        req.description.trim(),
        is_admin,
        req.enabled,
        &policies_json,
        &grants,
    )?;

    if !req.enabled {
        let _ = state.iam.delete_sessions_for_group(group_id);
    } else if !is_admin {
        let _ = state.iam.delete_admin_sessions_for_group(group_id);
    }

    let raw_grants = state.iam.list_group_grants(group_id)?;
    let counts = state.iam.count_users_by_group()?;
    let user_count = counts.get(&group_id).copied().unwrap_or(0);
    Ok(group_to_view(updated, raw_grants, user_count))
}
