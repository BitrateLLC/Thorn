use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MailFormat {
    #[default]
    Text,
    Html,
}

impl MailFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Html => "html",
        }
    }
    pub fn parse(s: &str) -> Self {
        if s == "html" { Self::Html } else { Self::Text }
    }
}

/// Subject and text with their `{{variables}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailContent {
    pub subject: String,
    pub body: String,
    #[serde(default)]
    pub format: MailFormat,
}

// ---- Templates ----

#[derive(Debug, Clone, Serialize)]
pub struct VariableView {
    pub name: &'static str,
    pub label: &'static str,
    /// Stands in for the value in previews and test mails.
    pub sample: &'static str,
}

/// The text of a mail the panel sends by itself.
#[derive(Debug, Clone, Serialize)]
pub struct SystemTemplateView {
    pub code: &'static str,
    pub name: &'static str,
    #[serde(flatten)]
    pub content: MailContent,
    pub variables: Vec<VariableView>,
    /// Changed from the built-in text.
    pub customized: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MailTemplateView {
    pub id: i64,
    pub name: String,
    #[serde(flatten)]
    pub content: MailContent,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TemplatesView {
    pub system: Vec<SystemTemplateView>,
    pub custom: Vec<MailTemplateView>,
    /// What custom templates and mails to many users may use.
    pub variables: Vec<VariableView>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveTemplateReq {
    pub name: String,
    #[serde(flatten)]
    pub content: MailContent,
}

// ---- Campaigns ----

/// Who a mail to many users is for. Accounts that are off, have no email or unsubscribed
/// never get one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audience {
    pub scope: AudienceScope,
    /// The plans or groups of those scopes.
    #[serde(default)]
    pub ids: Vec<i64>,
    /// Only addresses their owners have confirmed.
    #[serde(default)]
    pub verified_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudienceScope {
    All,
    /// With a running subscription
    Active,
    /// Without one
    Inactive,
    /// With a running subscription to one of these plans
    Plans,
    Groups,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudienceOption {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudienceOptions {
    pub plans: Vec<AudienceOption>,
    pub groups: Vec<AudienceOption>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveCampaignReq {
    #[serde(flatten)]
    pub content: MailContent,
    pub audience: Audience,
    #[serde(default = "default_per_minute")]
    pub per_minute: i64,
}

fn default_per_minute() -> i64 {
    60
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Progress {
    pub total: i64,
    pub sent: i64,
    pub failed: i64,
    pub skipped: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CampaignView {
    pub id: i64,
    #[serde(flatten)]
    pub content: MailContent,
    pub audience: Audience,
    pub per_minute: i64,
    pub status: String,
    pub progress: Progress,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CampaignAction {
    /// A draft goes out.
    Send,
    Pause,
    Resume,
    /// The failed ones go out again.
    Retry,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CampaignActionReq {
    pub action: CampaignAction,
    /// Address the panel is open at, for unsubscribe links when no public address is set.
    #[serde(default)]
    pub origin: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SendTestReq {
    pub to: String,
    #[serde(flatten)]
    pub content: MailContent,
    /// The system template it is for, which decides the variables; none for other mails.
    #[serde(default)]
    pub code: Option<String>,
}

// ---- Log ----

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct LogQuery {
    pub kind: String,
    pub status: String,
    pub campaign_id: Option<i64>,
    /// Part of the address or subject.
    pub q: String,
    /// From 1.
    pub page: i64,
    pub page_size: i64,
}

impl Default for LogQuery {
    fn default() -> Self {
        Self {
            kind: String::new(),
            status: String::new(),
            campaign_id: None,
            q: String::new(),
            page: 1,
            page_size: 20,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MailLogView {
    pub id: i64,
    pub kind: String,
    pub campaign_id: Option<i64>,
    pub username: Option<String>,
    pub recipient: String,
    pub subject: String,
    pub status: String,
    pub error: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MailLogPage {
    pub items: Vec<MailLogView>,
    pub total: i64,
}

// ---- Unsubscribing ----

#[derive(Debug, Clone, Serialize)]
pub struct SubscriberView {
    /// Masked: whoever holds the link need not learn the address.
    pub email: String,
    pub subscribed: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SetSubscribedReq {
    pub subscribed: bool,
}
