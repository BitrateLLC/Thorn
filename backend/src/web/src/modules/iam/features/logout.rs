use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;

pub fn logout(state: &AppState, principal: &AuthPrincipal) -> AppResult<()> {
    state
        .iam
        .delete_session_by_token_hash(&principal.session_token_hash)
}
