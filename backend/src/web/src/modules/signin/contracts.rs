use crate::modules::iam::contracts::AuthSessionView;
use crate::shared::form::FieldSpec;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Sign-in settings (系统设置 → 登录方式), kept as one JSON row. Secrets stay here.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SigninSettings {
    /// The panel's address as browsers open it, like `https://panel.example.com`.
    /// Provider callbacks and the passkey domain come from it.
    pub public_url: String,
    pub passkey: bool,
    pub email_code: bool,
    pub providers: Vec<ProviderConfig>,
}

/// One configured identity provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// The last segment of its URLs, and what linked accounts refer to.
    pub code: String,
    /// See [`super::providers::ProviderMeta::kind`].
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub config: BTreeMap<String, String>,
}

impl ProviderConfig {
    pub fn get(&self, key: &str) -> &str {
        self.config.get(key).map(|v| v.trim()).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Flow {
    /// The browser goes to the provider and comes back to the callback URL.
    Redirect,
    /// The provider's widget runs on the login page and hands it signed data.
    Widget,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderMeta {
    pub kind: &'static str,
    pub label: &'static str,
    pub flow: Flow,
    pub help: &'static str,
    pub fields: Vec<FieldSpec>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderConfigView {
    pub code: String,
    pub kind: String,
    pub name: String,
    pub enabled: bool,
    /// Without secrets.
    pub config: BTreeMap<String, String>,
    pub secrets_set: Vec<String>,
    /// What to register at the provider, once the panel address is set.
    pub callback_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SigninSettingsView {
    pub public_url: String,
    pub passkey: bool,
    pub email_code: bool,
    pub providers: Vec<ProviderConfigView>,
    pub kinds: Vec<ProviderMeta>,
}

/// A provider as login pages see it.
#[derive(Debug, Clone, Serialize)]
pub struct PublicProvider {
    pub code: String,
    pub kind: String,
    pub name: String,
    pub flow: Flow,
    /// The bot's numeric id, for Telegram's sign-in window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub telegram_bot_id: Option<String>,
}

/// Which ways of signing in the login pages should offer.
#[derive(Debug, Clone, Serialize)]
pub struct SigninMethodsView {
    pub passkey: bool,
    pub email_code: bool,
    pub providers: Vec<PublicProvider>,
}

/// What every way of signing in answers: a session, or a request for the second factor.
/// Linking an account from the profile answers with the provider's name instead.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum SigninReply {
    Session(Box<AuthSessionView>),
    SecondFactor {
        mfa_ticket: String,
        mfa_expires_in: u64,
    },
    Linked {
        linked: String,
    },
}

fn default_target() -> String {
    "portal".into()
}

#[derive(Debug, Deserialize)]
pub struct PasswordLoginReq {
    pub username: String,
    pub password: String,
    /// `"portal"` (default) or `"admin"`.
    #[serde(default = "default_target")]
    pub target: String,
}

#[derive(Debug, Deserialize)]
pub struct TargetReq {
    #[serde(default = "default_target")]
    pub target: String,
}

#[derive(Debug, Deserialize)]
pub struct EmailLoginSendReq {
    pub account: String,
}

#[derive(Debug, Deserialize)]
pub struct EmailLoginReq {
    pub account: String,
    pub code: String,
    #[serde(default = "default_target")]
    pub target: String,
}

#[derive(Debug, Deserialize)]
pub struct MfaReq {
    pub ticket: String,
    pub code: String,
}

#[derive(Debug, Deserialize)]
pub struct HandoffReq {
    pub handoff: String,
}

#[derive(Debug, Serialize)]
pub struct StartView {
    /// Where to send the browser; `None` for widget providers.
    pub url: Option<String>,
    pub state: String,
}

#[derive(Debug, Deserialize)]
pub struct WidgetReq {
    pub state: String,
    pub data: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct PasskeyLoginOptionsView {
    pub challenge_id: String,
    /// base64url
    pub challenge: String,
    pub rp_id: String,
    pub timeout_ms: u64,
}

/// What `navigator.credentials.get()` returned, base64url throughout.
#[derive(Debug, Deserialize)]
pub struct PasskeyLoginReq {
    pub challenge_id: String,
    #[serde(default = "default_target")]
    pub target: String,
    pub credential_id: String,
    pub client_data_json: String,
    pub authenticator_data: String,
    pub signature: String,
}

#[derive(Debug, Serialize)]
pub struct PasskeyRp {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct PasskeyUser {
    /// base64url
    pub id: String,
    pub name: String,
    pub display_name: String,
}

#[derive(Debug, Serialize)]
pub struct PasskeyRegisterOptionsView {
    pub challenge_id: String,
    pub challenge: String,
    pub rp: PasskeyRp,
    pub user: PasskeyUser,
    pub exclude_credentials: Vec<String>,
    pub algorithms: Vec<i64>,
    pub timeout_ms: u64,
}

/// What `navigator.credentials.create()` returned, base64url throughout.
#[derive(Debug, Deserialize)]
pub struct PasskeyRegisterReq {
    pub challenge_id: String,
    #[serde(default)]
    pub name: String,
    pub credential_id: String,
    pub client_data_json: String,
    pub authenticator_data: String,
    /// `AuthenticatorAttestationResponse.getPublicKey()`
    pub public_key: String,
    pub algorithm: i64,
}

#[derive(Debug, Serialize)]
pub struct PasskeyView {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct IdentityView {
    pub id: i64,
    pub provider: String,
    /// Empty when the provider has since been removed from the settings.
    pub provider_name: String,
    pub kind: String,
    pub email: String,
    pub display_name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

/// How one user signs in, for the admin's user list.
#[derive(Debug, Default, Serialize)]
pub struct UserSigninView {
    pub user_id: i64,
    pub totp_enabled: bool,
    pub passkeys: i64,
    pub identities: Vec<IdentityView>,
}

/// What a user has to show again before a session may add another way of signing in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Proof {
    None,
    Password,
    /// A two-step code or a recovery code.
    Code,
}

#[derive(Debug, Default, Deserialize)]
pub struct ProofReq {
    /// See [`Proof`]; empty when none is needed.
    #[serde(default)]
    pub proof: String,
}

/// Everything the profile shows under 登录与安全.
#[derive(Debug, Serialize)]
pub struct SecurityView {
    /// What adding another way in will ask for.
    pub proof: Proof,
    pub totp_enabled: bool,
    pub recovery_codes_left: usize,
    pub passkey_enabled: bool,
    pub passkeys: Vec<PasskeyView>,
    pub identities: Vec<IdentityView>,
    /// Enabled providers this user has not linked yet.
    pub linkable: Vec<PublicProvider>,
}

#[derive(Debug, Serialize)]
pub struct TotpSetupView {
    pub setup_id: String,
    pub secret: String,
    pub otpauth_url: String,
    pub qr_svg: String,
}

#[derive(Debug, Deserialize)]
pub struct TotpEnableReq {
    pub setup_id: String,
    pub code: String,
}

#[derive(Debug, Deserialize)]
pub struct CodeReq {
    pub code: String,
}

#[derive(Debug, Serialize)]
pub struct RecoveryCodesView {
    pub recovery_codes: Vec<String>,
}
