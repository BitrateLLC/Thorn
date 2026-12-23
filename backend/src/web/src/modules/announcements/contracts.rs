use super::repositories::AnnouncementEntity;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
    /// Everyone, visitors of the home page included
    All,
    /// Signed-in portal users
    Users,
}

/// How an announcement reaches people who have not read it. Each is in the list as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Display {
    Popup,
    Banner,
    List,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnnouncementView {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub title_en: String,
    pub body_en: String,
    pub audience: Audience,
    pub display: Display,
    pub enabled: bool,
    pub published_at: Option<i64>,
    pub updated_at: i64,
}

impl From<AnnouncementEntity> for AnnouncementView {
    fn from(a: AnnouncementEntity) -> Self {
        Self {
            id: a.id,
            title: a.title,
            body: a.body,
            title_en: a.title_en,
            body_en: a.body_en,
            audience: a.audience,
            display: a.display,
            enabled: a.enabled,
            published_at: a.published_at,
            updated_at: a.updated_at,
        }
    }
}

/// What readers get. A new `published_at` makes it unread again.
#[derive(Debug, Clone, Serialize)]
pub struct PublishedAnnouncementView {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub title_en: String,
    pub body_en: String,
    pub display: Display,
    pub published_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveAnnouncementReq {
    pub title: String,
    pub body: String,
    /// Empty means the English interface shows `title`; same for `body_en`.
    #[serde(default)]
    pub title_en: String,
    #[serde(default)]
    pub body_en: String,
    pub audience: Audience,
    pub display: Display,
    pub enabled: bool,
    /// On an update, show it again to people who have read it.
    #[serde(default)]
    pub republish: bool,
}
