use super::contracts::SaveFaqReq;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use thorn_data::{Database, SqlRow, SqlValue};

#[derive(Debug, Clone)]
pub struct FaqEntity {
    pub id: i64,
    pub question: String,
    pub answer: String,
    pub question_en: String,
    pub answer_en: String,
    pub enabled: bool,
    pub updated_at: i64,
}

#[derive(Clone)]
pub struct FaqRepository {
    conn: Database,
}

const COLUMNS: &str = "id, question, answer, question_en, answer_en, enabled, updated_at";

fn row_to_faq(r: SqlRow) -> Result<FaqEntity, String> {
    Ok(FaqEntity {
        id: r.get_i64(0)?,
        question: r.get_string(1)?,
        answer: r.get_string(2)?,
        question_en: r.get_string(3)?,
        answer_en: r.get_string(4)?,
        enabled: r.get_i64(5)? != 0,
        updated_at: r.get_i64(6)?,
    })
}

impl FaqRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    /// In display order.
    pub fn list(&self) -> AppResult<Vec<FaqEntity>> {
        self.conn
            .query(
                &format!("SELECT {COLUMNS} FROM faqs ORDER BY sort_order ASC, id ASC"),
                &[],
            )
            .and_then(|rows| rows.into_iter().map(row_to_faq).collect())
            .map_err(AppError::internal)
    }

    pub fn get(&self, id: i64) -> AppResult<Option<FaqEntity>> {
        self.conn
            .query_one(
                &format!("SELECT {COLUMNS} FROM faqs WHERE id = ?1"),
                &[SqlValue::from(id)],
            )
            .and_then(|row| row.map(row_to_faq).transpose())
            .map_err(AppError::internal)
    }

    pub fn create(&self, req: &SaveFaqReq) -> AppResult<i64> {
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO faqs (question, answer, question_en, answer_en, enabled,
                                   sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5,
                         (SELECT COALESCE(MAX(sort_order), 0) + 1 FROM faqs), ?6, ?6)",
                &[
                    SqlValue::from(req.question.as_str()),
                    SqlValue::from(req.answer.as_str()),
                    SqlValue::from(req.question_en.as_str()),
                    SqlValue::from(req.answer_en.as_str()),
                    SqlValue::from(req.enabled),
                    SqlValue::from(Utc::now().timestamp()),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(id)
    }

    pub fn update(&self, id: i64, req: &SaveFaqReq) -> AppResult<bool> {
        let (changed, _) = self
            .conn
            .execute(
                "UPDATE faqs SET question = ?1, answer = ?2, question_en = ?3, answer_en = ?4,
                                 enabled = ?5, updated_at = ?6
                 WHERE id = ?7",
                &[
                    SqlValue::from(req.question.as_str()),
                    SqlValue::from(req.answer.as_str()),
                    SqlValue::from(req.question_en.as_str()),
                    SqlValue::from(req.answer_en.as_str()),
                    SqlValue::from(req.enabled),
                    SqlValue::from(Utc::now().timestamp()),
                    SqlValue::from(id),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(changed > 0)
    }

    pub fn reorder(&self, ids: &[i64]) -> AppResult<()> {
        self.conn
            .transaction(|tx| {
                for (i, id) in ids.iter().enumerate() {
                    tx.execute(
                        "UPDATE faqs SET sort_order = ?1 WHERE id = ?2",
                        &[SqlValue::from(i as i64 + 1), SqlValue::from(*id)],
                    )?;
                }
                Ok(())
            })
            .map_err(AppError::internal)
    }

    pub fn delete(&self, id: i64) -> AppResult<bool> {
        let (changed, _) = self
            .conn
            .execute("DELETE FROM faqs WHERE id = ?1", &[SqlValue::from(id)])
            .map_err(AppError::internal)?;
        Ok(changed > 0)
    }
}
