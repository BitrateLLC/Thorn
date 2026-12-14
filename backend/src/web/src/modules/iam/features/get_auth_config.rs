use super::email_code::{mail_enabled, register_email_required};
use super::setup_admin::{SETUP_MIN_PASSWORD_LEN, needs_setup, setup_token};
use crate::AppState;
use crate::modules::iam::contracts::AuthConfigView;
use crate::shared::errors::AppResult;

pub fn get_auth_config(state: &AppState) -> AppResult<AuthConfigView> {
    let needs_setup = needs_setup(state)?;
    Ok(AuthConfigView {
        allow_register: state.allow_register,
        needs_setup,
        setup_token_required: needs_setup && setup_token().is_some(),
        setup_min_password_len: SETUP_MIN_PASSWORD_LEN,
        email_enabled: mail_enabled(state),
        register_email_required: state.allow_register && register_email_required(state),
    })
}
