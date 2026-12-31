use super::features::RefreshToken;
use crate::shared::pbac::{PermissionGrant, PolicyStatement};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct PermissionView {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub resource: String,
    pub action: String,
    pub category: String,
    pub description: String,
    pub is_system: bool,
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreatePermissionReq {
    pub code: String,
    pub name: String,
    pub resource: String,
    pub action: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default)]
    pub description: String,
}

fn default_category() -> String {
    "custom".to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct PermissionGroupView {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub is_admin: bool,
    pub is_system: bool,
    pub enabled: bool,
    /// Whether people who sign themselves up join this group.
    pub register_default: bool,
    pub grants: Vec<PermissionGrant>,
    pub policies: Vec<PolicyStatement>,
    pub user_count: usize,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateGroupReq {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub grants: Vec<PermissionGrant>,
    #[serde(default)]
    pub policies: Vec<PolicyStatement>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateGroupReq {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub enabled: bool,
    #[serde(default)]
    pub grants: Vec<PermissionGrant>,
    #[serde(default)]
    pub policies: Vec<PolicyStatement>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct UserView {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub email_verified: bool,
    pub group_id: i64,
    pub group_slug: String,
    pub group_name: String,
    pub group_is_admin: bool,
    pub enabled: bool,
    pub remark: String,
    pub last_login_at: Option<i64>,
    pub last_login_ip: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserReq {
    pub username: String,
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    pub password: String,
    pub group_id: i64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub remark: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserReq {
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    pub group_id: i64,
    pub enabled: bool,
    #[serde(default)]
    pub remark: String,
    #[serde(default)]
    pub password: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MoveUsersReq {
    pub user_ids: Vec<i64>,
    /// The group they move to.
    pub group_id: i64,
}

#[derive(Debug, Deserialize)]
pub struct SetUsersEnabledReq {
    pub user_ids: Vec<i64>,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct DeleteUsersReq {
    pub user_ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
pub struct RegisterReq {
    pub username: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    pub password: String,
    /// Required when the site makes new accounts confirm their email.
    #[serde(default)]
    pub email_code: String,
}

/// Asks for a verification code by mail.
#[derive(Debug, Deserialize)]
pub struct SendEmailCodeReq {
    /// "register" or "reset".
    pub purpose: String,
    /// register: the address to confirm.
    #[serde(default)]
    pub email: String,
    /// reset: the username or email of the account.
    #[serde(default)]
    pub account: String,
}

/// Signed in: asks for a code at the new address to bind.
#[derive(Debug, Deserialize)]
pub struct BindEmailCodeReq {
    pub email: String,
    /// The user's password or two-step code; see `signin::confirm`.
    #[serde(default)]
    pub proof: String,
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordReq {
    /// Username or email of the account.
    pub account: String,
    pub code: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmailCodeSentView {
    pub message: String,
    /// Seconds before another code can be requested.
    pub cooldown: i64,
}

/// First-run setup: creates the first administrator of an uninitialized panel.
#[derive(Debug, Deserialize)]
pub struct SetupReq {
    pub username: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    pub password: String,
    /// See [`crate::AppState::setup_token`].
    #[serde(default)]
    pub setup_token: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProfileReq {
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub current_password: Option<String>,
    #[serde(default)]
    pub new_password: Option<String>,
    /// Code sent to the new email; needed to change it while site mail is on.
    #[serde(default)]
    pub email_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthConfigView {
    pub site_name: String,
    pub allow_register: bool,
    /// No account exists yet: the UI must run first-run setup before anything else.
    pub needs_setup: bool,
    /// First-run setup must present the setup token.
    pub setup_token_required: bool,
    pub setup_min_password_len: usize,
    /// Site mail is on: passwords can be reset by email and email changes are confirmed.
    pub email_enabled: bool,
    /// Registering needs an email confirmed with a code.
    pub register_email_required: bool,
    /// Email domains accounts may be registered with; empty allows any, or no email.
    pub register_email_domains: Vec<String>,
    /// What the login and sign-up pages show the Turnstile widget with; empty when off.
    pub turnstile_site_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthUserView {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub group_id: i64,
    pub group_slug: String,
    pub group_name: String,
    pub group_is_admin: bool,
    pub session_scope: String,
    pub can_access_admin: bool,
    pub can_access_portal: bool,
    pub effective_permissions: Vec<String>,
    pub policies: Vec<PolicyStatement>,
    pub last_login_at: Option<i64>,
    /// Base URL for subscription links; empty means the address the page is on.
    pub sub_base: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthSessionView {
    /// The access token.
    pub token: String,
    /// Seconds until it expires.
    pub expires_in: i64,
    pub scope: String,
    pub user: AuthUserView,
    /// Goes into a cookie, never into the answer itself.
    #[serde(skip)]
    pub refresh: RefreshToken,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalServiceItem {
    pub machine_id: String,
    pub name: String,
    pub region: Option<String>,
    pub online: bool,
    pub running_nodes: usize,
    pub protocols: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalSummaryView {
    pub user: AuthUserView,
    pub machines_total: usize,
    pub machines_online: usize,
    pub nodes_running: usize,
    pub active_regions: Vec<String>,
    pub services: Vec<PortalServiceItem>,
}

#[derive(Debug, Deserialize)]
pub struct EvaluatePbacReq {
    #[serde(default)]
    pub user_id: Option<i64>,
    #[serde(default)]
    pub group_id: Option<i64>,
    pub action: String,
    #[serde(default = "default_wildcard")]
    pub resource: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub resource_id: Option<String>,
    #[serde(default)]
    pub client_ip: Option<String>,
}

fn default_wildcard() -> String {
    "*".to_string()
}
