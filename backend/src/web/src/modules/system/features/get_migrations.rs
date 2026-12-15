use crate::AppState;
use crate::shared::errors::AppResult;
use serde_json::{Value, json};

pub fn get_migrations(state: &AppState) -> AppResult<Value> {
    let migrations = state.logs.applied_migrations()?;
    let database = state.db.version().unwrap_or_else(|_| "unknown".into());
    Ok(json!({
        "database": database,
        "migrations": migrations,
    }))
}
