use serde::{Deserialize, Serialize};

/// How the SMTP connection is secured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MailSecurity {
    /// TLS from the first byte (usually port 465).
    #[default]
    Tls,
    /// Plain connection upgraded with STARTTLS (usually port 587).
    Starttls,
    /// No encryption (local relays only).
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MailSettings {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub security: MailSecurity,
    pub username: String,
    pub password: String,
    pub from_address: String,
    pub from_name: String,
    /// New accounts must confirm their email with a code before registering.
    pub verify_register: bool,
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: 465,
            security: MailSecurity::Tls,
            username: String::new(),
            password: String::new(),
            from_address: String::new(),
            from_name: String::new(),
            verify_register: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TelegramSettings {
    pub enabled: bool,
    pub bot_token: String,
    pub chat_id: String,
    /// Bot API base URL; empty means `https://api.telegram.org`. Set it to a
    /// reverse proxy when the panel cannot reach Telegram directly.
    pub api_base: String,
}

/// Which events send a notification.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotifyEvents {
    /// Telegram: a machine stayed offline past the grace period, and when it is back.
    pub machine_offline: bool,
    /// Telegram: an agent could not apply a pushed configuration.
    pub sync_failed: bool,
    /// Telegram: a virtual machine could not be created or changed.
    pub idc_problem: bool,
    /// Telegram: an order was paid.
    pub order_paid: bool,
    /// Telegram: a user opened a ticket or replied to one.
    pub ticket_new: bool,
    /// Mail: tell the user when staff answer their ticket.
    pub ticket_reply: bool,
    /// Mail: remind users before their subscription expires.
    pub expiry_reminder: bool,
    /// How many days before expiry the reminder goes out.
    pub expiry_reminder_days: u32,
}

impl Default for NotifyEvents {
    fn default() -> Self {
        Self {
            machine_offline: true,
            sync_failed: true,
            idc_problem: true,
            order_paid: true,
            ticket_new: true,
            ticket_reply: true,
            expiry_reminder: true,
            expiry_reminder_days: 3,
        }
    }
}

/// Stored notification settings (secrets included; never sent to the browser).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSettings {
    pub mail: MailSettings,
    pub telegram: TelegramSettings,
    pub events: NotifyEvents,
}

#[derive(Debug, Clone, Serialize)]
pub struct MailSettingsView {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub security: MailSecurity,
    pub username: String,
    /// Whether a password is stored; the password itself is never returned.
    pub password_set: bool,
    pub from_address: String,
    pub from_name: String,
    pub verify_register: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TelegramSettingsView {
    pub enabled: bool,
    /// Whether a bot token is stored; the token itself is never returned.
    pub bot_token_set: bool,
    pub chat_id: String,
    pub api_base: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NotificationSettingsView {
    pub mail: MailSettingsView,
    pub telegram: TelegramSettingsView,
    pub events: NotifyEvents,
}

impl From<&NotificationSettings> for NotificationSettingsView {
    fn from(s: &NotificationSettings) -> Self {
        Self {
            mail: MailSettingsView {
                enabled: s.mail.enabled,
                host: s.mail.host.clone(),
                port: s.mail.port,
                security: s.mail.security,
                username: s.mail.username.clone(),
                password_set: !s.mail.password.is_empty(),
                from_address: s.mail.from_address.clone(),
                from_name: s.mail.from_name.clone(),
                verify_register: s.mail.verify_register,
            },
            telegram: TelegramSettingsView {
                enabled: s.telegram.enabled,
                bot_token_set: !s.telegram.bot_token.is_empty(),
                chat_id: s.telegram.chat_id.clone(),
                api_base: s.telegram.api_base.clone(),
            },
            events: s.events.clone(),
        }
    }
}

/// Settings as submitted by the settings page. An empty or missing password or
/// bot token keeps the stored one, so the browser never needs to know it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UpdateNotificationSettingsReq {
    pub mail: MailSettings,
    pub telegram: TelegramSettings,
    pub events: NotifyEvents,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TestMailReq {
    /// The mail settings on the page, saved or not.
    #[serde(default)]
    pub mail: MailSettings,
    /// Where the test message goes.
    pub to: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TestTelegramReq {
    /// The Telegram settings on the page, saved or not.
    #[serde(default)]
    pub telegram: TelegramSettings,
}
