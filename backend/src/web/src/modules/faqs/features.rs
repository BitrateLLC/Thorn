use super::contracts::{FaqView, PublicFaqView, ReorderFaqsReq, SaveFaqReq};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::text::{optional_text, required_text};

const QUESTION_MAX: usize = 200;
const ANSWER_MAX: usize = 5000;

fn clean(req: SaveFaqReq) -> AppResult<SaveFaqReq> {
    Ok(SaveFaqReq {
        question: required_text(&req.question, "问题", QUESTION_MAX)?,
        answer: required_text(&req.answer, "回答", ANSWER_MAX)?,
        question_en: optional_text(&req.question_en, "英文问题", QUESTION_MAX)?,
        answer_en: optional_text(&req.answer_en, "英文回答", ANSWER_MAX)?,
        enabled: req.enabled,
    })
}

fn load(state: &AppState, id: i64) -> AppResult<FaqView> {
    state
        .faqs
        .get(id)?
        .map(Into::into)
        .ok_or_else(|| AppError::not_found("问题不存在"))
}

pub fn list(state: &AppState) -> AppResult<Vec<FaqView>> {
    Ok(state.faqs.list()?.into_iter().map(Into::into).collect())
}

pub fn list_public(state: &AppState) -> AppResult<Vec<PublicFaqView>> {
    let faqs = state.faqs.list()?;
    Ok(faqs
        .into_iter()
        .filter(|f| f.enabled)
        .map(Into::into)
        .collect())
}

/// Adds a question after the others.
pub fn create(state: &AppState, req: SaveFaqReq) -> AppResult<FaqView> {
    let id = state.faqs.create(&clean(req)?)?;
    tracing::info!(event = "faq.created", faq_id = id, "question created");
    load(state, id)
}

pub fn update(state: &AppState, id: i64, req: SaveFaqReq) -> AppResult<FaqView> {
    if !state.faqs.update(id, &clean(req)?)? {
        return Err(AppError::not_found("问题不存在"));
    }
    tracing::info!(event = "faq.updated", faq_id = id, "question updated");
    load(state, id)
}

pub fn reorder(state: &AppState, req: ReorderFaqsReq) -> AppResult<Vec<FaqView>> {
    let mut current: Vec<i64> = state.faqs.list()?.into_iter().map(|f| f.id).collect();
    let mut wanted = req.ids.clone();
    current.sort_unstable();
    wanted.sort_unstable();
    if current != wanted {
        return Err(AppError::conflict("问题列表已变化，请刷新后重试"));
    }
    state.faqs.reorder(&req.ids)?;
    list(state)
}

pub fn delete(state: &AppState, id: i64) -> AppResult<()> {
    if !state.faqs.delete(id)? {
        return Err(AppError::not_found("问题不存在"));
    }
    tracing::info!(event = "faq.deleted", faq_id = id, "question deleted");
    Ok(())
}
