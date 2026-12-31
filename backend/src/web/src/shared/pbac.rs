//! Policy-Based Access Control (PBAC) evaluator.
//!
//! Evaluation semantics (IAM / Cedar style):
//! 1. Disabled user or disabled permission group -> always Deny.
//! 2. Explicit Deny in either direct permission grants or policy statements -> always Deny.
//! 3. Accessing `admin:read` (or `scope == "admin"`) additionally requires `group_is_admin == true`.
//!    That flag is not set by hand: it is derived from the group's own rules by
//!    [`grants_admin_entry`] whenever the group is saved.
//! 4. Explicit Allow in a matching policy statement or direct permission grant -> Allow.
//! 5. Default Deny when nothing matches.

use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Allow,
    Deny,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

/// Optional contextual conditions on a PBAC policy statement.
/// Non-empty lists act as AND predicates across fields and OR within each list.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PolicyCondition {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resource_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ip_prefixes: Vec<String>,
}

impl PolicyCondition {
    /// Whether these conditions hold wherever `other`'s do.
    fn covers(&self, other: &Self) -> bool {
        let list = |mine: &[String], theirs: &[String], covers: fn(&str, &str) -> bool| {
            mine.is_empty()
                || !theirs.is_empty() && theirs.iter().all(|t| mine.iter().any(|m| covers(m, t)))
        };
        let name = |mine: &str, theirs: &str| mine == "*" || mine.eq_ignore_ascii_case(theirs);
        list(&self.scopes, &other.scopes, name)
            && list(&self.regions, &other.regions, name)
            && list(&self.resource_ids, &other.resource_ids, |mine, theirs| {
                pattern_matches(mine, theirs.trim())
            })
            && list(&self.ip_prefixes, &other.ip_prefixes, |mine, theirs| {
                mine.trim() == theirs.trim() || ip_matches(mine, theirs)
            })
    }

    pub fn matches(&self, ctx: &EvalContext<'_>) -> bool {
        if !self.scopes.is_empty() {
            let Some(scope) = ctx.scope else {
                return false;
            };
            if !self
                .scopes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(scope) || s == "*")
            {
                return false;
            }
        }

        if !self.regions.is_empty() {
            let Some(region) = ctx.region else {
                return false;
            };
            if !self
                .regions
                .iter()
                .any(|r| r.eq_ignore_ascii_case(region) || r == "*")
            {
                return false;
            }
        }

        if !self.resource_ids.is_empty() {
            let Some(rid) = ctx.resource_id else {
                return false;
            };
            if !self.resource_ids.iter().any(|p| pattern_matches(p, rid)) {
                return false;
            }
        }

        if !self.ip_prefixes.is_empty() {
            let Some(ip) = ctx.client_ip else {
                return false;
            };
            if !self.ip_prefixes.iter().any(|rule| ip_matches(rule, ip)) {
                return false;
            }
        }

        true
    }
}

/// A single PBAC policy statement attached to a permission group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyStatement {
    pub effect: Effect,
    pub actions: Vec<String>,
    #[serde(default = "default_wildcard_resources")]
    pub resources: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<PolicyCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

fn default_wildcard_resources() -> Vec<String> {
    vec!["*".to_string()]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionGrant {
    pub code: String,
    pub effect: Effect,
}

#[derive(Debug, Clone)]
pub struct SubjectContext {
    pub user_id: i64,
    pub username: String,
    pub group_id: i64,
    pub group_slug: String,
    pub group_is_admin: bool,
    pub user_enabled: bool,
    pub group_enabled: bool,
    pub grants: Vec<PermissionGrant>,
    pub statements: Vec<PolicyStatement>,
}

#[derive(Debug, Clone, Default)]
pub struct EvalContext<'a> {
    pub action: &'a str,
    pub resource: &'a str,
    pub scope: Option<&'a str>,
    pub region: Option<&'a str>,
    pub resource_id: Option<&'a str>,
    pub client_ip: Option<&'a str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvalDecision {
    pub allowed: bool,
    pub matched_effect: Option<Effect>,
    pub reason: String,
}

pub fn evaluate(subject: &SubjectContext, ctx: &EvalContext<'_>) -> EvalDecision {
    if !subject.user_enabled {
        return EvalDecision {
            allowed: false,
            matched_effect: Some(Effect::Deny),
            reason: format!("user '{}' is disabled", subject.username),
        };
    }
    if !subject.group_enabled {
        return EvalDecision {
            allowed: false,
            matched_effect: Some(Effect::Deny),
            reason: format!("permission group '{}' is disabled", subject.group_slug),
        };
    }

    let requires_admin_group = ctx.action == "admin:read"
        || ctx.action.starts_with("admin:")
        || ctx.scope == Some("admin");
    if requires_admin_group && !subject.group_is_admin {
        return EvalDecision {
            allowed: false,
            matched_effect: Some(Effect::Deny),
            reason: format!(
                "permission group '{}' is not an admin group; admin access denied",
                subject.group_slug
            ),
        };
    }

    // 1. Check explicit Deny in direct grants
    for grant in &subject.grants {
        if grant.effect == Effect::Deny && pattern_matches(&grant.code, ctx.action) {
            return EvalDecision {
                allowed: false,
                matched_effect: Some(Effect::Deny),
                reason: format!("explicit deny grant on '{}'", grant.code),
            };
        }
    }

    // 2. Check explicit Deny in PBAC policy statements
    for (idx, stmt) in subject.statements.iter().enumerate() {
        if stmt.effect == Effect::Deny && statement_matches(stmt, ctx) {
            return EvalDecision {
                allowed: false,
                matched_effect: Some(Effect::Deny),
                reason: format!(
                    "explicit deny policy #{} ({})",
                    idx + 1,
                    stmt.description.as_deref().unwrap_or("policy rule")
                ),
            };
        }
    }

    // 3. Check Allow in direct grants
    for grant in &subject.grants {
        if grant.effect == Effect::Allow && pattern_matches(&grant.code, ctx.action) {
            return EvalDecision {
                allowed: true,
                matched_effect: Some(Effect::Allow),
                reason: format!("allowed by group permission grant '{}'", grant.code),
            };
        }
    }

    // 4. Check Allow in PBAC policy statements
    for (idx, stmt) in subject.statements.iter().enumerate() {
        if stmt.effect == Effect::Allow && statement_matches(stmt, ctx) {
            return EvalDecision {
                allowed: true,
                matched_effect: Some(Effect::Allow),
                reason: format!(
                    "allowed by policy #{} ({})",
                    idx + 1,
                    stmt.description.as_deref().unwrap_or("policy rule")
                ),
            };
        }
    }

    // 5. Default Deny
    EvalDecision {
        allowed: false,
        matched_effect: None,
        reason: format!(
            "default deny: no policy allows '{}' on '{}'",
            ctx.action, ctx.resource
        ),
    }
}

/// Checks whether the subject has ANY matching Allow grant or policy statement for `(action, resource)`
/// (even if conditioned on `regions` / `resource_ids`), while still enforcing disabled checks,
/// admin-group gate, `scopes`, `ip_prefixes`, and unconditional explicit Deny rules.
/// Useful for UI menu visibility and list endpoints that subsequently apply row-level PBAC filtering.
pub fn has_scoped_access(
    subject: &SubjectContext,
    action: &str,
    resource: &str,
    scope: Option<&str>,
    client_ip: Option<&str>,
) -> bool {
    if !subject.user_enabled || !subject.group_enabled {
        return false;
    }
    let requires_admin_group =
        action == "admin:read" || action.starts_with("admin:") || scope == Some("admin");
    if requires_admin_group && !subject.group_is_admin {
        return false;
    }

    // Unconditional direct deny blocks everything for this action
    if subject
        .grants
        .iter()
        .any(|g| g.effect == Effect::Deny && pattern_matches(&g.code, action))
    {
        return false;
    }

    let base_ctx = EvalContext {
        action,
        resource,
        scope,
        client_ip,
        ..Default::default()
    };

    // Unconditional policy deny (no region/resource_id narrowing) blocks everything
    for stmt in &subject.statements {
        if stmt.effect == Effect::Deny
            && statement_matches_without_row_scope(stmt, &base_ctx, false)
        {
            return false;
        }
    }

    // Direct Allow grant
    if subject
        .grants
        .iter()
        .any(|g| g.effect == Effect::Allow && pattern_matches(&g.code, action))
    {
        return true;
    }

    // Policy Allow (either unconditional or scoped by region/resource_id)
    subject.statements.iter().any(|stmt| {
        stmt.effect == Effect::Allow && statement_matches_without_row_scope(stmt, &base_ctx, true)
    })
}

fn statement_matches_without_row_scope(
    stmt: &PolicyStatement,
    ctx: &EvalContext<'_>,
    allow_row_conditions: bool,
) -> bool {
    let action_ok = stmt
        .actions
        .iter()
        .any(|pat| pattern_matches(pat, ctx.action));
    if !action_ok {
        return false;
    }
    let resource_ok = if stmt.resources.is_empty() {
        true
    } else {
        stmt.resources
            .iter()
            .any(|pat| pattern_matches(pat, ctx.resource))
    };
    if !resource_ok {
        return false;
    }
    let Some(ref cond) = stmt.conditions else {
        return true;
    };
    if !allow_row_conditions && (!cond.regions.is_empty() || !cond.resource_ids.is_empty()) {
        return false;
    }
    if !cond.scopes.is_empty() {
        let Some(scope) = ctx.scope else {
            return false;
        };
        if !cond
            .scopes
            .iter()
            .any(|s| s.eq_ignore_ascii_case(scope) || s == "*")
        {
            return false;
        }
    }
    if !cond.ip_prefixes.is_empty() {
        let Some(ip) = ctx.client_ip else {
            return false;
        };
        if !cond.ip_prefixes.iter().any(|rule| ip_matches(rule, ip)) {
            return false;
        }
    }
    true
}

/// Whether a group with these grants and policy statements may enter the admin console,
/// i.e. whether it is an admin group. Only IP restrictions are set aside here, since they
/// depend on where a login comes from and are still checked at login time.
pub fn grants_admin_entry(grants: &[PermissionGrant], statements: &[PolicyStatement]) -> bool {
    const ACTION: &str = "admin:read";
    let ctx = EvalContext {
        action: ACTION,
        resource: "admin",
        scope: Some("admin"),
        ..Default::default()
    };
    let ip_bound = |s: &PolicyStatement| {
        s.conditions
            .as_ref()
            .is_some_and(|c| !c.ip_prefixes.is_empty())
    };
    let matches = |s: &PolicyStatement| {
        let mut s = s.clone();
        if let Some(c) = s.conditions.as_mut() {
            c.ip_prefixes.clear();
        }
        statement_matches_without_row_scope(&s, &ctx, true)
    };

    // A deny that holds everywhere wins; one limited to some IPs does not.
    if grants
        .iter()
        .any(|g| g.effect == Effect::Deny && pattern_matches(&g.code, ACTION))
        || statements
            .iter()
            .any(|s| s.effect == Effect::Deny && !ip_bound(s) && matches(s))
    {
        return false;
    }
    grants
        .iter()
        .any(|g| g.effect == Effect::Allow && pattern_matches(&g.code, ACTION))
        || statements
            .iter()
            .any(|s| s.effect == Effect::Allow && matches(s))
}

fn applies_to(stmt: &PolicyStatement, action: &str, resource: &str) -> bool {
    let unconditional = PolicyStatement {
        conditions: None,
        ..stmt.clone()
    };
    statement_matches(
        &unconditional,
        &EvalContext {
            action,
            resource,
            ..Default::default()
        },
    )
}

/// Whether `statements` deny `action` at least wherever the denies among `limits` do, for
/// some regions, resources or addresses only.
pub fn keeps_denies(
    statements: &[PolicyStatement],
    limits: &[PolicyStatement],
    action: &str,
    resource: &str,
) -> bool {
    let denies = |s: &&PolicyStatement| s.effect == Effect::Deny && applies_to(s, action, resource);
    limits.iter().filter(denies).all(|limit| {
        let limit = limit.conditions.clone().unwrap_or_default();
        statements
            .iter()
            .filter(denies)
            .any(|s| s.conditions.as_ref().is_none_or(|c| c.covers(&limit)))
    })
}

/// Whether a group with these rules could ever use `action`, whatever the request's region,
/// resource id, scope or address: the most the group might reach. Only denies that always
/// hold take something away.
pub fn may_ever_allow(
    grants: &[PermissionGrant],
    statements: &[PolicyStatement],
    action: &str,
    resource: &str,
) -> bool {
    let covers = |s: &PolicyStatement| applies_to(s, action, resource);
    let denied = grants
        .iter()
        .any(|g| g.effect == Effect::Deny && pattern_matches(&g.code, action))
        || statements
            .iter()
            .any(|s| s.effect == Effect::Deny && s.conditions.is_none() && covers(s));
    !denied
        && (grants
            .iter()
            .any(|g| g.effect == Effect::Allow && pattern_matches(&g.code, action))
            || statements
                .iter()
                .any(|s| s.effect == Effect::Allow && covers(s)))
}

/// Computes which registered permission codes are effectively allowed for the subject.
/// Portal permissions are evaluated under `scope = "portal"`; all management permissions
/// are evaluated under `scope = "admin"`, preserving `client_ip` context and recognizing
/// row-scoped (region/resource_id) policies for UI navigation visibility.
pub fn effective_permissions(
    subject: &SubjectContext,
    registered: &[(String, String)],
    client_ip: Option<&str>,
) -> Vec<String> {
    let mut allowed = Vec::new();
    for (code, resource) in registered {
        let scope = if code.starts_with("portal:") || resource == "portal" {
            Some("portal")
        } else {
            Some("admin")
        };
        if has_scoped_access(subject, code, resource, scope, client_ip) {
            allowed.push(code.clone());
        }
    }
    allowed
}

fn statement_matches(stmt: &PolicyStatement, ctx: &EvalContext<'_>) -> bool {
    let action_ok = stmt
        .actions
        .iter()
        .any(|pat| pattern_matches(pat, ctx.action));
    if !action_ok {
        return false;
    }
    let resource_ok = if stmt.resources.is_empty() {
        true
    } else {
        stmt.resources
            .iter()
            .any(|pat| pattern_matches(pat, ctx.resource))
    };
    if !resource_ok {
        return false;
    }
    if let Some(ref cond) = stmt.conditions {
        return cond.matches(ctx);
    }
    true
}

/// Matches wildcard patterns: `*`, `prefix:*`, `prefix*`, or exact string.
pub fn pattern_matches(pattern: &str, value: &str) -> bool {
    let p = pattern.trim();
    if p == "*" {
        return true;
    }
    if let Some(prefix) = p.strip_suffix('*') {
        return value.starts_with(prefix);
    }
    p == value
}

/// Matches an IP rule against a client IP:
/// - `*` matches any IP
/// - CIDR notation (`10.0.0.0/8`, `192.168.1.0/24`, `2001:db8::/32`)
/// - Exact IP address (`127.0.0.1`, `::1`)
/// - Boundary-safe prefix (`192.168.1.` or `192.168.1` matches `192.168.1.5`, NOT `192.168.100.5`)
pub fn ip_matches(rule: &str, client_ip: &str) -> bool {
    let r = rule.trim();
    let ip_str = client_ip.trim();
    if r == "*" {
        return true;
    }
    if r.is_empty() || ip_str.is_empty() {
        return false;
    }

    // 1. CIDR match (IPv4 or IPv6)
    if let Some((net_str, prefix_str)) = r.split_once('/') {
        let (Ok(net_ip), Ok(target_ip), Ok(bits)) = (
            net_str.trim().parse::<IpAddr>(),
            ip_str.parse::<IpAddr>(),
            prefix_str.trim().parse::<u8>(),
        ) else {
            return false;
        };
        return match (net_ip, target_ip) {
            (IpAddr::V4(net), IpAddr::V4(target)) => {
                if bits > 32 {
                    return false;
                }
                let mask = if bits == 0 {
                    0u32
                } else {
                    !0u32 << (32 - bits)
                };
                (u32::from(net) & mask) == (u32::from(target) & mask)
            }
            (IpAddr::V6(net), IpAddr::V6(target)) => {
                if bits > 128 {
                    return false;
                }
                let mask = if bits == 0 {
                    0u128
                } else {
                    !0u128 << (128 - bits)
                };
                (u128::from(net) & mask) == (u128::from(target) & mask)
            }
            _ => false,
        };
    }

    // 2. Exact IP match (handles normalized IPv6 forms too)
    if let (Ok(rule_ip), Ok(target_ip)) = (r.parse::<IpAddr>(), ip_str.parse::<IpAddr>()) {
        return rule_ip == target_ip;
    }

    // 3. Boundary-safe prefix match (strip trailing `*` if provided)
    let prefix = r.strip_suffix('*').unwrap_or(r);
    if prefix.is_empty() {
        return true;
    }
    if !ip_str.starts_with(prefix) {
        return false;
    }
    if prefix.ends_with('.') || prefix.ends_with(':') {
        return true;
    }
    match ip_str.as_bytes().get(prefix.len()) {
        None | Some(b'.') | Some(b':') => true,
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_subject(is_admin: bool) -> SubjectContext {
        SubjectContext {
            user_id: 1,
            username: "tester".to_string(),
            group_id: 1,
            group_slug: if is_admin { "admins" } else { "members" }.to_string(),
            group_is_admin: is_admin,
            user_enabled: true,
            group_enabled: true,
            grants: vec![],
            statements: vec![],
        }
    }

    #[test]
    fn explicit_deny_overrides_wildcard_allow() {
        let mut sub = base_subject(true);
        sub.statements.push(PolicyStatement {
            effect: Effect::Allow,
            actions: vec!["*".into()],
            resources: vec!["*".into()],
            conditions: None,
            description: Some("allow all".into()),
        });
        sub.grants.push(PermissionGrant {
            code: "users:write".into(),
            effect: Effect::Deny,
        });

        let ok = evaluate(
            &sub,
            &EvalContext {
                action: "machines:read",
                resource: "machines",
                scope: Some("admin"),
                ..Default::default()
            },
        );
        assert!(ok.allowed);

        let denied = evaluate(
            &sub,
            &EvalContext {
                action: "users:write",
                resource: "users",
                scope: Some("admin"),
                ..Default::default()
            },
        );
        assert!(!denied.allowed);
        assert_eq!(denied.matched_effect, Some(Effect::Deny));
    }

    #[test]
    fn non_admin_group_cannot_access_admin_even_with_wildcard() {
        let mut sub = base_subject(false);
        sub.statements.push(PolicyStatement {
            effect: Effect::Allow,
            actions: vec!["*".into()],
            resources: vec!["*".into()],
            conditions: None,
            description: None,
        });

        let admin_res = evaluate(
            &sub,
            &EvalContext {
                action: "admin:read",
                resource: "admin",
                scope: Some("admin"),
                ..Default::default()
            },
        );
        assert!(!admin_res.allowed);

        let portal_res = evaluate(
            &sub,
            &EvalContext {
                action: "portal:read",
                resource: "portal",
                scope: Some("portal"),
                ..Default::default()
            },
        );
        assert!(portal_res.allowed);
    }

    #[test]
    fn conditional_region_policy_enforces_context() {
        let mut sub = base_subject(true);
        sub.statements.push(PolicyStatement {
            effect: Effect::Allow,
            actions: vec!["machines:*".into()],
            resources: vec!["machines".into()],
            conditions: Some(PolicyCondition {
                regions: vec!["HK".into(), "JP".into()],
                ..Default::default()
            }),
            description: Some("APAC machines only".into()),
        });

        assert!(
            evaluate(
                &sub,
                &EvalContext {
                    action: "machines:write",
                    resource: "machines",
                    scope: Some("admin"),
                    region: Some("HK"),
                    ..Default::default()
                }
            )
            .allowed
        );

        assert!(
            !evaluate(
                &sub,
                &EvalContext {
                    action: "machines:write",
                    resource: "machines",
                    scope: Some("admin"),
                    region: Some("US"),
                    ..Default::default()
                }
            )
            .allowed
        );
    }

    #[test]
    fn ip_matching_supports_cidr_and_respects_octet_boundaries() {
        assert!(ip_matches("192.168.1.0/24", "192.168.1.42"));
        assert!(!ip_matches("192.168.1.0/24", "192.168.2.1"));
        assert!(ip_matches("192.168.1", "192.168.1.5"));
        assert!(!ip_matches("192.168.1", "192.168.100.5"));
        assert!(ip_matches("10.0.", "10.0.12.3"));
        assert!(ip_matches("2001:db8::/32", "2001:db8:abcd::1"));
        assert!(!ip_matches("2001:db8::/32", "2001:db9::1"));
    }

    #[test]
    fn effective_permissions_applies_admin_scope_and_client_ip() {
        let mut sub = base_subject(true);
        sub.statements.push(PolicyStatement {
            effect: Effect::Allow,
            actions: vec!["machines:read".into()],
            resources: vec!["machines".into()],
            conditions: Some(PolicyCondition {
                scopes: vec!["admin".into()],
                ip_prefixes: vec!["10.0.0.0/8".into()],
                ..Default::default()
            }),
            description: None,
        });

        let reg = vec![("machines:read".to_string(), "machines".to_string())];
        assert_eq!(
            effective_permissions(&sub, &reg, Some("10.1.2.3")),
            vec!["machines:read".to_string()]
        );
        assert!(effective_permissions(&sub, &reg, Some("203.0.113.5")).is_empty());
    }

    #[test]
    fn admin_group_follows_the_admin_entry_permission() {
        let grant = |code: &str, effect| PermissionGrant {
            code: code.to_string(),
            effect,
        };
        let stmt = |effect, action: &str, cond: Option<PolicyCondition>| PolicyStatement {
            effect,
            actions: vec![action.to_string()],
            resources: vec!["*".to_string()],
            conditions: cond,
            description: None,
        };
        let ips = || {
            Some(PolicyCondition {
                ip_prefixes: vec!["10.0.0.0/8".to_string()],
                ..Default::default()
            })
        };

        // Nothing granted, or only portal access: not an admin group.
        assert!(!grants_admin_entry(&[], &[]));
        assert!(!grants_admin_entry(
            &[grant("portal:read", Effect::Allow)],
            &[]
        ));
        // The admin entry permission, directly or through a wildcard rule.
        assert!(grants_admin_entry(
            &[grant("admin:read", Effect::Allow)],
            &[]
        ));
        assert!(grants_admin_entry(&[], &[stmt(Effect::Allow, "*", None)]));
        // An IP-limited allow still makes it an admin group (checked again at login).
        assert!(grants_admin_entry(
            &[],
            &[stmt(Effect::Allow, "admin:read", ips())]
        ));
        // A rule limited to the portal does not.
        let portal_only = Some(PolicyCondition {
            scopes: vec!["portal".to_string()],
            ..Default::default()
        });
        assert!(!grants_admin_entry(
            &[],
            &[stmt(Effect::Allow, "*", portal_only)]
        ));
        // A deny everywhere wins over an allow; a deny for some IPs does not.
        assert!(!grants_admin_entry(
            &[grant("admin:read", Effect::Allow)],
            &[stmt(Effect::Deny, "admin:*", None)]
        ));
        assert!(!grants_admin_entry(
            &[grant("admin:read", Effect::Deny)],
            &[stmt(Effect::Allow, "*", None)]
        ));
        assert!(grants_admin_entry(
            &[grant("admin:read", Effect::Allow)],
            &[stmt(Effect::Deny, "admin:read", ips())]
        ));
    }
}
