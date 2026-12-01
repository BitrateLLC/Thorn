use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use thorn_data::entities::SyncLogEntity;
use thorn_data::{AppliedMigration, SqlValue, SqliteConnection, list_applied_migrations};

#[derive(Clone)]
pub struct SyncLogRepository {
    conn: SqliteConnection,
    write_failures: Arc<AtomicU64>,
}

impl SyncLogRepository {
    pub fn new(conn: SqliteConnection) -> Self {
        Self {
            conn,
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
