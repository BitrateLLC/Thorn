use crate::AppState;
use crate::shared::errors::AppResult;
use serde_json::{Value, json};
use thorn_data::SqliteConnection;

pub fn get_migrations(state: &AppState) -> AppResult<Value> {
    let migrations = state.logs.applied_migrations()?;
    let sqlite_version = SqliteConnection::sqlite_version().unwrap_or_else(|_| "unknown".into());
    Ok(json!({
        "sqlite_version": sqlite_version,
        "migrations": migrations,
    }))
}
