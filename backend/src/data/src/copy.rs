//! One-off copy of a SQLite panel database into PostgreSQL, behind
//! `thorn-panel import-sqlite`.
//!
//! Both sides are first brought to the latest migration, so their tables and columns
//! match. The copy then runs in one PostgreSQL transaction (all or nothing) while a SQLite
//! transaction keeps the source still. Row ids are kept as they are, so every reference
//! between rows survives, and the id sequences continue after the largest copied id.

use crate::db::{Database, DbKind, SqlValue};
use crate::migrations::run_migrations;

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
    "metrics_batches",
    "sub_plans",
    "user_subscriptions",
    "coupons",
    "sub_orders",
    "sub_templates",
    "traffic_daily",
    "system_settings",
    "subscription_reminders",
    "email_codes",
    "tickets",
    "ticket_messages",
    "sub_endpoints",
];

/// Filled by the PostgreSQL baseline itself; the source's own rows replace them.
const SEEDED: &[&str] = &[
    "permissions",
    "permission_groups",
    "permission_group_permissions",
];

/// Rows per INSERT. The widest table (machines) stays well under PostgreSQL's limit of
/// 65535 parameters per statement.
const CHUNK: usize = 500;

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
    run_migrations(src).map_err(|e| format!("SQLite source: {e}"))?;
    run_migrations(dst).map_err(|e| format!("PostgreSQL target: {e}"))?;

    let mut unknown: Vec<String> = src
        .query(
            "SELECT name FROM sqlite_master WHERE type = 'table'
               AND name NOT LIKE 'sqlite_%' AND name <> '_schema_migrations'",
            &[],
        )?
        .iter()
        .map(|r| r.get_string(0))
        .collect::<Result<_, _>>()?;
    unknown.retain(|t| !TABLES.contains(&t.as_str()));
    if !unknown.is_empty() {
        return Err(format!(
            "the SQLite database has tables this version does not know: {}",
            unknown.join(", ")
        ));
    }

    if !replace {
        let mut in_use = Vec::new();
        for table in TABLES.iter().filter(|t| !SEEDED.contains(t)) {
            if count(dst, table)? > 0 {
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

    dst.transaction(|tx| {
        tx.exec_batch(&format!(
            "TRUNCATE {} RESTART IDENTITY CASCADE",
            TABLES.join(", ")
        ))?;
        let mut copied = Vec::with_capacity(TABLES.len());
        // BEGIN IMMEDIATE on the source: nothing can write to it halfway through.
        src.transaction(|stx| {
            for &table in TABLES {
                let columns: Vec<String> = stx
                    .query(
                        &format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid"),
                        &[],
                    )?
                    .iter()
                    .map(|r| r.get_string(0))
                    .collect::<Result<_, _>>()?;
                let mut target: Vec<String> = tx
                    .query(
                        "SELECT column_name FROM information_schema.columns
                         WHERE table_schema = current_schema() AND table_name = ?1",
                        &[SqlValue::from(table)],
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
                let mut last_rowid = i64::MIN;
                let mut rows_copied = 0u64;
                loop {
                    let rows = stx.query(
                        &format!(
                            "SELECT rowid, {column_list} FROM {table}
                             WHERE rowid > ?1 ORDER BY rowid LIMIT {CHUNK}"
                        ),
                        &[SqlValue::from(last_rowid)],
                    )?;
                    let Some(last) = rows.last() else { break };
                    last_rowid = last.get_i64(0)?;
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
                    tx.execute(
                        &format!(
                            "INSERT INTO {table} ({column_list}) VALUES {}",
                            tuples.join(", ")
                        ),
                        &params,
                    )
                    .map_err(|e| format!("copying {table}: {e}"))?;
                    rows_copied += n as u64;
                }

                let expected = count_tx(stx, table)?;
                let landed = count_tx(tx, table)?;
                if expected != rows_copied || landed != rows_copied {
                    return Err(format!(
                        "table {table}: SQLite has {expected} rows, copied {rows_copied}, PostgreSQL has {landed}"
                    ));
                }
                if columns.iter().any(|c| c == "id") {
                    tx.query(
                        &format!(
                            "SELECT setval(pg_get_serial_sequence('{table}', 'id'),
                                           COALESCE((SELECT MAX(id) FROM {table}), 0) + 1, false)"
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
                "SELECT name FROM sqlite_master WHERE type = 'table'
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
