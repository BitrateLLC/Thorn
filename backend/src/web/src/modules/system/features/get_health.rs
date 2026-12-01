use crate::AppState;
use crate::shared::errors::AppResult;
use crate::shared::rose_protocol::{SUPPORTED_PROTOCOLS, SUPPORTED_TRANSPORTS};
use serde_json::{Value, json};
use thorn_data::SqliteConnection;

pub fn get_health(state: &AppState) -> AppResult<Value> {
    let migrations = state.logs.applied_migrations()?;
    let sqlite_version = SqliteConnection::sqlite_version().unwrap_or_else(|_| "unknown".into());
    Ok(json!({
        "status": "ok",
        "panel": "thorn",
        "version": env!("CARGO_PKG_VERSION"),
        "embedded_frontend": crate::shared::embedded_frontend::IS_EMBEDDED,
        "sqlite_version": sqlite_version,
        "migrations_applied": migrations.len(),
        "supported_protocols": SUPPORTED_PROTOCOLS,
        "supported_transports": SUPPORTED_TRANSPORTS,
    }))
}
