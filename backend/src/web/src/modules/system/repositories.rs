use super::contracts::SiteSettings;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::live::{Live, Topic};
use chrono::Utc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use thorn_data::entities::SyncLogEntity;
use thorn_data::{AppliedMigration, Database, SqlValue, list_applied_migrations};

#[derive(Clone)]
pub struct SyncLogRepository {
    conn: Database,
    live: Live,
    write_failures: Arc<AtomicU64>,
}

impl SyncLogRepository {
    pub fn new(conn: Database, live: Live) -> Self {
        Self {
            conn,
            live,
            write_failures: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn write_failures(&self) -> u64 {
        self.write_failures.load(Ordering::Relaxed)
    }

    pub fn applied_migrations(&self) -> AppResult<Vec<AppliedMigration>> {
        list_applied_migrations(&self.conn).map_err(AppError::internal)
    }

    pub fn append(
        &self,
        machine_id: &str,
        event_type: &str,
        revision: Option<u64>,
        detail: impl Into<String>,
    ) {
        let now = Utc::now().timestamp();
        if let Err(err) = self.conn.execute(
            "INSERT INTO sync_logs (machine_id, event_type, revision, detail, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            &[
                SqlValue::from(machine_id),
                SqlValue::from(event_type),
                SqlValue::from(revision),
                SqlValue::from(detail.into()),
                SqlValue::from(now),
            ],
        ) {
            let failures = self.write_failures.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::warn!(
                event = "audit.write_failed",
                machine_id = %machine_id,
                event_type = %event_type,
                failures,
                error = %err,
                "failed to persist sync_log entry"
            );
        }
        self.live.changed(Topic::Logs);
    }

    pub fn list(&self, machine_id: Option<&str>, limit: usize) -> AppResult<Vec<SyncLogEntity>> {
        let clamped = limit.clamp(1, 200) as i64;
        let rows = match machine_id {
            Some(mid) => self.conn.query(
                "SELECT id, machine_id, event_type, revision, detail, created_at
                 FROM sync_logs
                 WHERE machine_id = ?1
                 ORDER BY id DESC
                 LIMIT ?2",
                &[SqlValue::from(mid), SqlValue::from(clamped)],
            ),
            None => self.conn.query(
                "SELECT id, machine_id, event_type, revision, detail, created_at
                 FROM sync_logs
                 ORDER BY id DESC
                 LIMIT ?1",
                &[SqlValue::from(clamped)],
            ),
        }
        .map_err(AppError::internal)?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(SyncLogEntity {
                id: r.get_i64(0).map_err(AppError::internal)?,
                machine_id: r.get_string(1).map_err(AppError::internal)?,
                event_type: r.get_string(2).map_err(AppError::internal)?,
                revision: r
                    .get_opt_i64(3)
                    .map_err(AppError::internal)?
                    .map(|v| v as u64),
                detail: r.get_string(4).map_err(AppError::internal)?,
                created_at: r.get_i64(5).map_err(AppError::internal)?,
            });
        }
        Ok(out)
    }
}

const SITE_KEY: &str = "site";

/// Site settings, kept as one JSON row in `system_settings`.
#[derive(Clone)]
pub struct SiteSettingsRepository {
    conn: Database,
}

impl SiteSettingsRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    pub fn load(&self) -> AppResult<SiteSettings> {
        let row = self
            .conn
            .query_one(
                "SELECT value FROM system_settings WHERE key = ?1",
                &[SqlValue::from(SITE_KEY)],
            )
            .map_err(AppError::internal)?;
        let Some(row) = row else {
            return Ok(SiteSettings::default());
        };
        let raw = row.get_string(0).map_err(AppError::internal)?;
        serde_json::from_str(&raw)
            .map_err(|e| AppError::internal(format!("stored site settings are invalid: {e}")))
    }

    pub fn save(&self, settings: &SiteSettings) -> AppResult<()> {
        let raw = serde_json::to_string(settings).map_err(|e| AppError::internal(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO system_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                &[
                    SqlValue::from(SITE_KEY),
                    SqlValue::from(raw),
                    SqlValue::from(Utc::now().timestamp()),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }
}

/// Read-only aggregate queries behind the admin dashboard.
#[derive(Clone)]
pub struct DashboardRepository {
    conn: Database,
}

impl DashboardRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    fn scalar(&self, sql: &str, params: &[SqlValue]) -> AppResult<i64> {
        let row = self
            .conn
            .query_one(sql, params)
            .map_err(AppError::internal)?;
        Ok(row.and_then(|r| r.get_i64(0).ok()).unwrap_or(0))
    }

    /// `(paid_at, amount_cents)` of all money that came in at or after `since`.
    pub fn paid_orders_since(&self, since: i64) -> AppResult<Vec<(i64, i64)>> {
        self.conn
            .query(
                // What is paid from a balance came in with the top-up, and what is refunded to
                // one has not left. A subscription order is only ever refunded that way.
                "SELECT paid_at, amount_cents FROM sub_orders
                 WHERE status IN ('paid', 'refunded') AND payment_provider <> 'balance'
                   AND paid_at >= ?1
                 UNION ALL
                 SELECT paid_at, amount_cents FROM idc.orders
                 WHERE (status = 'paid' OR (status = 'refunded' AND refunded_to_balance = 1))
                   AND provider <> 'balance' AND paid_at >= ?1
                 UNION ALL
                 SELECT paid_at, amount_cents FROM topups WHERE status = 'paid' AND paid_at >= ?1",
                &[SqlValue::from(since)],
            )
            .map_err(AppError::internal)?
            .into_iter()
            .map(|r| {
                Ok((
                    r.get_i64(0).map_err(AppError::internal)?,
                    r.get_i64(1).map_err(AppError::internal)?,
                ))
            })
            .collect()
    }

    /// Creation times of customer accounts (not in an admin group) created at or after `since`.
    pub fn customer_created_since(&self, since: i64) -> AppResult<Vec<i64>> {
        self.conn
            .query(
                "SELECT u.created_at FROM users u
                 JOIN permission_groups g ON g.id = u.group_id
                 WHERE g.is_admin = 0 AND u.created_at >= ?1",
                &[SqlValue::from(since)],
            )
            .map_err(AppError::internal)?
            .into_iter()
            .map(|r| r.get_i64(0).map_err(AppError::internal))
            .collect()
    }

    pub fn count_customers(&self) -> AppResult<u64> {
        Ok(self.scalar(
            "SELECT COUNT(*) FROM users u
             JOIN permission_groups g ON g.id = u.group_id
             WHERE g.is_admin = 0",
            &[],
        )? as u64)
    }

    /// Subscriptions that are active and not past their expiry at `now`.
    pub fn count_active_subscriptions(&self, now: i64) -> AppResult<u64> {
        Ok(self.scalar(
            "SELECT COUNT(*) FROM user_subscriptions
             WHERE status = 'active' AND (expires_at IS NULL OR expires_at > ?1)",
            &[SqlValue::from(now)],
        )? as u64)
    }

    /// Total `(up, down)` bytes recorded for local days `from..=to` (YYYY-MM-DD).
    pub fn traffic_between(&self, from: &str, to: &str) -> AppResult<(u64, u64)> {
        let row = self
            .conn
            .query_one(
                "SELECT COALESCE(SUM(up), 0), COALESCE(SUM(down), 0) FROM traffic_daily
                 WHERE day >= ?1 AND day <= ?2",
                &[SqlValue::from(from), SqlValue::from(to)],
            )
            .map_err(AppError::internal)?;
        Ok(row
            .map(|r| {
                (
                    r.get_i64(0).unwrap_or(0).max(0) as u64,
                    r.get_i64(1).unwrap_or(0).max(0) as u64,
                )
            })
            .unwrap_or((0, 0)))
    }
}
