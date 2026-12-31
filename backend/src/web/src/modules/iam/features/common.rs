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

pub(super) const SYSTEM_ADMIN_GROUP_SLUG: &str = "administrators";

pub(super) fn enforce_user_privilege_boundary(
    state: &AppState,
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
    // Otherwise an admin could sign in as someone in a stronger group (new account, moved
    // account, reset password) and so get past their own permissions.
    for group in existing_group.into_iter().chain([target_group]) {
        enforce_group_within_actor(state, actor, group)?;
    }

    Ok(())
}

/// Refuses to let anyone but a super administrator manage the super administrators group or
/// an admin group that can do more than they can themselves.
/// The user `user_id`, if `actor` may manage that account: the same boundary as for
/// editing it (no reaching into the super admin group or a stronger one).
pub fn require_manageable_user(
    state: &AppState,
    actor: &AuthPrincipal,
    user_id: i64,
) -> AppResult<UserEntity> {
    let user = state.iam.require_user(user_id)?;
    let group = state.iam.require_group(user.group_id)?;
    enforce_user_privilege_boundary(state, actor, Some(&group), &group)?;
    Ok(user)
}

pub(super) fn enforce_group_within_actor(
    state: &AppState,
    actor: &AuthPrincipal,
    group: &PermissionGroupEntity,
) -> AppResult<()> {
    if actor.group.slug == SYSTEM_ADMIN_GROUP_SLUG {
        return Ok(());
    }
    if group.slug == SYSTEM_ADMIN_GROUP_SLUG {
        return Err(AppError::forbidden("只有超级管理员可以修改超级管理员组"));
    }
    let policies: Vec<PolicyStatement> =
        serde_json::from_str(&group.policies_json).unwrap_or_default();
    enforce_rules_within_actor(
        state,
        actor,
        &load_group_grants(state, group.id)?,
        &policies,
    )
}

/// Refuses group rules that reach further than the actor's own permissions. Groups that
/// cannot enter the admin console hold no admin permissions, so any admin may shape them.
pub(super) fn enforce_rules_within_actor(
    state: &AppState,
    actor: &AuthPrincipal,
    grants: &[PermissionGrant],
    policies: &[PolicyStatement],
) -> AppResult<()> {
    if actor.group.slug == SYSTEM_ADMIN_GROUP_SLUG || !pbac::grants_admin_entry(grants, policies) {
        return Ok(());
    }
    // The actor must hold a permission without conditions to hand it on: whatever region,
    // resource or address limits theirs would not carry over.
    let holds = |code: &str, resource: &str| {
        [actor.client_ip.as_deref(), None].into_iter().all(|ip| {
            pbac::evaluate(
                &actor.subject,
                &EvalContext {
                    action: code,
                    resource,
                    scope: Some("admin"),
                    client_ip: ip,
                    ..Default::default()
                },
            )
            .allowed
        })
    };
    let (held, beyond): (Vec<_>, Vec<_>) = state
        .iam
        .list_permissions()?
        .into_iter()
        .filter(|p| pbac::may_ever_allow(grants, policies, &p.code, &p.resource))
        .partition(|p| holds(&p.code, &p.resource));
    let names = |list: Vec<PermissionEntity>| {
        let names: Vec<String> = list.into_iter().map(|p| p.name).collect();
        names.join("、")
    };
    if !beyond.is_empty() {
        return Err(AppError::forbidden(format!(
            "不能管理权限比自己大的管理员组，你没有这些权限：{}",
            names(beyond)
        )));
    }
    // What the actor is denied for some regions, resources or addresses stays denied there
    // for the group too; otherwise they could lift it from their own group.
    let limits = &actor.subject.statements;
    let freer: Vec<_> = held
        .into_iter()
        .filter(|p| !pbac::keeps_denies(policies, limits, &p.code, &p.resource))
        .collect();
    if freer.is_empty() {
        return Ok(());
    }
    Err(AppError::forbidden(format!(
        "不能管理权限比自己大的管理员组，你的这些权限带有拒绝条件，该组也要有同样的拒绝规则：{}",
        names(freer)
    )))
}

/// The account behind a session, refused once it or its group is switched off.
pub fn load_account(
    state: &AppState,
    user_id: i64,
) -> AppResult<(UserEntity, PermissionGroupEntity, SubjectContext)> {
    let user = state
        .iam
        .get_user(user_id)?
        .ok_or_else(|| AppError::unauthorized("account not found"))?;
    if !user.enabled {
        return Err(AppError::unauthorized("account is disabled"));
    }
    let group = state
        .iam
        .get_group(user.group_id)?
        .ok_or_else(|| AppError::unauthorized("permission group not found"))?;
    if !group.enabled {
        return Err(AppError::unauthorized("permission group is disabled"));
    }
    let subject = load_subject(state, &user, &group)?;
    Ok((user, group, subject))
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
            action: "admin:read",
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
            action: "portal:read",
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
        sub_base: state.site.load()?.sub_base,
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
        register_default: g.register_default,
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
        email_verified: u.email_verified,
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

pub fn validate_username(raw: &str) -> AppResult<String> {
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
