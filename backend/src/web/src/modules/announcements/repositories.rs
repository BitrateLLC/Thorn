use super::contracts::{Audience, Display, SaveAnnouncementReq};
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use thorn_data::{Database, SqlRow, SqlValue};

#[derive(Debug, Clone)]
pub struct AnnouncementEntity {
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

#[derive(Clone)]
pub struct AnnouncementRepository {
    conn: Database,
}

const COLUMNS: &str = "id, title, body, title_en, body_en, audience, display, enabled,
    published_at, updated_at";

fn audience_code(audience: Audience) -> &'static str {
    match audience {
        Audience::All => "all",
        Audience::Users => "users",
    }
}

fn display_code(display: Display) -> &'static str {
    match display {
        Display::Popup => "popup",
        Display::Banner => "banner",
        Display::List => "list",
    }
}

fn row_to_announcement(r: SqlRow) -> Result<AnnouncementEntity, String> {
    Ok(AnnouncementEntity {
        id: r.get_i64(0)?,
        title: r.get_string(1)?,
        body: r.get_string(2)?,
        title_en: r.get_string(3)?,
        body_en: r.get_string(4)?,
        audience: match r.get_string(5)?.as_str() {
            "all" => Audience::All,
            _ => Audience::Users,
        },
        display: match r.get_string(6)?.as_str() {
            "popup" => Display::Popup,
            "banner" => Display::Banner,
            _ => Display::List,
        },
        enabled: r.get_i64(7)? != 0,
        published_at: r.get_opt_i64(8)?,
        updated_at: r.get_i64(9)?,
    })
}

impl AnnouncementRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    /// Newest first.
    pub fn list(&self) -> AppResult<Vec<AnnouncementEntity>> {
        self.conn
            .query(
                &format!("SELECT {COLUMNS} FROM announcements ORDER BY id DESC"),
                &[],
            )
            .and_then(|rows| rows.into_iter().map(row_to_announcement).collect())
            .map_err(AppError::internal)
    }

    pub fn get(&self, id: i64) -> AppResult<Option<AnnouncementEntity>> {
        self.conn
            .query_one(
                &format!("SELECT {COLUMNS} FROM announcements WHERE id = ?1"),
                &[SqlValue::from(id)],
            )
            .and_then(|row| row.map(row_to_announcement).transpose())
            .map_err(AppError::internal)
    }

    pub fn create(&self, req: &SaveAnnouncementReq, published_at: Option<i64>) -> AppResult<i64> {
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO announcements (title, body, title_en, body_en, audience, display,
                                            enabled, published_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
                &[
                    SqlValue::from(req.title.as_str()),
                    SqlValue::from(req.body.as_str()),
                    SqlValue::from(req.title_en.as_str()),
                    SqlValue::from(req.body_en.as_str()),
                    SqlValue::from(audience_code(req.audience)),
                    SqlValue::from(display_code(req.display)),
                    SqlValue::from(req.enabled),
                    SqlValue::from(published_at),
                    SqlValue::from(Utc::now().timestamp()),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(id)
    }

    pub fn update(
        &self,
        id: i64,
        req: &SaveAnnouncementReq,
        published_at: Option<i64>,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE announcements
                 SET title = ?1, body = ?2, title_en = ?3, body_en = ?4, audience = ?5,
                     display = ?6, enabled = ?7, published_at = ?8, updated_at = ?9
                 WHERE id = ?10",
                &[
                    SqlValue::from(req.title.as_str()),
                    SqlValue::from(req.body.as_str()),
                    SqlValue::from(req.title_en.as_str()),
                    SqlValue::from(req.body_en.as_str()),
                    SqlValue::from(audience_code(req.audience)),
                    SqlValue::from(display_code(req.display)),
                    SqlValue::from(req.enabled),
                    SqlValue::from(published_at),
                    SqlValue::from(Utc::now().timestamp()),
                    SqlValue::from(id),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> AppResult<bool> {
        let (changed, _) = self
            .conn
            .execute(
                "DELETE FROM announcements WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        Ok(changed > 0)
    }
}
