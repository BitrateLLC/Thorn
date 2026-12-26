use serde::{Deserialize, Serialize};

/// Kept as one JSON row in `system_settings`. The secret stays on the server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TurnstileSettings {
    pub enabled: bool,
    pub site_key: String,
    pub secret_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TurnstileView {
    pub enabled: bool,
    pub site_key: String,
    pub secret_set: bool,
}

impl From<TurnstileSettings> for TurnstileView {
    fn from(s: TurnstileSettings) -> Self {
        Self {
            enabled: s.enabled,
            site_key: s.site_key,
            secret_set: !s.secret_key.is_empty(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct TurnstileReq {
    pub enabled: bool,
    #[serde(default)]
    pub site_key: String,
    /// Empty keeps the stored one.
    #[serde(default)]
    pub secret_key: String,
    /// A token solved with these keys; needed to turn the check on or change its keys.
    #[serde(default)]
    pub token: String,
}
