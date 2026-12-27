//! Database handle shared by every repository. Thorn runs on SQLite (default) or
//! PostgreSQL; both sit behind the same small synchronous API, and SQL is written once
//! with `?N` placeholders.

use crate::postgres::{PgConn, PgTx};
use crate::sqlite::{SqliteConn, SqliteTx};
use std::path::PathBuf;

/// Which database to open. Built from `THORN_DB_TYPE` and friends by the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbConfig {
    /// A SQLite file (`:memory:` for an in-memory database).
    Sqlite { path: PathBuf },
    /// A PostgreSQL connection string, e.g. `postgres://thorn:secret@db:5432/thorn`.
    Postgres { url: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbKind {
    Sqlite,
    Postgres,
}

impl DbKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SqlValue {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
}

impl From<i64> for SqlValue {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

impl From<u64> for SqlValue {
    fn from(v: u64) -> Self {
        Self::Int(v as i64)
    }
}

impl From<i32> for SqlValue {
    fn from(v: i32) -> Self {
        Self::Int(v as i64)
    }
}

impl From<u32> for SqlValue {
    fn from(v: u32) -> Self {
        Self::Int(v as i64)
    }
}

impl From<u16> for SqlValue {
    fn from(v: u16) -> Self {
        Self::Int(v as i64)
    }
}

impl From<bool> for SqlValue {
    fn from(v: bool) -> Self {
        Self::Int(if v { 1 } else { 0 })
    }
}

impl From<f64> for SqlValue {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}

impl From<String> for SqlValue {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}

impl From<&str> for SqlValue {
    fn from(v: &str) -> Self {
        Self::Text(v.to_owned())
    }
}

impl<T: Into<SqlValue>> From<Option<T>> for SqlValue {
    fn from(v: Option<T>) -> Self {
        match v {
            Some(inner) => inner.into(),
            None => Self::Null,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SqlRow {
    cols: Vec<SqlValue>,
}

impl SqlRow {
    pub(crate) fn new(cols: Vec<SqlValue>) -> Self {
        Self { cols }
    }

    /// The row's values, in column order.
    pub fn into_values(self) -> Vec<SqlValue> {
        self.cols
    }

    pub fn get_i64(&self, idx: usize) -> Result<i64, String> {
        match self.cols.get(idx) {
            Some(SqlValue::Int(v)) => Ok(*v),
            other => Err(format!("column {idx}: expected INT, got {other:?}")),
        }
    }

    pub fn get_opt_i64(&self, idx: usize) -> Result<Option<i64>, String> {
        match self.cols.get(idx) {
            Some(SqlValue::Null) => Ok(None),
            Some(SqlValue::Int(v)) => Ok(Some(*v)),
            other => Err(format!("column {idx}: expected NULL|INT, got {other:?}")),
        }
    }

    pub fn get_opt_f64(&self, idx: usize) -> Result<Option<f64>, String> {
        match self.cols.get(idx) {
            Some(SqlValue::Null) => Ok(None),
            Some(SqlValue::Float(v)) => Ok(Some(*v)),
            Some(SqlValue::Int(v)) => Ok(Some(*v as f64)),
            other => Err(format!("column {idx}: expected NULL|FLOAT, got {other:?}")),
        }
    }

    pub fn get_string(&self, idx: usize) -> Result<String, String> {
        match self.cols.get(idx) {
            Some(SqlValue::Text(s)) => Ok(s.clone()),
            other => Err(format!("column {idx}: expected TEXT, got {other:?}")),
        }
    }

    pub fn get_opt_string(&self, idx: usize) -> Result<Option<String>, String> {
        match self.cols.get(idx) {
            Some(SqlValue::Null) => Ok(None),
            Some(SqlValue::Text(s)) => Ok(Some(s.clone())),
            other => Err(format!("column {idx}: expected NULL|TEXT, got {other:?}")),
        }
    }
}

/// Thread-safe, cloneable handle to the panel database.
#[derive(Clone)]
pub struct Database {
    inner: Backend,
}

#[derive(Clone)]
enum Backend {
    Sqlite(SqliteConn),
    Postgres(PgConn),
}

impl Database {
    pub fn open(cfg: &DbConfig) -> Result<Self, String> {
        match cfg {
            DbConfig::Sqlite { path } => Self::open_sqlite(path),
            DbConfig::Postgres { url } => Self::open_postgres(url),
        }
    }

    pub fn open_sqlite(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        Ok(Self {
            inner: Backend::Sqlite(SqliteConn::open(path)?),
        })
    }

    /// Opens an existing SQLite database in read-only mode (no WAL switch or writes).
    pub fn open_sqlite_readonly(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        Ok(Self {
            inner: Backend::Sqlite(SqliteConn::open_readonly(path)?),
        })
    }

    pub(crate) fn is_readonly(&self) -> bool {
        match &self.inner {
            Backend::Sqlite(c) => c.is_readonly(),
            Backend::Postgres(_) => false,
        }
    }

    pub fn open_postgres(url: &str) -> Result<Self, String> {
        Ok(Self {
            inner: Backend::Postgres(PgConn::open(url)?),
        })
    }

    pub fn kind(&self) -> DbKind {
        match &self.inner {
            Backend::Sqlite(_) => DbKind::Sqlite,
            Backend::Postgres(_) => DbKind::Postgres,
        }
    }

    /// Engine and version for status pages, e.g. `SQLite 3.46.1` or `PostgreSQL 17.2`.
    pub fn version(&self) -> Result<String, String> {
        match &self.inner {
            Backend::Sqlite(_) => Ok(format!("SQLite {}", SqliteConn::sqlite_version()?)),
            Backend::Postgres(c) => Ok(format!("PostgreSQL {}", c.server_version()?)),
        }
    }

    /// Execute one or more semicolon-separated SQL statements without bound parameters.
    pub fn exec_batch(&self, sql: &str) -> Result<(), String> {
        match &self.inner {
            Backend::Sqlite(c) => c.exec_batch(sql),
            Backend::Postgres(c) => c.exec_batch(sql),
        }
    }

    /// Execute a single DML statement and return `(rows_affected, last_insert_id)`.
    pub fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<(usize, i64), String> {
        match &self.inner {
            Backend::Sqlite(c) => c.execute(sql, params),
            Backend::Postgres(c) => c.execute(sql, params),
        }
    }

    /// Execute a SELECT query and collect all rows.
    pub fn query(&self, sql: &str, params: &[SqlValue]) -> Result<Vec<SqlRow>, String> {
        match &self.inner {
            Backend::Sqlite(c) => c.query(sql, params),
            Backend::Postgres(c) => c.query(sql, params),
        }
    }

    pub fn query_one(&self, sql: &str, params: &[SqlValue]) -> Result<Option<SqlRow>, String> {
        match &self.inner {
            Backend::Sqlite(c) => c.query_one(sql, params),
            Backend::Postgres(c) => c.query_one(sql, params),
        }
    }

    /// Runs a closure inside a transaction that holds the connection for its whole length,
    /// so writes on cloned handles never interleave with it. Commits on `Ok`, rolls back on
    /// `Err`.
    pub fn transaction<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&SqlTx<'_>) -> Result<T, String>,
    {
        match &self.inner {
            Backend::Sqlite(c) => c.transaction(|tx| {
                f(&SqlTx {
                    inner: TxBackend::Sqlite(tx),
                })
            }),
            Backend::Postgres(c) => c.transaction(|tx| {
                f(&SqlTx {
                    inner: TxBackend::Postgres(tx),
                })
            }),
        }
    }
}

/// Exclusive handle to an active transaction (holds the connection lock until it ends).
pub struct SqlTx<'a> {
    inner: TxBackend<'a>,
}

enum TxBackend<'a> {
    Sqlite(&'a SqliteTx<'a>),
    Postgres(&'a PgTx<'a>),
}

impl SqlTx<'_> {
    pub fn exec_batch(&self, sql: &str) -> Result<(), String> {
        match &self.inner {
            TxBackend::Sqlite(t) => t.exec_batch(sql),
            TxBackend::Postgres(t) => t.exec_batch(sql),
        }
    }

    pub fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<(usize, i64), String> {
        match &self.inner {
            TxBackend::Sqlite(t) => t.execute(sql, params),
            TxBackend::Postgres(t) => t.execute(sql, params),
        }
    }

    /// Runs `sql` for any number of ids, `{ids}` in it standing for their placeholders, in
    /// batches that stay far below either database's parameter limit. `params` fill the
    /// placeholders before them. Returns the rows changed in all.
    pub fn execute_for_ids(
        &self,
        sql: &str,
        params: &[SqlValue],
        ids: &[i64],
    ) -> Result<usize, String> {
        const BATCH: usize = 500;
        let mut changed = 0;
        for batch in ids.chunks(BATCH) {
            let marks: Vec<String> = (1..=batch.len())
                .map(|n| format!("?{}", params.len() + n))
                .collect();
            let mut all = params.to_vec();
            all.extend(batch.iter().map(|&id| SqlValue::from(id)));
            changed += self
                .execute(&sql.replace("{ids}", &marks.join(", ")), &all)?
                .0;
        }
        Ok(changed)
    }

    /// Bulk DML execution that skips PostgreSQL `RETURNING id` rewriting and statement caching.
    pub(crate) fn execute_bulk(&self, sql: &str, params: &[SqlValue]) -> Result<usize, String> {
        match &self.inner {
            TxBackend::Sqlite(t) => t.execute(sql, params).map(|(n, _)| n),
            TxBackend::Postgres(t) => t.execute_bulk(sql, params),
        }
    }

    pub fn query(&self, sql: &str, params: &[SqlValue]) -> Result<Vec<SqlRow>, String> {
        match &self.inner {
            TxBackend::Sqlite(t) => t.query(sql, params),
            TxBackend::Postgres(t) => t.query(sql, params),
        }
    }

    pub fn query_one(&self, sql: &str, params: &[SqlValue]) -> Result<Option<SqlRow>, String> {
        match &self.inner {
            TxBackend::Sqlite(t) => t.query_one(sql, params),
            TxBackend::Postgres(t) => t.query_one(sql, params),
        }
    }
}
