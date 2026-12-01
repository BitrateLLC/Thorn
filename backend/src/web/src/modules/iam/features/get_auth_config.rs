use crate::AppState;
use crate::modules::iam::contracts::AuthConfigView;

pub fn get_auth_config(state: &AppState) -> AuthConfigView {
    AuthConfigView {
        allow_register: state.allow_register,
    }
}
