use super::contracts::PaymentSettings;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use thorn_data::{SqlValue, SqliteConnection};

const PAYMENTS_KEY: &str = "payments";

/// 支付设置存在 `system_settings` 表里的一条 JSON。
#[derive(Clone)]
pub struct PaymentRepository {
    conn: SqliteConnection,
}

impl PaymentRepository {
    pub fn new(conn: SqliteConnection) -> Self {
        Self { conn }
    }

    pub fn load(&self) -> AppResult<PaymentSettings> {
        let row = self
            .conn
            .query_one(
                "SELECT value FROM system_settings WHERE key = ?1",
                &[SqlValue::from(PAYMENTS_KEY)],
            )
            .map_err(AppError::internal)?;
        let Some(row) = row else {
            return Ok(PaymentSettings::default());
        };
        let raw = row.get_string(0).map_err(AppError::internal)?;
        serde_json::from_str(&raw)
            .map_err(|e| AppError::internal(format!("stored payment settings are invalid: {e}")))
    }

    pub fn save(&self, settings: &PaymentSettings) -> AppResult<()> {
        let raw = serde_json::to_string(settings).map_err(|e| AppError::internal(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO system_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                &[
                    SqlValue::from(PAYMENTS_KEY),
                    SqlValue::from(raw),
                    SqlValue::from(Utc::now().timestamp()),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }
}
