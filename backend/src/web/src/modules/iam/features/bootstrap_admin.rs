use super::common::SYSTEM_ADMIN_GROUP_SLUG;
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{generate_random_password, hash_password};

/// Ensures at least one administrator user exists on first launch.
/// Returns `Ok(Some(password))` when a brand-new bootstrap admin was created.
pub fn bootstrap_default_admin(state: &AppState) -> AppResult<Option<String>> {
    if state.iam.count_users()? > 0 {
        return Ok(None);
    }
    let admin_group = state
        .iam
        .get_group_by_slug(SYSTEM_ADMIN_GROUP_SLUG)?
        .ok_or_else(|| AppError::internal("built-in administrators group missing"))?;

    let env_password = std::env::var("THORN_ADMIN_PASSWORD")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let generated_random = env_password.is_none();
    let password = env_password.unwrap_or_else(|| generate_random_password(16));
    let username = std::env::var("THORN_ADMIN_USERNAME")
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "admin".to_string());

    let pw_hash = hash_password(&password);
    let user = state.iam.create_user(
        &username,
        "Administrator",
        "",
        &pw_hash,
        admin_group.id,
        true,
        "Initial bootstrap administrator",
    )?;

    if generated_random {
        tracing::warn!(
            event = "iam.bootstrap_admin",
            username = %user.username,
            initial_password = %password,
            group = %admin_group.slug,
            "generated one-time random initial administrator password — save it now and change after first login (or set THORN_ADMIN_PASSWORD)"
        );
    } else {
        tracing::info!(
            event = "iam.bootstrap_admin",
            username = %user.username,
            group = %admin_group.slug,
            "seeded initial administrator account from THORN_ADMIN_PASSWORD"
        );
    }
    Ok(Some(password))
}
