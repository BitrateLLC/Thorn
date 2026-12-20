use super::common::{
    enforce_user_privilege_boundary, user_to_view, validate_password, validate_username,
};
use crate::AppState;
use crate::modules::iam::contracts::{CreateUserReq, UserView};
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::hash_password;

pub fn create_user(
    state: &AppState,
    actor: &AuthPrincipal,
    req: CreateUserReq,
) -> AppResult<UserView> {
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    let display_name = if req.display_name.trim().is_empty() {
        username.clone()
    } else {
        req.display_name.trim().to_string()
    };
    let group = state.iam.require_group(req.group_id)?;
    enforce_user_privilege_boundary(state, actor, None, &group)?;

    if state.iam.get_user_by_username(&username)?.is_some() {
        return Err(AppError::conflict(format!(
            "username '{username}' already exists"
        )));
    }

    let pw_hash = hash_password(&req.password);
    let user = state.iam.create_user(
        &username,
        &display_name,
        req.email.trim(),
        &pw_hash,
        group.id,
        req.enabled,
        req.remark.trim(),
    )?;
    tracing::info!(
        event = "iam.user_created",
        actor = %actor.user.username,
        username = %user.username,
        group = %group.slug,
        "created user"
    );
    Ok(user_to_view(user, Some(&group)))
}
