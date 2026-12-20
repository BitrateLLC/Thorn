use super::common::{
    enforce_rules_within_actor, group_to_view, validate_grants, validate_policies, validate_slug,
};
use crate::AppState;
use crate::modules::iam::contracts::{CreateGroupReq, PermissionGroupView};
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac;

pub fn create_group(
    state: &AppState,
    actor: &AuthPrincipal,
    req: CreateGroupReq,
) -> AppResult<PermissionGroupView> {
    let slug = validate_slug(&req.slug)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("group name must not be empty"));
    }
    if state.iam.get_group_by_slug(&slug)?.is_some() {
        return Err(AppError::conflict(format!(
            "group slug '{slug}' already exists"
        )));
    }

    let grants = validate_grants(state, req.grants)?;
    validate_policies(&req.policies)?;
    enforce_rules_within_actor(state, actor, &grants, &req.policies)?;
    let policies_json = serde_json::to_string(&req.policies).unwrap_or_else(|_| "[]".to_string());
    // A group is an admin group exactly when it may enter the admin console.
    let is_admin = pbac::grants_admin_entry(&grants, &req.policies);

    let created = state.iam.create_group(
        &slug,
        &name,
        req.description.trim(),
        is_admin,
        req.enabled,
        &policies_json,
        &grants,
    )?;
    let raw_grants = state.iam.list_group_grants(created.id)?;
    Ok(group_to_view(created, raw_grants, 0))
}
