use crate::AppState;
use crate::modules::iam::features::load_account;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{self, EvalContext, PermissionGrant, PolicyStatement, SubjectContext};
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
    pub session_id: i64,
    pub session_scope: String,
    pub client_ip: Option<String>,
}

impl AuthPrincipal {
    /// The same account as it is now, for what goes on after the request: an error once its
    /// session has ended or it was disabled.
    pub fn again(&self, state: &AppState) -> AppResult<Self> {
        if !state.iam.session_exists(self.session_id)? {
            return Err(AppError::unauthorized("session not found or expired"));
        }
        let (user, group, subject) = load_account(state, self.user.id)?;
        Ok(Self {
            user,
            group,
            subject,
            ..self.clone()
        })
    }

    /// Checks whether this principal is permitted to perform an admin action (without erroring).
    pub fn has_admin_permission(&self, action: &str, resource: &str) -> bool {
        self.require_admin(action, resource).is_ok()
    }

    /// Checks whether this principal has either unconditional or row-scoped (region/resource_id)
    /// access to an admin action, after enforcing admin session & `admin:read`.
    pub fn require_scoped_admin(&self, action: &str, resource: &str) -> AppResult<()> {
        self.require_admin("admin:read", "admin")?;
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

    /// Enforces admin-scoped session, PBAC `admin:read`, and the specific admin action.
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
                action: "admin:read",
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

        if action != "admin:read" {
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

    /// Enforces PBAC `portal:read` and optional portal sub-action.
    pub fn require_portal(&self, action: &str, resource: &str) -> AppResult<()> {
        let portal_gate = pbac::evaluate(
            &self.subject,
            &EvalContext {
                action: "portal:read",
                resource: "portal",
                scope: Some("portal"),
                client_ip: self.client_ip.as_deref(),
                ..Default::default()
            },
        );
        if !portal_gate.allowed {
            return Err(AppError::forbidden(portal_gate.reason));
        }

        if action != "portal:read" {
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
    if token.is_empty() { None } else { Some(token) }
}

/// The client's address: the peer of the connection or, with `trust_proxy`, the one the
/// reverse proxy saw.
///
/// That is the last entry of `X-Forwarded-For`, which proxies append themselves; whatever
/// comes before it the client may have sent. `X-Real-IP` counts only without that header:
/// Envoy (Istio) and others pass on what the client put there.
pub fn extract_client_ip(
    headers: &axum::http::HeaderMap,
    peer_addr: Option<SocketAddr>,
    trust_proxy: bool,
) -> Option<String> {
    let last = |name: &str| {
        let value = headers.get_all(name).iter().next_back()?.to_str().ok()?;
        let ip = value.rsplit(',').next()?.trim();
        (!ip.is_empty()).then(|| ip.to_string())
    };
    if trust_proxy && let Some(ip) = last("x-forwarded-for").or_else(|| last("x-real-ip")) {
        return Some(ip);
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
        let now = Utc::now().timestamp();
        let session = state
            .iam
            .get_session_by_access_token(&token_hash, now)?
            .ok_or_else(|| AppError::unauthorized("session not found or expired"))?;
        let (user, group, subject) = load_account(state, session.user_id)?;

        if now - session.last_used_at >= 60 {
            let _ = state.iam.touch_session(session.id, now);
        }

        let peer_addr = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0);
        let client_ip = extract_client_ip(&parts.headers, peer_addr, state.trust_proxy);

        Ok(AuthPrincipal {
            user,
            group,
            subject,
            session_id: session.id,
            session_scope: session.scope,
            client_ip,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::extract_client_ip;
    use axum::http::HeaderMap;

    #[test]
    fn clients_cannot_choose_their_own_address() {
        let ip = |headers: &[(&'static str, &str)], trust| {
            let mut map = HeaderMap::new();
            for (name, value) in headers {
                map.append(*name, value.parse().unwrap());
            }
            let peer = "10.0.0.1:5000".parse().unwrap();
            extract_client_ip(&map, Some(peer), trust).unwrap()
        };
        let forged = [
            ("x-real-ip", "6.6.6.6"),
            ("x-forwarded-for", "7.7.7.7, 203.0.113.9"),
        ];
        assert_eq!(ip(&forged, true), "203.0.113.9");
        assert_eq!(ip(&forged, false), "10.0.0.1");
        let two = [
            ("x-forwarded-for", "7.7.7.7"),
            ("x-forwarded-for", "203.0.113.9"),
        ];
        assert_eq!(ip(&two, true), "203.0.113.9");
        assert_eq!(ip(&[("x-real-ip", "203.0.113.9")], true), "203.0.113.9");
        assert_eq!(ip(&[], true), "10.0.0.1");
    }
}
