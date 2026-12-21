use super::common::{DEFAULT_MEMBER_GROUP_SLUG, validate_password, validate_username};
use super::email_code::{
    CodePurpose, consume_email_code, normalize_email, register_email_required,
};
use crate::AppState;
use crate::modules::iam::contracts::{AuthSessionView, RegisterReq};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::hash_password;
use thorn_data::entities::PermissionGroupEntity;

/// The group users who sign themselves up join: the members group. Admins may delete
/// it, so this falls back to the first non-admin group rather than refusing everyone.
pub fn self_service_group(state: &AppState) -> AppResult<PermissionGroupEntity> {
    match state.iam.get_group_by_slug(DEFAULT_MEMBER_GROUP_SLUG)? {
        Some(group) => Ok(group),
        None => state
            .iam
            .list_groups()?
            .into_iter()
            .filter(|g| !g.is_admin)
            .min_by_key(|g| (!g.enabled, g.id))
            .ok_or_else(|| AppError::conflict("没有可分配给新注册用户的前台用户组，请联系管理员")),
    }
}

pub fn register(
    state: &AppState,
    req: RegisterReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<AuthSessionView> {
    if !state.registration_open()? {
        return Err(AppError::forbidden(
            "当前已关闭公开注册，请联系管理员创建账户",
        ));
    }
    if super::needs_setup(state)? {
        return Err(AppError::forbidden("面板尚未初始化，请先创建管理员账户"));
    }
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    let display_name = if req.display_name.trim().is_empty() {
        username.clone()
    } else {
        req.display_name.trim().to_string()
    };
    let verify_email = register_email_required(state);
    let email = if verify_email {
        let email = normalize_email(&req.email)?;
        if state.iam.email_in_use(&email, None)? {
            return Err(AppError::conflict("该邮箱已被其他账户使用"));
        }
        email
    } else {
        req.email.trim().to_string()
    };

    if state.iam.get_user_by_username(&username)?.is_some() {
        return Err(AppError::conflict(format!("用户名 '{username}' 已被占用")));
    }
    // Last check before creating the account, so other mistakes do not burn the code.
    if verify_email {
        consume_email_code(state, CodePurpose::Register, &email, None, &req.email_code)?;
    }

    let member_group = self_service_group(state)?;

    let pw_hash = hash_password(&req.password);
    let user = state.iam.create_user(
        &username,
        &display_name,
        &email,
        &pw_hash,
        member_group.id,
        true,
        "",
    )?;

    super::login::open_session(state, &user, "portal", "register", client_ip, user_agent)
}
