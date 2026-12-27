use super::contracts::NotificationSettings;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use thorn_data::{Database, SqlValue};

const NOTIFICATIONS_KEY: &str = "notifications";
/// Also the kind of the mail in the mail log.
pub const EXPIRY_REMINDER: &str = "expiry";
const RETRY_AFTER_SECS: i64 = 6 * 3600;

/// A subscription that is about to expire and whose owner has an email address.
#[derive(Debug, Clone)]
pub struct ExpiringSubscription {
    pub user_id: i64,
    pub subscription_id: i64,
    pub expires_at: i64,
    pub email: String,
    pub display_name: String,
    pub plan_name: Option<String>,
}

#[derive(Clone)]
pub struct NotifyRepository {
    conn: Database,
}

impl NotifyRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    pub fn load(&self) -> AppResult<NotificationSettings> {
        let row = self
            .conn
            .query_one(
                "SELECT value FROM system_settings WHERE key = ?1",
                &[SqlValue::from(NOTIFICATIONS_KEY)],
            )
            .map_err(AppError::internal)?;
        let Some(row) = row else {
            return Ok(NotificationSettings::default());
        };
        let raw = row.get_string(0).map_err(AppError::internal)?;
        serde_json::from_str(&raw).map_err(|e| {
            AppError::internal(format!("stored notification settings are invalid: {e}"))
        })
    }

    pub fn save(&self, settings: &NotificationSettings) -> AppResult<()> {
        let raw = serde_json::to_string(settings).map_err(|e| AppError::internal(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO system_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                &[
                    SqlValue::from(NOTIFICATIONS_KEY),
                    SqlValue::from(raw),
                    SqlValue::from(Utc::now().timestamp()),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    /// Active subscriptions ending within `(now, until]` that have not had this
    /// reminder for their current end date yet. One that could not be mailed waits a few hours,
    /// so it neither fills the log nor holds up the others.
    pub fn expiring_without_reminder(
        &self,
        now: i64,
        until: i64,
        limit: usize,
    ) -> AppResult<Vec<ExpiringSubscription>> {
        let rows = self
            .conn
            .query(
                "SELECT s.id, s.expires_at, u.email, u.display_name, p.name, u.id
                 FROM user_subscriptions s
                 JOIN users u ON u.id = s.user_id
                 LEFT JOIN sub_plans p ON p.id = s.plan_id
                 WHERE s.status = 'active'
                   AND s.expires_at IS NOT NULL AND s.expires_at > ?1 AND s.expires_at <= ?2
                   AND u.enabled = 1 AND TRIM(u.email) <> ''
                   AND NOT EXISTS (
                       SELECT 1 FROM subscription_reminders r
                       WHERE r.subscription_id = s.id AND r.kind = ?3 AND r.expires_at = s.expires_at
                   )
                   AND NOT EXISTS (
                       SELECT 1 FROM mail_log m
                       WHERE m.user_id = u.id AND m.kind = ?3 AND m.status = 'failed'
                         AND m.created_at > ?5
                   )
                 ORDER BY s.expires_at ASC
                 LIMIT ?4",
                &[
                    SqlValue::from(now),
                    SqlValue::from(until),
                    SqlValue::from(EXPIRY_REMINDER),
                    SqlValue::from(limit as i64),
                    SqlValue::from(now - RETRY_AFTER_SECS),
                ],
            )
            .map_err(AppError::internal)?;
        rows.iter()
            .map(|r| {
                Ok(ExpiringSubscription {
                    subscription_id: r.get_i64(0)?,
                    expires_at: r.get_i64(1)?,
                    email: r.get_string(2)?,
                    display_name: r.get_string(3)?,
                    plan_name: r.get_opt_string(4)?,
                    user_id: r.get_i64(5)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()
            .map_err(AppError::internal)
    }

    pub fn mark_reminded(
        &self,
        subscription_id: i64,
        kind: &str,
        expires_at: i64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO subscription_reminders (subscription_id, kind, expires_at, sent_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT DO NOTHING",
                &[
                    SqlValue::from(subscription_id),
                    SqlValue::from(kind),
                    SqlValue::from(expires_at),
                    SqlValue::from(Utc::now().timestamp()),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }
}
