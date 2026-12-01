use crate::AppState;
use crate::shared::errors::{AppError, AppResult};

pub fn delete_permission(state: &AppState, id: i64) -> AppResult<()> {
    let existing = state
        .iam
        .get_permission(id)?
        .ok_or_else(|| AppError::not_found(format!("permission #{id} not found")))?;
    if existing.is_system {
        return Err(AppError::bad_request("系统内置权限不可删除"));
    }
    state.iam.delete_permission(id)
}
