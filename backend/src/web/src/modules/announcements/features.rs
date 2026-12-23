use super::contracts::{
    AnnouncementView, Audience, PublishedAnnouncementView, SaveAnnouncementReq,
};
use super::repositories::AnnouncementEntity;
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::text::{optional_text, required_text};
use chrono::Utc;

const TITLE_MAX: usize = 100;
const BODY_MAX: usize = 5000;
/// Readers get this many, newest first.
const PUBLISHED_MAX: usize = 20;

fn clean(req: SaveAnnouncementReq) -> AppResult<SaveAnnouncementReq> {
    Ok(SaveAnnouncementReq {
        title: required_text(&req.title, "标题", TITLE_MAX)?,
        body: required_text(&req.body, "内容", BODY_MAX)?,
        title_en: optional_text(&req.title_en, "英文标题", TITLE_MAX)?,
        body_en: optional_text(&req.body_en, "英文内容", BODY_MAX)?,
        ..req
    })
}

fn load(state: &AppState, id: i64) -> AppResult<AnnouncementEntity> {
    state
        .announcements
        .get(id)?
        .ok_or_else(|| AppError::not_found("公告不存在"))
}

pub fn list(state: &AppState) -> AppResult<Vec<AnnouncementView>> {
    let all = state.announcements.list()?;
    Ok(all.into_iter().map(Into::into).collect())
}

/// What `reader` may see: visitors only what is meant for everyone, portal users both.
pub fn list_published(
    state: &AppState,
    reader: Audience,
) -> AppResult<Vec<PublishedAnnouncementView>> {
    let mut published: Vec<PublishedAnnouncementView> = state
        .announcements
        .list()?
        .into_iter()
        .filter(|a| a.enabled && (reader == Audience::Users || a.audience == Audience::All))
        .filter_map(|a| {
            Some(PublishedAnnouncementView {
                published_at: a.published_at?,
                id: a.id,
                title: a.title,
                body: a.body,
                title_en: a.title_en,
                body_en: a.body_en,
                display: a.display,
            })
        })
        .collect();
    published.sort_by_key(|a| std::cmp::Reverse((a.published_at, a.id)));
    published.truncate(PUBLISHED_MAX);
    Ok(published)
}

pub fn create(state: &AppState, req: SaveAnnouncementReq) -> AppResult<AnnouncementView> {
    let req = clean(req)?;
    let published_at = req.enabled.then(|| Utc::now().timestamp());
    let id = state.announcements.create(&req, published_at)?;
    tracing::info!(
        event = "announcement.created",
        announcement_id = id,
        published = req.enabled,
        "announcement created"
    );
    Ok(load(state, id)?.into())
}

/// Turning it on, or `republish`, makes it unread for everyone. Other edits do not.
pub fn update(state: &AppState, id: i64, req: SaveAnnouncementReq) -> AppResult<AnnouncementView> {
    let req = clean(req)?;
    let before = load(state, id)?;
    let published_at = if req.enabled && (!before.enabled || req.republish) {
        Some(Utc::now().timestamp())
    } else {
        before.published_at
    };
    state.announcements.update(id, &req, published_at)?;
    tracing::info!(
        event = "announcement.updated",
        announcement_id = id,
        published = req.enabled,
        "announcement updated"
    );
    Ok(load(state, id)?.into())
}

pub fn delete(state: &AppState, id: i64) -> AppResult<()> {
    if !state.announcements.delete(id)? {
        return Err(AppError::not_found("公告不存在"));
    }
    tracing::info!(
        event = "announcement.deleted",
        announcement_id = id,
        "announcement deleted"
    );
    Ok(())
}
