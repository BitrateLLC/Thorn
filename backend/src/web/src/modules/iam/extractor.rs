use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{self, Effect, EvalContext, PermissionGrant, PolicyStatement, SubjectContext};
use crate::shared::security::sha256_hex;
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::header;
use axum::http::request::Parts;
use chrono::Utc;
use std::net::SocketAddr;
use thorn_data::entities::{PermissionGroupEntity, UserEntity};

#[derive(Debug, Clone)]
pub struct AuthPrincipal {
    pub user: UserEntity,
    pub group: PermissionGroupEntity,
    pub subject: SubjectContext,
    pub session_token_hash: String,
    pub session_scope: String,
    pub client_ip: Option<String>,
}

impl AuthPrincipal {
    /// Checks whether this principal is permitted to perform an admin action (without erroring).
    pub fn has_admin_permission(&self, action: &str, resource: &str) -> bool {
        self.require_admin(action, resource).is_ok()
    }

    /// Checks whether this principal has either unconditional or row-scoped (region/resource_id)
    /// access to an admin action, after enforcing admin session & `admin:access`.
    pub fn require_scoped_admin(&self, action: &str, resource: &str) -> AppResult<()> {
        self.require_admin("admin:access", "admin")?;
        if pbac::has_scoped_access(
            &self.subject,
            action,
            resource,
            Some("admin"),
            self.client_ip.as_deref(),
        ) {
            Ok(())
        } else {
            Err(AppError::forbidden(format!(
                "default deny: no policy allows '{action}' on '{resource}'"
            )))
        }
    }

    /// Enforces admin-scoped session, PBAC `admin:access`, and the specific admin action.
    pub fn require_admin(&self, action: &str, resource: &str) -> AppResult<()> {
        self.require_admin_with_ctx(action, resource, None, None)
    }

    pub fn require_admin_with_ctx(
        &self,
        action: &str,
        resource: &str,
        region: Option<&str>,
        resource_id: Option<&str>,
    ) -> AppResult<()> {
        if self.session_scope != "admin" {
            return Err(AppError::forbidden(
                "当前会话为前台门户会话，请通过管理后台入口重新登录后操作",
            ));
        }

        let admin_gate = pbac::evaluate(
            &self.subject,
            &EvalContext {
                action: "admin:access",
                resource: "admin",
                scope: Some("admin"),
                region,
                resource_id,
                client_ip: self.client_ip.as_deref(),
            },
        );
        if !admin_gate.allowed {
            return Err(AppError::forbidden(admin_gate.reason));
        }

        if action != "admin:access" {
            let decision = pbac::evaluate(
                &self.subject,
                &EvalContext {
                    action,
                    resource,
                    scope: Some("admin"),
                    region,
                    resource_id,
                    client_ip: self.client_ip.as_deref(),
                },
            );
            if !decision.allowed {
                return Err(AppError::forbidden(decision.reason));
            }
        }
        Ok(())
    }

    /// Enforces that the principal satisfies at least one of the given admin (action, resource) pairs.
    pub fn require_any_admin(&self, candidates: &[(&str, &str)]) -> AppResult<()> {
        if self.session_scope != "admin" {
            return Err(AppError::forbidden(
                "当前会话为前台门户会话，请通过管理后台入口重新登录后操作",
            ));
        }
        let mut last_err = AppError::forbidden("access denied");
        for &(action, resource) in candidates {
            match self.require_admin(action, resource) {
                Ok(()) => return Ok(()),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// Enforces PBAC `portal:access` and optional portal sub-action.
    pub fn require_portal(&self, action: &str, resource: &str) -> AppResult<()> {
        let portal_gate = pbac::evaluate(
            &self.subject,
            &EvalContext {
                action: "portal:access",
                resource: "portal",
                scope: Some("portal"),
                client_ip: self.client_ip.as_deref(),
                ..Default::default()
            },
        );
        if !portal_gate.allowed {
            return Err(AppError::forbidden(portal_gate.reason));
        }

        if action != "portal:access" {
            let decision = pbac::evaluate(
                &self.subject,
                &EvalContext {
                    action,
                    resource,
                    scope: Some("portal"),
                    client_ip: self.client_ip.as_deref(),
                    ..Default::default()
                },
            );
            if !decision.allowed {
                return Err(AppError::forbidden(decision.reason));
            }
        }
        Ok(())
    }
}

pub fn build_subject_context(
    user: &UserEntity,
    group: &PermissionGroupEntity,
    grants: Vec<PermissionGrant>,
) -> SubjectContext {
    let statements: Vec<PolicyStatement> =
        serde_json::from_str(&group.policies_json).unwrap_or_default();
    SubjectContext {
        user_id: user.id,
        username: user.username.clone(),
        group_id: group.id,
        group_slug: group.slug.clone(),
        group_is_admin: group.is_admin,
        user_enabled: user.enabled,
        group_enabled: group.enabled,
        grants,
        statements,
    }
}

pub fn parse_bearer_token(headers: &axum::http::HeaderMap) -> Option<&str> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = raw.strip_prefix("Bearer ")?.trim();
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

/// Resolves the true client IP address:
/// - By default (`trust_proxy == false`), ONLY uses the real TCP peer address from `ConnectInfo<SocketAddr>`.
/// - When `trust_proxy == true`, checks `X-Real-IP`, then the rightmost entry in `X-Forwarded-For`
///   (appended by the trusted reverse proxy, preventing client-side left-prepending spoofing),
///   falling back to the peer socket address.
pub fn extract_client_ip(
    headers: &axum::http::HeaderMap,
    peer_addr: Option<SocketAddr>,
    trust_proxy: bool,
) -> Option<String> {
    if trust_proxy {
        if let Some(real_ip) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
            let trimmed = real_ip.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
            if let Some(rightmost) = xff
                .rsplit(',')
                .map(str::trim)
                .find(|s| !s.is_empty())
            {
                return Some(rightmost.to_string());
            }
        }
    }
    peer_addr.map(|addr| addr.ip().to_string())
}

impl FromRequestParts<AppState> for AuthPrincipal {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let raw_token = parse_bearer_token(&parts.headers)
            .ok_or_else(|| AppError::unauthorized("missing or invalid bearer token"))?;
        let token_hash = sha256_hex(raw_token);
        let session = state
            .iam
            .get_session_by_token_hash(&token_hash)?
            .ok_or_else(|| AppError::unauthorized("session not found or expired"))?;

        let now = Utc::now().timestamp();
        if session.expires_at <= now {
            let _ = state.iam.delete_session_by_token_hash(&token_hash);
            return Err(AppError::unauthorized("session expired"));
        }

        let user = state
            .iam
            .get_user(session.user_id)?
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

        let grant_entities = state.iam.list_group_grants(group.id)?;
        let grants: Vec<PermissionGrant> = grant_entities
            .into_iter()
            .filter_map(|g| {
                Effect::parse(&g.effect).map(|effect| PermissionGrant {
                    code: g.permission_code,
                    effect,
                })
            })
            .collect();

        if now - session.last_used_at >= 60 {
            let _ = state.iam.touch_session(session.id, now);
        }

        let subject = build_subject_context(&user, &group, grants);
        let peer_addr = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0);
        let client_ip = extract_client_ip(&parts.headers, peer_addr, state.trust_proxy);

        Ok(AuthPrincipal {
            user,
            group,
            subject,
            session_token_hash: token_hash,
            session_scope: session.scope,
            client_ip,
        })
    }
}
