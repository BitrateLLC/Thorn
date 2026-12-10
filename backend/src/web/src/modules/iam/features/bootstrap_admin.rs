use super::common::{SYSTEM_ADMIN_GROUP_SLUG, validate_password, validate_username};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::hash_password;

/// Seeds the first administrator from `THORN_ADMIN_USERNAME` / `THORN_ADMIN_PASSWORD`
/// for unattended deployments.
///
/// Without `THORN_ADMIN_PASSWORD` nothing is created: the panel stays uninitialized and
/// the first visitor of the web UI sets up the administrator account (see
/// [`super::setup_admin`]). Returns the username of the seeded administrator.
pub fn bootstrap_default_admin(state: &AppState) -> AppResult<Option<String>> {
    if state.iam.count_users()? > 0 {
        return Ok(None);
    }
    let Some(password) = std::env::var("THORN_ADMIN_PASSWORD")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        tracing::warn!(
            event = "iam.setup_pending",
            setup_token_required = super::setup_admin::setup_token().is_some(),
            "no administrator yet — open the panel in a browser to create one (or set THORN_ADMIN_PASSWORD)"
        );
        return Ok(None);
    };
    let username = std::env::var("THORN_ADMIN_USERNAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "admin".to_string());
    let username = validate_username(&username)?;
    validate_password(&password)?;

    let admin_group = state
        .iam
        .get_group_by_slug(SYSTEM_ADMIN_GROUP_SLUG)?
        .ok_or_else(|| AppError::internal("built-in administrators group missing"))?;
    let user = state.iam.create_user(
        &username,
        "Administrator",
        "",
        &hash_password(&password),
        admin_group.id,
        true,
        "Initial bootstrap administrator",
    )?;
    tracing::info!(
        event = "iam.bootstrap_admin",
        username = %user.username,
        group = %admin_group.slug,
        "seeded initial administrator account from THORN_ADMIN_PASSWORD"
    );
    Ok(Some(user.username))
}
