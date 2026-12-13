use super::common::{build_auth_user_view, validate_password};
use crate::AppState;
use crate::modules::iam::contracts::{AuthUserView, UpdateProfileReq};
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{hash_password, verify_password};

pub fn update_my_profile(
    state: &AppState,
    principal: &AuthPrincipal,
    req: UpdateProfileReq,
) -> AppResult<AuthUserView> {
    principal.require_portal("profile:update", "profile")?;
    let display_name = req.display_name.trim().to_string();
    if display_name.is_empty() {
        return Err(AppError::bad_request("显示名称不能为空"));
    }

    let new_hash = match req
        .new_password
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(new_pw) => {
            validate_password(new_pw)?;
            let current = req
                .current_password
                .as_deref()
                .ok_or_else(|| AppError::bad_request("修改密码必须提供当前密码"))?;
            if !verify_password(current, &principal.user.password_hash) {
                return Err(AppError::bad_request("当前密码不正确"));
            }
            Some(hash_password(new_pw))
        }
        None => None,
    };

    let updated = state.iam.update_profile(
        principal.user.id,
        &display_name,
        req.email.trim(),
        new_hash.as_deref(),
    )?;

    if new_hash.is_some() {
        let _ = state
            .iam
            .delete_other_sessions_for_user(principal.user.id, &principal.session_token_hash);
    }

    build_auth_user_view(
        state,
        &updated,
        &principal.group,
        &principal.subject,
        &principal.session_scope,
        principal.client_ip.as_deref(),
    )
}
