use super::email_code::{mail_enabled, register_email_required};
use super::setup_admin::{SETUP_MIN_PASSWORD_LEN, needs_setup, setup_token};
use crate::AppState;
use crate::modules::iam::contracts::AuthConfigView;
use crate::shared::errors::AppResult;

pub fn get_auth_config(state: &AppState) -> AppResult<AuthConfigView> {
    let needs_setup = needs_setup(state)?;
    let allow_register = state.registration_open()?;
    let site = state.site.load()?;
    Ok(AuthConfigView {
        site_name: site.site_name,
        allow_register,
        needs_setup,
        setup_token_required: needs_setup && setup_token().is_some(),
        setup_min_password_len: SETUP_MIN_PASSWORD_LEN,
        email_enabled: mail_enabled(state),
        register_email_required: allow_register && register_email_required(state),
        register_email_domains: if allow_register {
            site.register_email_domains
        } else {
            Vec::new()
        },
        turnstile_site_key: state.turnstile.public_site_key()?,
    })
}
