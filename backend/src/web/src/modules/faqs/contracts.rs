use super::repositories::FaqEntity;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct FaqView {
    pub id: i64,
    pub question: String,
    pub answer: String,
    pub question_en: String,
    pub answer_en: String,
    pub enabled: bool,
    pub updated_at: i64,
}

impl From<FaqEntity> for FaqView {
    fn from(f: FaqEntity) -> Self {
        Self {
            id: f.id,
            question: f.question,
            answer: f.answer,
            question_en: f.question_en,
            answer_en: f.answer_en,
            enabled: f.enabled,
            updated_at: f.updated_at,
        }
    }
}

/// What the home page gets.
#[derive(Debug, Clone, Serialize)]
pub struct PublicFaqView {
    pub id: i64,
    pub question: String,
    pub answer: String,
    pub question_en: String,
    pub answer_en: String,
}

impl From<FaqEntity> for PublicFaqView {
    fn from(f: FaqEntity) -> Self {
        Self {
            id: f.id,
            question: f.question,
            answer: f.answer,
            question_en: f.question_en,
            answer_en: f.answer_en,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveFaqReq {
    pub question: String,
    pub answer: String,
    /// Empty means the English page shows `question`; same for `answer_en`.
    #[serde(default)]
    pub question_en: String,
    #[serde(default)]
    pub answer_en: String,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct ReorderFaqsReq {
    /// Every question's id, in the new order
    pub ids: Vec<i64>,
}
