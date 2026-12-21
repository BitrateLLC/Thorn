//! 个人资料 → 登录与安全: what a user has set up, and unlinking accounts.

use super::contracts::{IdentityView, SecurityView};
use super::{passkeys, settings};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};

pub fn security(state: &AppState, principal: &AuthPrincipal) -> AppResult<SecurityView> {
    let user_id = principal.user.id;
    let config = settings::load(state)?;
    let totp = state.signin.repo.get_totp(user_id)?;
    let identities: Vec<IdentityView> = state
        .signin
        .repo
        .list_identities(user_id)?
        .into_iter()
        .map(|row| {
            let provider = config.providers.iter().find(|p| p.code == row.provider);
            IdentityView {
                id: row.id,
                provider_name: provider.map(|p| p.name.clone()).unwrap_or_default(),
                kind: provider.map(|p| p.kind.clone()).unwrap_or_default(),
                provider: row.provider,
                email: row.email,
                display_name: row.display_name,
                created_at: row.created_at,
                last_used_at: row.last_used_at,
            }
        })
        .collect();
    let linkable = config
        .providers
        .iter()
        .filter(|p| p.enabled && !identities.iter().any(|i| i.provider == p.code))
        .filter_map(|p| settings::public_provider(state, p))
        .collect();
    Ok(SecurityView {
        totp_enabled: totp.is_some(),
        recovery_codes_left: totp.map_or(0, |t| t.recovery_codes.len()),
        passkey_enabled: config.passkey && !config.public_url.is_empty(),
        passkeys: passkeys::list(state, user_id)?,
        identities,
        linkable,
    })
}

pub fn unlink(state: &AppState, principal: &AuthPrincipal, id: i64) -> AppResult<()> {
    if !state.signin.repo.delete_identity(principal.user.id, id)? {
        return Err(AppError::not_found("没有这个绑定"));
    }
    Ok(())
}
