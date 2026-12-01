use crate::AppState;
use crate::modules::iam::contracts::{
    AuthConfigView, AuthSessionView, AuthUserView, CreateGroupReq, CreatePermissionReq,
    CreateUserReq, EvaluatePbacReq, LoginReq, PermissionGroupView, PermissionView,
    PortalServiceItem, PortalSummaryView, RegisterReq, UpdateGroupReq, UpdateProfileReq,
    UpdateUserReq, UserView,
};
use crate::modules::iam::extractor::{AuthPrincipal, build_subject_context};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{
    self, Effect, EvalContext, EvalDecision, PermissionGrant, PolicyStatement, SubjectContext,
};
use crate::shared::security::{
    generate_random_password, generate_session_token, hash_password, sha256_hex, verify_password,
};
use chrono::Utc;
use std::collections::{BTreeSet, HashMap};
use thorn_data::entities::{PermissionEntity, PermissionGroupEntity, UserEntity};

const SESSION_TTL_SECS: i64 = 7 * 24 * 3600;
const SYSTEM_ADMIN_GROUP_SLUG: &str = "administrators";
const DEFAULT_MEMBER_GROUP_SLUG: &str = "members";

/// Ensures at least one administrator user exists on first launch.
/// Returns `Ok(Some(password))` when a brand-new bootstrap admin was created.
pub fn bootstrap_default_admin(state: &AppState) -> AppResult<Option<String>> {
    if state.iam.count_users()? > 0 {
        return Ok(None);
    }
    let admin_group = state
        .iam
        .get_group_by_slug(SYSTEM_ADMIN_GROUP_SLUG)?
        .ok_or_else(|| AppError::internal("built-in administrators group missing"))?;

    let env_password = std::env::var("THORN_ADMIN_PASSWORD")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let generated_random = env_password.is_none();
    let password = env_password.unwrap_or_else(|| generate_random_password(16));
    let username = std::env::var("THORN_ADMIN_USERNAME")
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "admin".to_string());

    let pw_hash = hash_password(&password);
    let user = state.iam.create_user(
        &username,
        "Administrator",
        "",
        &pw_hash,
        admin_group.id,
        true,
        "Initial bootstrap administrator",
    )?;

    if generated_random {
        tracing::warn!(
            event = "iam.bootstrap_admin",
            username = %user.username,
            initial_password = %password,
            group = %admin_group.slug,
            "generated one-time random initial administrator password — save it now and change after first login (or set THORN_ADMIN_PASSWORD)"
        );
    } else {
        tracing::info!(
            event = "iam.bootstrap_admin",
            username = %user.username,
            group = %admin_group.slug,
            "seeded initial administrator account from THORN_ADMIN_PASSWORD"
        );
    }
    Ok(Some(password))
}

pub fn get_auth_config(state: &AppState) -> AuthConfigView {
    AuthConfigView {
        allow_register: state.allow_register,
    }
}

// ---- Auth & Portal ----

pub fn login(
    state: &AppState,
    req: LoginReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<AuthSessionView> {
    let username = req.username.trim().to_ascii_lowercase();
    if username.is_empty() || req.password.is_empty() {
        return Err(AppError::bad_request("请输入用户名和密码"));
    }
    let target = match req.target.trim().to_ascii_lowercase().as_str() {
        "admin" => "admin",
        "" | "portal" => "portal",
        other => {
            return Err(AppError::bad_request(format!(
                "invalid login target '{other}' (expected 'portal' or 'admin')"
            )));
        }
    };

    let rate_key = format!("{}:{}", client_ip.unwrap_or("unknown"), username);
    if !state.login_limiter.check_allowed(&rate_key) {
        return Err(AppError::too_many_requests(
            "登录失败次数过多，请稍后再试",
        ));
    }

    let user = match state.iam.get_user_by_username(&username)? {
        Some(u) => u,
        None => {
            state.login_limiter.record_failure(&rate_key);
            return Err(AppError::unauthorized("用户名或密码错误"));
        }
    };
    if !verify_password(&req.password, &user.password_hash) {
        state.login_limiter.record_failure(&rate_key);
        return Err(AppError::unauthorized("用户名或密码错误"));
    }
    state.login_limiter.reset(&rate_key);

    if !user.enabled {
        return Err(AppError::forbidden("该账户已被禁用，请联系管理员"));
    }

    let group = state.iam.require_group(user.group_id)?;
    if !group.enabled {
        return Err(AppError::forbidden("所属权限组已被禁用，请联系管理员"));
    }

    let subject = load_subject(state, &user, &group)?;
    if target == "admin" {
        let decision = pbac::evaluate(
            &subject,
            &EvalContext {
                action: "admin:access",
                resource: "admin",
                scope: Some("admin"),
                client_ip,
                ..Default::default()
            },
        );
        if !decision.allowed {
            tracing::warn!(
                event = "iam.admin_login_denied",
                username = %user.username,
                group = %group.slug,
                is_admin = group.is_admin,
                reason = %decision.reason,
                "blocked non-admin login attempt to admin console"
            );
            return Err(AppError::forbidden(
                "仅管理员权限组且具备后台登录策略的账户可登录管理后台",
            ));
        }
    } else {
        let decision = pbac::evaluate(
            &subject,
            &EvalContext {
                action: "portal:access",
                resource: "portal",
                scope: Some("portal"),
                client_ip,
                ..Default::default()
            },
        );
        if !decision.allowed {
            return Err(AppError::forbidden("当前权限组未授权访问前台门户"));
        }
    }

    let now = Utc::now().timestamp();
    let _ = state.iam.purge_expired_sessions(now);
    let raw_token = generate_session_token();
    let token_hash = sha256_hex(&raw_token);
    let expires_at = now + SESSION_TTL_SECS;

    state.iam.create_session(
        user.id,
        &token_hash,
        target,
        client_ip,
        user_agent,
        expires_at,
    )?;
    state.iam.record_login(user.id, client_ip)?;

    tracing::info!(
        event = "iam.login",
        username = %user.username,
        group = %group.slug,
        scope = target,
        ip = ?client_ip,
        "user logged in"
    );

    let refreshed_user = state.iam.require_user(user.id)?;
    let auth_user =
        build_auth_user_view(state, &refreshed_user, &group, &subject, target, client_ip)?;

    Ok(AuthSessionView {
        token: raw_token,
        expires_at,
        scope: target.to_string(),
        user: auth_user,
    })
}

pub fn register(
    state: &AppState,
    req: RegisterReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<AuthSessionView> {
    if !state.allow_register {
        return Err(AppError::forbidden(
            "当前已关闭公开注册，请联系管理员创建账户",
        ));
    }
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    let display_name = if req.display_name.trim().is_empty() {
        username.clone()
    } else {
        req.display_name.trim().to_string()
    };
    let email = req.email.trim().to_string();

    if state.iam.get_user_by_username(&username)?.is_some() {
        return Err(AppError::conflict(format!("用户名 '{username}' 已被占用")));
    }

    let member_group = state
        .iam
        .get_group_by_slug(DEFAULT_MEMBER_GROUP_SLUG)?
        .ok_or_else(|| AppError::internal("default members group missing"))?;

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

    let subject = load_subject(state, &user, &member_group)?;
    let now = Utc::now().timestamp();
    let raw_token = generate_session_token();
    let token_hash = sha256_hex(&raw_token);
    let expires_at = now + SESSION_TTL_SECS;

    state.iam.create_session(
        user.id,
        &token_hash,
        "portal",
        client_ip,
        user_agent,
        expires_at,
    )?;
    state.iam.record_login(user.id, client_ip)?;

    let refreshed_user = state.iam.require_user(user.id)?;
    let auth_user = build_auth_user_view(
        state,
        &refreshed_user,
        &member_group,
        &subject,
        "portal",
        client_ip,
    )?;
    Ok(AuthSessionView {
        token: raw_token,
        expires_at,
        scope: "portal".to_string(),
        user: auth_user,
    })
}

pub fn logout(state: &AppState, principal: &AuthPrincipal) -> AppResult<()> {
    state
        .iam
        .delete_session_by_token_hash(&principal.session_token_hash)
}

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

pub fn update_my_profile(
    state: &AppState,
    principal: &AuthPrincipal,
    req: UpdateProfileReq,
) -> AppResult<AuthUserView> {
    principal.require_portal("portal:profile", "portal")?;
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

    // Revoke all other sessions when the user changes their password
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

pub async fn get_portal_summary(
    state: &AppState,
    principal: &AuthPrincipal,
) -> AppResult<PortalSummaryView> {
    principal.require_portal("portal:access", "portal")?;
    let user_view = build_auth_user_view(
        state,
        &principal.user,
        &principal.group,
        &principal.subject,
        &principal.session_scope,
        principal.client_ip.as_deref(),
    )?;

    let machines = state.machines.list()?;
    let nodes = state.nodes.list(None)?;
    let online_set = state.hub.online_machines().await;

    let mut running_by_machine: HashMap<String, usize> = HashMap::new();
    let mut nodes_running = 0usize;
    for n in &nodes {
        if n.enabled && n.runtime_status == "running" && online_set.contains(&n.machine_id) {
            *running_by_machine.entry(n.machine_id.clone()).or_default() += 1;
            nodes_running += 1;
        }
    }

    let mut regions = BTreeSet::new();
    let mut services = Vec::with_capacity(machines.len());
    let mut machines_online = 0usize;
    for m in machines {
        let online = online_set.contains(&m.machine_id);
        if online {
            machines_online += 1;
            if let Some(ref r) = m.region {
                regions.insert(r.clone());
            }
        }
        let protocols: Vec<String> =
            serde_json::from_str(&m.supported_protocols_json).unwrap_or_default();
        let running_nodes = running_by_machine.get(&m.machine_id).copied().unwrap_or(0);
        services.push(PortalServiceItem {
            machine_id: m.machine_id,
            name: m.name,
            region: m.region,
            online,
            running_nodes,
            protocols,
        });
    }

    Ok(PortalSummaryView {
        user: user_view,
        machines_total: services.len(),
        machines_online,
        nodes_running,
        active_regions: regions.into_iter().collect(),
        services,
    })
}

// ---- Users CRUD (Admin) ----

pub fn list_users(state: &AppState) -> AppResult<Vec<UserView>> {
    let users = state.iam.list_users()?;
    let groups: HashMap<i64, PermissionGroupEntity> = state
        .iam
        .list_groups()?
        .into_iter()
        .map(|g| (g.id, g))
        .collect();
    Ok(users
        .into_iter()
        .map(|u| {
            let g = groups.get(&u.group_id);
            user_to_view(u, g)
        })
        .collect())
}

pub fn create_user(
    state: &AppState,
    actor: &AuthPrincipal,
    req: CreateUserReq,
) -> AppResult<UserView> {
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    let display_name = if req.display_name.trim().is_empty() {
        username.clone()
    } else {
        req.display_name.trim().to_string()
    };
    let group = state.iam.require_group(req.group_id)?;
    enforce_user_privilege_boundary(actor, None, &group)?;

    if state.iam.get_user_by_username(&username)?.is_some() {
        return Err(AppError::conflict(format!(
            "username '{username}' already exists"
        )));
    }

    let pw_hash = hash_password(&req.password);
    let user = state.iam.create_user(
        &username,
        &display_name,
        req.email.trim(),
        &pw_hash,
        group.id,
        req.enabled,
        req.remark.trim(),
    )?;
    tracing::info!(
        event = "iam.user_created",
        actor = %actor.user.username,
        username = %user.username,
        group = %group.slug,
        "created user"
    );
    Ok(user_to_view(user, Some(&group)))
}

pub fn update_user(
    state: &AppState,
    actor: &AuthPrincipal,
    user_id: i64,
    req: UpdateUserReq,
) -> AppResult<UserView> {
    let existing = state.iam.require_user(user_id)?;
    let existing_group = state.iam.require_group(existing.group_id)?;
    let target_group = state.iam.require_group(req.group_id)?;

    if user_id == actor.user.id && req.group_id != existing.group_id {
        return Err(AppError::forbidden("不能自行修改当前登录账户的所属权限组"));
    }
    enforce_user_privilege_boundary(actor, Some(&existing_group), &target_group)?;

    let display_name = req.display_name.trim().to_string();
    if display_name.is_empty() {
        return Err(AppError::bad_request("display_name must not be empty"));
    }

    let was_active_admin = existing.enabled && existing_group.enabled && existing_group.is_admin;
    let will_be_active_admin = req.enabled && target_group.enabled && target_group.is_admin;

    if was_active_admin && !will_be_active_admin && state.iam.count_enabled_admin_users()? <= 1 {
        return Err(AppError::bad_request(
            "不能禁用或降级最后一个启用的管理员账户",
        ));
    }
    if user_id == actor.user.id && !req.enabled {
        return Err(AppError::bad_request("不能禁用当前正在登录的账户"));
    }

    let new_hash = match req
        .password
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(pw) => {
            validate_password(pw)?;
            Some(hash_password(pw))
        }
        None => None,
    };

    let updated = state.iam.update_user(
        user_id,
        &display_name,
        req.email.trim(),
        target_group.id,
        req.enabled,
        req.remark.trim(),
        new_hash.as_deref(),
    )?;

    // Revoke existing sessions if user was disabled, password reset, or lost admin privileges
    if !req.enabled || new_hash.is_some() || (was_active_admin && !will_be_active_admin) {
        if user_id == actor.user.id && req.enabled && will_be_active_admin {
            let _ = state
                .iam
                .delete_other_sessions_for_user(user_id, &actor.session_token_hash);
        } else {
            let _ = state.iam.delete_sessions_for_user(user_id);
        }
    }

    Ok(user_to_view(updated, Some(&target_group)))
}

pub fn delete_user(state: &AppState, actor: &AuthPrincipal, user_id: i64) -> AppResult<()> {
    if user_id == actor.user.id {
        return Err(AppError::bad_request("不能删除当前正在登录的账户"));
    }
    let existing = state.iam.require_user(user_id)?;
    let group = state.iam.require_group(existing.group_id)?;
    enforce_user_privilege_boundary(actor, Some(&group), &group)?;

    if existing.enabled
        && group.enabled
        && group.is_admin
        && state.iam.count_enabled_admin_users()? <= 1
    {
        return Err(AppError::bad_request("不能删除最后一个启用的管理员账户"));
    }
    state.iam.delete_user(user_id)
}

/// Prevents privilege escalation by non-super-admins holding `users:write`.
fn enforce_user_privilege_boundary(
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

    let touches_admin_group =
        target_group.is_admin || existing_group.is_some_and(|g| g.is_admin);
    if touches_admin_group && !actor.has_admin_permission("groups:write", "groups") {
        return Err(AppError::forbidden(
            "管理管理员组账户或将用户提升为管理员需要 groups:write 权限",
        ));
    }

    Ok(())
}

// ---- Permission Groups & Policies CRUD (Admin) ----

pub fn list_groups(state: &AppState) -> AppResult<Vec<PermissionGroupView>> {
    let groups = state.iam.list_groups()?;
    let mut grants_map = state.iam.list_all_grants()?;
    let counts = state.iam.count_users_by_group()?;

    Ok(groups
        .into_iter()
        .map(|g| {
            let gid = g.id;
            let raw_grants = grants_map.remove(&gid).unwrap_or_default();
            let user_count = counts.get(&gid).copied().unwrap_or(0);
            group_to_view(g, raw_grants, user_count)
        })
        .collect())
}

pub fn create_group(state: &AppState, req: CreateGroupReq) -> AppResult<PermissionGroupView> {
    let slug = validate_slug(&req.slug)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("group name must not be empty"));
    }
    if state.iam.get_group_by_slug(&slug)?.is_some() {
        return Err(AppError::conflict(format!(
            "group slug '{slug}' already exists"
        )));
    }

    let grants = validate_grants(state, req.grants)?;
    validate_policies(&req.policies)?;
    let policies_json = serde_json::to_string(&req.policies).unwrap_or_else(|_| "[]".to_string());

    let created = state.iam.create_group(
        &slug,
        &name,
        req.description.trim(),
        req.is_admin,
        req.enabled,
        &policies_json,
        &grants,
    )?;
    let raw_grants = state.iam.list_group_grants(created.id)?;
    Ok(group_to_view(created, raw_grants, 0))
}

pub fn update_group(
    state: &AppState,
    group_id: i64,
    req: UpdateGroupReq,
) -> AppResult<PermissionGroupView> {
    let existing = state.iam.require_group(group_id)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("group name must not be empty"));
    }

    let grants = validate_grants(state, req.grants)?;
    validate_policies(&req.policies)?;

    if existing.slug == SYSTEM_ADMIN_GROUP_SLUG {
        if !req.is_admin || !req.enabled {
            return Err(AppError::bad_request(
                "系统内置超级管理员组必须保持启用且具备管理员属性",
            ));
        }
        // Prevent locking out all super-admins by verifying core permissions still evaluate to Allow.
        let simulated = SubjectContext {
            user_id: 0,
            username: "superadmin-check".to_string(),
            group_id: existing.id,
            group_slug: existing.slug.clone(),
            group_is_admin: true,
            user_enabled: true,
            group_enabled: true,
            grants: grants.clone(),
            statements: req.policies.clone(),
        };
        for &(action, resource) in &[
            ("admin:access", "admin"),
            ("users:write", "users"),
            ("groups:write", "groups"),
        ] {
            let res = pbac::evaluate(
                &simulated,
                &EvalContext {
                    action,
                    resource,
                    scope: Some("admin"),
                    ..Default::default()
                },
            );
            if !res.allowed {
                return Err(AppError::bad_request(format!(
                    "超级管理员组必须保留有效权限 '{action}'，防止系统自锁（当前评估结果：{}）",
                    res.reason
                )));
            }
        }
    }

    // Prevent disabling/demoting the last group that has active admin users
    let was_active_admin_group = existing.enabled && existing.is_admin;
    let will_be_active_admin_group = req.enabled && req.is_admin;
    if was_active_admin_group
        && !will_be_active_admin_group
        && state.iam.count_enabled_admin_users_excluding_group(group_id)? == 0
    {
        return Err(AppError::bad_request(
            "该操作将导致系统没有任何可用的管理员账户",
        ));
    }

    let policies_json = serde_json::to_string(&req.policies).unwrap_or_else(|_| "[]".to_string());
    let updated = state.iam.update_group(
        group_id,
        &name,
        req.description.trim(),
        req.is_admin,
        req.enabled,
        &policies_json,
        &grants,
    )?;

    if !req.enabled {
        let _ = state.iam.delete_sessions_for_group(group_id);
    } else if !req.is_admin {
        let _ = state.iam.delete_admin_sessions_for_group(group_id);
    }

    let raw_grants = state.iam.list_group_grants(group_id)?;
    let counts = state.iam.count_users_by_group()?;
    let user_count = counts.get(&group_id).copied().unwrap_or(0);
    Ok(group_to_view(updated, raw_grants, user_count))
}

pub fn delete_group(state: &AppState, group_id: i64) -> AppResult<()> {
    let existing = state.iam.require_group(group_id)?;
    if existing.is_system {
        return Err(AppError::bad_request("系统内置权限组不可删除"));
    }
    let counts = state.iam.count_users_by_group()?;
    if counts.get(&group_id).copied().unwrap_or(0) > 0 {
        return Err(AppError::conflict(
            "该权限组下仍有用户，请先将用户转移到其他权限组后再删除",
        ));
    }
    state.iam.delete_group(group_id)
}

// ---- Permissions Catalog & PBAC Evaluator ----

pub fn list_permissions(state: &AppState) -> AppResult<Vec<PermissionView>> {
    Ok(state
        .iam
        .list_permissions()?
        .into_iter()
        .map(permission_to_view)
        .collect())
}

pub fn create_permission(state: &AppState, req: CreatePermissionReq) -> AppResult<PermissionView> {
    let code = req.code.trim().to_ascii_lowercase();
    if !is_valid_permission_code(&code) {
        return Err(AppError::bad_request(
            "权限标识格式须为 resource:action（仅限小写字母、数字、'-'、'_'、':'）",
        ));
    }
    let name = req.name.trim().to_string();
    let resource = req.resource.trim().to_ascii_lowercase();
    let action = req.action.trim().to_ascii_lowercase();
    if name.is_empty() || resource.is_empty() || action.is_empty() {
        return Err(AppError::bad_request("权限名称、资源与操作不能为空"));
    }
    if state.iam.get_permission_by_code(&code)?.is_some() {
        return Err(AppError::conflict(format!(
            "permission '{code}' already exists"
        )));
    }

    let category = req.category.trim().to_ascii_lowercase();
    let category = if category.is_empty() {
        "custom".to_string()
    } else {
        category
    };
    let created = state.iam.create_permission(
        &code,
        &name,
        &resource,
        &action,
        &category,
        req.description.trim(),
    )?;
    Ok(permission_to_view(created))
}

pub fn delete_permission(state: &AppState, id: i64) -> AppResult<()> {
    let existing = state
        .iam
        .get_permission(id)?
        .ok_or_else(|| AppError::not_found(format!("permission #{id} not found")))?;
    if existing.is_system {
        return Err(AppError::bad_request("系统内置权限不可删除"));
    }
    state.iam.delete_permission(id)
}

pub fn evaluate_pbac(state: &AppState, req: EvaluatePbacReq) -> AppResult<EvalDecision> {
    let action = req.action.trim();
    if action.is_empty() {
        return Err(AppError::bad_request("action must not be empty"));
    }
    let resource = if req.resource.trim().is_empty() {
        "*"
    } else {
        req.resource.trim()
    };

    let subject = if let Some(uid) = req.user_id {
        let user = state.iam.require_user(uid)?;
        let group = state.iam.require_group(user.group_id)?;
        load_subject(state, &user, &group)?
    } else if let Some(gid) = req.group_id {
        let group = state.iam.require_group(gid)?;
        let grants = load_group_grants(state, group.id)?;
        let statements = serde_json::from_str(&group.policies_json).unwrap_or_default();
        SubjectContext {
            user_id: 0,
            username: format!("group:{}", group.slug),
            group_id: group.id,
            group_slug: group.slug.clone(),
            group_is_admin: group.is_admin,
            user_enabled: true,
            group_enabled: group.enabled,
            grants,
            statements,
        }
    } else {
        return Err(AppError::bad_request(
            "must provide either user_id or group_id",
        ));
    };

    Ok(pbac::evaluate(
        &subject,
        &EvalContext {
            action,
            resource,
            scope: req.scope.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            region: req.region.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            resource_id: req
                .resource_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            client_ip: req
                .client_ip
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        },
    ))
}

// ---- Helpers ----

fn load_group_grants(state: &AppState, group_id: i64) -> AppResult<Vec<PermissionGrant>> {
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

fn load_subject(
    state: &AppState,
    user: &UserEntity,
    group: &PermissionGroupEntity,
) -> AppResult<SubjectContext> {
    let grants = load_group_grants(state, group.id)?;
    Ok(build_subject_context(user, group, grants))
}

fn build_auth_user_view(
    state: &AppState,
    user: &UserEntity,
    group: &PermissionGroupEntity,
    subject: &SubjectContext,
    session_scope: &str,
    client_ip: Option<&str>,
) -> AppResult<AuthUserView> {
    let perms = state.iam.list_permissions()?;
    let registered: Vec<(String, String)> = perms
        .into_iter()
        .map(|p| (p.code, p.resource))
        .collect();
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

fn permission_to_view(p: PermissionEntity) -> PermissionView {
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

fn group_to_view(
    g: PermissionGroupEntity,
    raw_grants: Vec<thorn_data::entities::GroupPermissionGrantEntity>,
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
    let policies: Vec<PolicyStatement> =
        serde_json::from_str(&g.policies_json).unwrap_or_default();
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

fn user_to_view(u: UserEntity, group: Option<&PermissionGroupEntity>) -> UserView {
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

fn validate_username(raw: &str) -> AppResult<String> {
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

fn validate_password(pw: &str) -> AppResult<()> {
    if pw.len() < 6 || pw.len() > 128 {
        return Err(AppError::bad_request("密码长度需在 6~128 个字符之间"));
    }
    Ok(())
}

fn validate_slug(raw: &str) -> AppResult<String> {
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

fn is_valid_permission_code(code: &str) -> bool {
    if code.len() < 3 || code.len() > 64 || !code.contains(':') {
        return false;
    }
    code.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ':' || c == '-' || c == '_')
}

fn validate_grants(state: &AppState, grants: Vec<PermissionGrant>) -> AppResult<Vec<PermissionGrant>> {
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

fn validate_policies(policies: &[PolicyStatement]) -> AppResult<()> {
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
