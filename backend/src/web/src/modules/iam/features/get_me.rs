use super::common::build_auth_user_view;
use crate::AppState;
use crate::modules::iam::contracts::AuthUserView;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;

pub fn get_me(state: &AppState, principal: &AuthPrincipal) -> AppResult<AuthUserView> {
    build_auth_user_view(
        state,
        &principal.user,
        &principal.group,
        &principal.subject,
        &principal.session_scope,
        principal.client_ip.as_deref(),
    )
}
