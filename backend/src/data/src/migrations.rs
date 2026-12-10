//! Embedded transactional SQLite migration runner with SHA-256 checksum verification.

use crate::db::{SqlValue, SqliteConnection};
use chrono::Utc;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppliedMigration {
    pub version: i64,
    pub name: String,
    pub checksum: String,
    pub applied_at: i64,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_create_machines",
        sql: include_str!("../../../migrations/0001_create_machines.sql"),
    },
    Migration {
        version: 2,
        name: "0002_create_nodes",
        sql: include_str!("../../../migrations/0002_create_nodes.sql"),
    },
    Migration {
        version: 3,
        name: "0003_create_sync_logs",
        sql: include_str!("../../../migrations/0003_create_sync_logs.sql"),
    },
    Migration {
        version: 4,
        name: "0004_machine_telemetry_and_metadata",
        sql: include_str!("../../../migrations/0004_machine_telemetry_and_metadata.sql"),
    },
    Migration {
        version: 5,
        name: "0005_pbac_users_and_groups",
        sql: include_str!("../../../migrations/0005_pbac_users_and_groups.sql"),
    },
    Migration {
        version: 6,
        name: "0006_accounting_and_dedup",
        sql: include_str!("../../../migrations/0006_accounting_and_dedup.sql"),
    },
    Migration {
        version: 7,
        name: "0007_subscriptions_and_endpoints",
        sql: include_str!("../../../migrations/0007_subscriptions_and_endpoints.sql"),
    },
    Migration {
        version: 8,
        name: "0008_agent_sync_errors",
        sql: include_str!("../../../migrations/0008_agent_sync_errors.sql"),
    },
    Migration {
        version: 9,
        name: "0009_traffic_daily",
        sql: include_str!("../../../migrations/0009_traffic_daily.sql"),
    },
];

fn checksum_hex(sql: &str) -> String {
    let normalized = sql.replace("\r\n", "\n");
    let digest = Sha256::digest(normalized.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn run_migrations(conn: &SqliteConnection) -> Result<Vec<AppliedMigration>, String> {
    conn.exec_batch(
        "CREATE TABLE IF NOT EXISTS _schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            checksum TEXT NOT NULL,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let existing_rows = conn.query(
        "SELECT version, name, checksum, applied_at FROM _schema_migrations ORDER BY version ASC",
        &[],
    )?;
    let mut applied_map: HashMap<i64, AppliedMigration> = HashMap::new();
    for row in existing_rows {
        let m = AppliedMigration {
            version: row.get_i64(0)?,
            name: row.get_string(1)?,
            checksum: row.get_string(2)?,
            applied_at: row.get_i64(3)?,
        };
        applied_map.insert(m.version, m);
    }

    for migration in MIGRATIONS {
        let expected_checksum = checksum_hex(migration.sql);
        if let Some(existing) = applied_map.get(&migration.version) {
            if existing.checksum != expected_checksum {
                return Err(format!(
                    "migration {} ({}) checksum mismatch: db={} code={}",
                    migration.version, migration.name, existing.checksum, expected_checksum
                ));
            }
            continue;
        }

        let now = Utc::now().timestamp();
        conn.transaction(|tx| {
            tx.exec_batch(migration.sql)?;
            tx.execute(
                "INSERT INTO _schema_migrations (version, name, checksum, applied_at) VALUES (?1, ?2, ?3, ?4)",
                &[
                    SqlValue::from(migration.version),
                    SqlValue::from(migration.name),
                    SqlValue::from(expected_checksum.clone()),
                    SqlValue::from(now),
                ],
            )?;
            Ok(())
        })?;
        tracing::info!(
            version = migration.version,
            name = migration.name,
            "applied database migration"
        );
    }

    list_applied_migrations(conn)
}

pub fn list_applied_migrations(conn: &SqliteConnection) -> Result<Vec<AppliedMigration>, String> {
    let rows = conn.query(
        "SELECT version, name, checksum, applied_at FROM _schema_migrations ORDER BY version ASC",
        &[],
    )?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(AppliedMigration {
            version: row.get_i64(0)?,
            name: row.get_string(1)?,
            checksum: row.get_string(2)?,
            applied_at: row.get_i64(3)?,
        });
    }
    Ok(out)
}
