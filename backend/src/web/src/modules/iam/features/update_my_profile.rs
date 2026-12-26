use super::common::{build_auth_user_view, validate_password};
use super::email_code::{CodePurpose, consume_email_code, mail_enabled, normalize_email};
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

    // While site mail is on, a new address must be confirmed with a code sent to it.
    let mut email = req.email.trim().to_string();
    let mut confirmed = false;
    let current = principal.user.email.trim();
    if !email.is_empty() && !email.eq_ignore_ascii_case(current) && mail_enabled(state) {
        email = normalize_email(&email)?;
        if state.iam.email_in_use(&email, Some(principal.user.id))? {
            return Err(AppError::conflict("该邮箱已被其他账户使用"));
        }
        consume_email_code(
            state,
            CodePurpose::Bind,
            &email,
            Some(principal.user.id),
            req.email_code.as_deref().unwrap_or(""),
        )?;
        confirmed = true;
    }

    let updated = state.iam.update_profile(
        principal.user.id,
        &display_name,
        &email,
        new_hash.as_deref(),
    )?;
    if confirmed {
        state.iam.mark_email_verified(principal.user.id, &email)?;
    }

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
