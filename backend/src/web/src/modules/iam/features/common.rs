use crate::AppState;
use crate::modules::iam::contracts::{AuthUserView, PermissionGroupView, PermissionView, UserView};
use crate::modules::iam::extractor::{AuthPrincipal, build_subject_context};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{
    self, Effect, EvalContext, PermissionGrant, PolicyStatement, SubjectContext,
};
use std::collections::HashMap;
use thorn_data::entities::{
    GroupPermissionGrantEntity, PermissionEntity, PermissionGroupEntity, UserEntity,
};

pub(super) const SESSION_TTL_SECS: i64 = 7 * 24 * 3600;
pub(super) const SYSTEM_ADMIN_GROUP_SLUG: &str = "administrators";
pub(super) const DEFAULT_MEMBER_GROUP_SLUG: &str = "members";

pub(super) fn enforce_user_privilege_boundary(
    actor: &AuthPrincipal,
    existing_group: Option<&PermissionGroupEntity>,
    target_group: &PermissionGroupEntity,
) -> AppResult<()> {
    let actor_is_super_admin = actor.group.slug == SYSTEM_ADMIN_GROUP_SLUG;
    if actor_is_super_admin {
        return Ok(());
    }

    let touches_super_admin = target_group.slug == SYSTEM_ADMIN_GROUP_SLUG
        || existing_group.is_some_and(|g| g.slug == SYSTEM_ADMIN_GROUP_SLUG);
    if touches_super_admin {
        return Err(AppError::forbidden(
            "只有超级管理员组成员可以管理超级管理员账户或分配该权限组",
        ));
    }

    let touches_admin_group = target_group.is_admin || existing_group.is_some_and(|g| g.is_admin);
    if touches_admin_group && !actor.has_admin_permission("groups:update", "groups") {
        return Err(AppError::forbidden(
            "管理管理员组账户或将用户提升为管理员需要 groups:update 权限",
        ));
    }

    Ok(())
}

pub(super) fn load_group_grants(
    state: &AppState,
    group_id: i64,
) -> AppResult<Vec<PermissionGrant>> {
    let raw = state.iam.list_group_grants(group_id)?;
    Ok(raw
        .into_iter()
        .filter_map(|g| {
            Effect::parse(&g.effect).map(|effect| PermissionGrant {
                code: g.permission_code,
                effect,
            })
        })
        .collect())
}

pub(super) fn load_subject(
    state: &AppState,
    user: &UserEntity,
    group: &PermissionGroupEntity,
) -> AppResult<SubjectContext> {
    let grants = load_group_grants(state, group.id)?;
    Ok(build_subject_context(user, group, grants))
}

pub(super) fn build_auth_user_view(
    state: &AppState,
    user: &UserEntity,
    group: &PermissionGroupEntity,
    subject: &SubjectContext,
    session_scope: &str,
    client_ip: Option<&str>,
) -> AppResult<AuthUserView> {
    let perms = state.iam.list_permissions()?;
    let registered: Vec<(String, String)> =
        perms.into_iter().map(|p| (p.code, p.resource)).collect();
    let effective_permissions = pbac::effective_permissions(subject, &registered, client_ip);
    let can_access_admin = pbac::evaluate(
        subject,
        &EvalContext {
            action: "admin:access",
            resource: "admin",
            scope: Some("admin"),
            client_ip,
            ..Default::default()
        },
    )
    .allowed;
    let can_access_portal = pbac::evaluate(
        subject,
        &EvalContext {
            action: "portal:access",
            resource: "portal",
            scope: Some("portal"),
            client_ip,
            ..Default::default()
        },
    )
    .allowed;

    Ok(AuthUserView {
        id: user.id,
        username: user.username.clone(),
        display_name: user.display_name.clone(),
        email: user.email.clone(),
        group_id: group.id,
        group_slug: group.slug.clone(),
        group_name: group.name.clone(),
        group_is_admin: group.is_admin,
        session_scope: session_scope.to_string(),
        can_access_admin,
        can_access_portal,
        effective_permissions,
        policies: subject.statements.clone(),
        last_login_at: user.last_login_at,
    })
}

pub(super) fn permission_to_view(p: PermissionEntity) -> PermissionView {
    PermissionView {
        id: p.id,
        code: p.code,
        name: p.name,
        resource: p.resource,
        action: p.action,
        category: p.category,
        description: p.description,
        is_system: p.is_system,
        created_at: p.created_at,
    }
}

pub(super) fn group_to_view(
    g: PermissionGroupEntity,
    raw_grants: Vec<GroupPermissionGrantEntity>,
    user_count: usize,
) -> PermissionGroupView {
    let grants = raw_grants
        .into_iter()
        .filter_map(|r| {
            Effect::parse(&r.effect).map(|effect| PermissionGrant {
                code: r.permission_code,
                effect,
            })
        })
        .collect();
    let policies: Vec<PolicyStatement> = serde_json::from_str(&g.policies_json).unwrap_or_default();
    PermissionGroupView {
        id: g.id,
        slug: g.slug,
        name: g.name,
        description: g.description,
        is_admin: g.is_admin,
        is_system: g.is_system,
        enabled: g.enabled,
        grants,
        policies,
        user_count,
        created_at: g.created_at,
        updated_at: g.updated_at,
    }
}

pub(super) fn user_to_view(u: UserEntity, group: Option<&PermissionGroupEntity>) -> UserView {
    UserView {
        id: u.id,
        username: u.username,
        display_name: u.display_name,
        email: u.email,
        group_id: u.group_id,
        group_slug: group.map(|g| g.slug.clone()).unwrap_or_default(),
        group_name: group.map(|g| g.name.clone()).unwrap_or_default(),
        group_is_admin: group.map(|g| g.is_admin).unwrap_or(false),
        enabled: u.enabled,
        remark: u.remark,
        last_login_at: u.last_login_at,
        last_login_ip: u.last_login_ip,
        created_at: u.created_at,
        updated_at: u.updated_at,
    }
}

pub(super) fn validate_username(raw: &str) -> AppResult<String> {
    let u = raw.trim().to_ascii_lowercase();
    if u.len() < 3 || u.len() > 48 {
        return Err(AppError::bad_request("用户名长度需在 3~48 个字符之间"));
    }
    if !u
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' || c == '.')
    {
        return Err(AppError::bad_request(
            "用户名仅支持字母、数字、下划线、连字符和点号",
        ));
    }
    Ok(u)
}

pub(super) fn validate_password(pw: &str) -> AppResult<()> {
    if pw.len() < 6 || pw.len() > 128 {
        return Err(AppError::bad_request("密码长度需在 6~128 个字符之间"));
    }
    Ok(())
}

pub(super) fn validate_slug(raw: &str) -> AppResult<String> {
    let s = raw.trim().to_ascii_lowercase();
    if s.len() < 2 || s.len() > 48 {
        return Err(AppError::bad_request("权限组标识长度需在 2~48 个字符之间"));
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(AppError::bad_request(
            "权限组标识仅支持小写字母、数字、'-' 与 '_'",
        ));
    }
    Ok(s)
}

pub(super) fn is_valid_permission_code(code: &str) -> bool {
    if code.len() < 3 || code.len() > 64 || !code.contains(':') {
        return false;
    }
    code.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ':' || c == '-' || c == '_')
}

pub(super) fn validate_grants(
    state: &AppState,
    grants: Vec<PermissionGrant>,
) -> AppResult<Vec<PermissionGrant>> {
    let valid_codes: HashMap<String, ()> = state
        .iam
        .list_permissions()?
        .into_iter()
        .map(|p| (p.code, ()))
        .collect();
    let mut dedup: HashMap<String, Effect> = HashMap::new();
    for g in grants {
        let code = g.code.trim().to_ascii_lowercase();
        if !valid_codes.contains_key(&code) {
            return Err(AppError::bad_request(format!(
                "unknown permission code '{code}'"
            )));
        }
        dedup.insert(code, g.effect);
    }
    let mut out: Vec<PermissionGrant> = dedup
        .into_iter()
        .map(|(code, effect)| PermissionGrant { code, effect })
        .collect();
    out.sort_by(|a, b| a.code.cmp(&b.code));
    Ok(out)
}

pub(super) fn validate_policies(policies: &[PolicyStatement]) -> AppResult<()> {
    for (idx, stmt) in policies.iter().enumerate() {
        if stmt.actions.is_empty() || stmt.actions.iter().any(|a| a.trim().is_empty()) {
            return Err(AppError::bad_request(format!(
                "policy statement #{} must have at least one non-empty action",
                idx + 1
            )));
        }
    }
    Ok(())
}
