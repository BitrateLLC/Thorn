//! One-off copy of a SQLite panel database into PostgreSQL, behind
//! `thorn-panel import-sqlite`.
//!
//! Both sides are first brought to the latest migration, so their tables and columns
//! match. The copy then runs in one PostgreSQL transaction (all or nothing) while a SQLite
//! transaction keeps the source still. Row ids are kept as they are, so every reference
//! between rows survives, and the id sequences continue after the largest copied id.

use crate::db::{Database, DbKind, SqlValue};
use crate::migrations::{is_up_to_date, run_migrations};
use std::collections::HashSet;

/// Every panel table, parents before children so foreign keys hold during the copy.
/// A migration that adds a table must add it here (a test checks this).
pub const TABLES: &[&str] = &[
    "machines",
    "nodes",
    "sync_logs",
    "permissions",
    "permission_groups",
    "permission_group_permissions",
    "users",
    "user_sessions",
    "user_access_tokens",
    "metrics_batches",
    "sub_plans",
    "user_subscriptions",
    "gift_batches",
    "gift_cards",
    "gift_holdings",
    "gift_redemptions",
    "sub_orders",
    "sub_templates",
    "traffic_daily",
    "system_settings",
    "subscription_reminders",
    "email_codes",
    "balances",
    "balance_entries",
    "topups",
    "tickets",
    "ticket_messages",
    "sub_endpoints",
    "user_identities",
    "user_passkeys",
    "user_totp",
    "faqs",
    "announcements",
    "mail_templates",
    "mail_campaigns",
    "mail_log",
    "mail_subscribers",
    "idc.clusters",
    "idc.ip_pools",
    "idc.images",
    "idc.products",
    "idc.instances",
    "idc.ips",
    "idc.jobs",
    "idc.orders",
    "idc.private_networks",
    "idc.api_keys",
    "idc.chores",
    "idc.traffic_meters",
];

/// Filled by the PostgreSQL migrations themselves; the source's own rows replace them.
const SEEDED: &[&str] = &[
    "permissions",
    "permission_groups",
    "permission_group_permissions",
    "faqs",
];

/// Upper bound on rows per INSERT; scaled down for wide tables to stay below PostgreSQL's
/// 65535-parameter wire limit.
const CHUNK: usize = 500;
const MAX_BIND_PARAMS: usize = 60_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedTable {
    pub table: &'static str,
    pub rows: u64,
}

/// Copies every panel table from `src` (SQLite) into `dst` (PostgreSQL).
///
/// `dst` must hold no panel data yet (a freshly created database, or one the panel has
/// only started on without anyone setting it up) unless `replace` is set, in which case
/// whatever it holds is wiped first.
pub fn copy_sqlite_to_postgres(
    src: &Database,
    dst: &Database,
    replace: bool,
) -> Result<Vec<CopiedTable>, String> {
    if src.kind() != DbKind::Sqlite || dst.kind() != DbKind::Postgres {
        return Err("the copy goes from a SQLite database into a PostgreSQL one".into());
    }

    // Preflight both databases read-only before running any migrations so a rejected copy
    // (wrong file, unknown tables, or non-empty target) leaves both databases untouched.
    let src_tables: Vec<String> = src
        .query(
            "SELECT name FROM main.sqlite_master
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            &[],
        )?
        .iter()
        .map(|r| r.get_string(0))
        .collect::<Result<_, _>>()?;
    if src_tables.is_empty() {
        return Err("the SQLite file does not look like a Thorn database (no tables found)".into());
    }
    let unknown: Vec<&str> = src_tables
        .iter()
        .map(String::as_str)
        .filter(|t| *t != "_schema_migrations" && !TABLES.contains(t))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "the SQLite database has tables this version does not know: {}",
            unknown.join(", ")
        ));
    }

    if !replace {
        let existing_dst: HashSet<String> = dst
            .query(
                "SELECT CASE WHEN n.nspname = 'idc' THEN 'idc.' || c.relname ELSE c.relname END
                 FROM pg_catalog.pg_class c
                 JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
                 WHERE c.relkind IN ('r', 'p')
                   AND (n.nspname = 'idc' OR pg_catalog.pg_table_is_visible(c.oid))",
                &[],
            )?
            .iter()
            .map(|r| r.get_string(0))
            .collect::<Result<_, _>>()?;
        let mut in_use = Vec::new();
        for table in TABLES.iter().filter(|t| !SEEDED.contains(t)) {
            if existing_dst.contains(*table) && count(dst, table)? > 0 {
                in_use.push(*table);
            }
        }
        if !in_use.is_empty() {
            return Err(format!(
                "the PostgreSQL database already holds panel data (in {}); \
                 copy into an empty database, or pass --replace to overwrite it",
                in_use.join(", ")
            ));
        }
    }

    if !is_up_to_date(src).map_err(|e| format!("SQLite source: {e}"))? {
        if src.is_readonly() {
            return Err(
                "the SQLite file is read-only and needs schema migrations; copy it to a writable path first"
                    .into(),
            );
        }
        run_migrations(src).map_err(|e| format!("SQLite source: {e}"))?;
    }
    run_migrations(dst).map_err(|e| format!("PostgreSQL target: {e}"))?;

    dst.transaction(|tx| {
        if !replace {
            let mut in_use = Vec::new();
            for table in TABLES.iter().filter(|t| !SEEDED.contains(t)) {
                if count_tx(tx, table)? > 0 {
                    in_use.push(*table);
                }
            }
            if !in_use.is_empty() {
                return Err(format!(
                    "the PostgreSQL database already holds panel data (in {}); \
                     copy into an empty database, or pass --replace to overwrite it",
                    in_use.join(", ")
                ));
            }
        }
        tx.exec_batch(&format!(
            "TRUNCATE {} RESTART IDENTITY CASCADE",
            TABLES.join(", ")
        ))?;
        let mut copied = Vec::with_capacity(TABLES.len());
        // Exclusive read snapshot on the source (BEGIN IMMEDIATE when writable, BEGIN when read-only).
        src.transaction(|stx| {
            for &table in TABLES {
                let (schema, name) = table.split_once('.').unwrap_or(("main", table));
                let columns: Vec<String> = stx
                    .query(
                        &format!(
                            "SELECT name FROM pragma_table_info('{name}', '{schema}') ORDER BY cid"
                        ),
                        &[],
                    )?
                    .iter()
                    .map(|r| r.get_string(0))
                    .collect::<Result<_, _>>()?;
                let mut target: Vec<String> = tx
                    .query(
                        &format!(
                            "SELECT attname FROM pg_catalog.pg_attribute
                             WHERE attrelid = '{table}'::regclass AND attnum > 0
                               AND NOT attisdropped"
                        ),
                        &[],
                    )?
                    .iter()
                    .map(|r| r.get_string(0))
                    .collect::<Result<_, _>>()?;
                let mut source = columns.clone();
                source.sort();
                target.sort();
                if source != target {
                    return Err(format!(
                        "table {table} differs between the databases: SQLite has [{}], PostgreSQL has [{}]",
                        source.join(", "),
                        target.join(", ")
                    ));
                }

                let column_list = columns
                    .iter()
                    .map(|c| format!("\"{c}\""))
                    .collect::<Vec<_>>()
                    .join(", ");
                let chunk = (MAX_BIND_PARAMS / columns.len().max(1)).clamp(1, CHUNK);
                let mut last_rowid: Option<i64> = None;
                let mut rows_copied = 0u64;
                loop {
                    let rows = match last_rowid {
                        None => stx.query(
                            &format!(
                                "SELECT rowid, {column_list} FROM {table}
                                 ORDER BY rowid LIMIT {chunk}"
                            ),
                            &[],
                        )?,
                        Some(prev) => stx.query(
                            &format!(
                                "SELECT rowid, {column_list} FROM {table}
                                 WHERE rowid > ?1 ORDER BY rowid LIMIT {chunk}"
                            ),
                            &[SqlValue::from(prev)],
                        )?,
                    };
                    let Some(last) = rows.last() else { break };
                    last_rowid = Some(last.get_i64(0)?);
                    let n = rows.len();

                    let mut params = Vec::with_capacity(n * columns.len());
                    let mut tuples = Vec::with_capacity(n);
                    for row in rows {
                        let start = params.len();
                        params.extend(row.into_values().into_iter().skip(1));
                        let marks: Vec<String> = (start + 1..=params.len())
                            .map(|i| format!("?{i}"))
                            .collect();
                        tuples.push(format!("({})", marks.join(", ")));
                    }
                    tx.execute_bulk(
                        &format!(
                            "INSERT INTO {table} ({column_list}) VALUES {}",
                            tuples.join(", ")
                        ),
                        &params,
                    )
                    .map_err(|e| {
                        if e.contains("(22021)") {
                            format!(
                                "copying {table}: {e} (PostgreSQL TEXT columns do not allow NUL bytes present in SQLite)"
                            )
                        } else if e.contains("(23503)") {
                            format!(
                                "copying {table}: {e} (the SQLite database has orphaned rows; check with `PRAGMA foreign_key_check`)"
                            )
                        } else {
                            format!("copying {table}: {e}")
                        }
                    })?;
                    rows_copied += n as u64;
                }

                let expected = count_tx(stx, table)?;
                let landed = count_tx(tx, table)?;
                if expected != rows_copied || landed != rows_copied {
                    return Err(format!(
                        "table {table}: SQLite has {expected} rows, copied {rows_copied}, PostgreSQL has {landed}"
                    ));
                }
                let has_id_seq = tx
                    .query_one(
                        "SELECT pg_get_serial_sequence(?1, 'id')",
                        &[SqlValue::from(table)],
                    )?
                    .and_then(|r| r.get_opt_string(0).ok().flatten())
                    .is_some();
                if has_id_seq {
                    tx.query(
                        &format!(
                            "SELECT setval(pg_get_serial_sequence('{table}', 'id'),
                                           GREATEST(COALESCE((SELECT MAX(id) FROM {table}), 0), 0) + 1, false)"
                        ),
                        &[],
                    )?;
                }
                copied.push(CopiedTable {
                    table,
                    rows: rows_copied,
                });
            }
            Ok(())
        })
        .map_err(|e| {
            if e.contains("database is locked") {
                format!("{e} (stop the panel that uses this SQLite file before copying it)")
            } else {
                e
            }
        })?;
        Ok(copied)
    })
}

fn count(db: &Database, table: &str) -> Result<u64, String> {
    let row = db.query_one(&format!("SELECT COUNT(*) FROM {table}"), &[])?;
    Ok(row.map(|r| r.get_i64(0)).transpose()?.unwrap_or(0) as u64)
}

fn count_tx(tx: &crate::db::SqlTx<'_>, table: &str) -> Result<u64, String> {
    let row = tx.query_one(&format!("SELECT COUNT(*) FROM {table}"), &[])?;
    Ok(row.map(|r| r.get_i64(0)).transpose()?.unwrap_or(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_migrated_table_is_in_the_copy_list() {
        let db = Database::open_sqlite(":memory:").unwrap();
        run_migrations(&db).unwrap();
        let mut tables: Vec<String> = db
            .query(
                "SELECT name FROM main.sqlite_master WHERE type = 'table'
                   AND name NOT LIKE 'sqlite_%' AND name <> '_schema_migrations'
                 UNION ALL
                 SELECT 'idc.' || name FROM idc.sqlite_master WHERE type = 'table'
                   AND name NOT LIKE 'sqlite_%' AND name <> '_schema_migrations'",
                &[],
            )
            .unwrap()
            .iter()
            .map(|r| r.get_string(0).unwrap())
            .collect();
        tables.sort();
        let mut listed: Vec<String> = TABLES.iter().map(|t| t.to_string()).collect();
        listed.sort();
        assert_eq!(tables, listed);
    }

    #[test]
    fn copy_refuses_the_wrong_direction() {
        let a = Database::open_sqlite(":memory:").unwrap();
        let b = Database::open_sqlite(":memory:").unwrap();
        assert!(copy_sqlite_to_postgres(&a, &b, false).is_err());
    }
}
