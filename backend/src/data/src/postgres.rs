//! PostgreSQL backend built on the pure-Rust `tokio-postgres` client (no libpq, no C
//! toolchain), exposed through the same synchronous API as the SQLite driver.
//!
//! * One connection, guarded by a mutex like the SQLite handle, so a transaction owns the
//!   connection from `BEGIN` to `COMMIT`. The connection's socket is driven by a dedicated
//!   thread with its own Tokio runtime; callers wait on the query futures with a plain
//!   executor, which is safe from inside or outside the panel's async runtime.
//! * SQL keeps SQLite's `?N` placeholders; they are rewritten to `$N` before preparing.
//! * Values are bound and read through [`SqlValue`]: integers, floats and text convert to
//!   whatever column type PostgreSQL infers, and `NUMERIC` results (e.g. `SUM(bigint)`)
//!   come back as integers when they have no fraction.
//! * `INSERT`s into tables with an identity `id` get `RETURNING id`, so `execute` reports
//!   the new row's id like SQLite's `last_insert_rowid()`.

use crate::db::{SqlRow, SqlValue};
use bytes::{BufMut, BytesMut};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio_postgres::error::SqlState;
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};
use tokio_postgres::{Client, Config, NoTls, SimpleQueryMessage, Statement};

type BoxError = Box<dyn Error + Sync + Send>;

/// How long `open` keeps retrying while the server is not reachable yet (e.g. a database
/// container that starts together with the panel).
const CONNECT_RETRY_SECS: u32 = 30;

#[derive(Clone)]
pub(crate) struct PgConn {
    inner: Arc<Mutex<PgState>>,
}

struct PgState {
    config: Config,
    client: Client,
    /// Prepared statements keyed by the original SQL text.
    stmts: RefCell<HashMap<String, Statement>>,
    /// SQL that PostgreSQL cannot prepare without parameter types (see `prepare`).
    typed_sqls: RefCell<HashSet<String>>,
    /// Tables whose `id` column is generated; INSERTs into them return the new id.
    id_tables: RefCell<HashSet<String>>,
}

impl PgConn {
    pub(crate) fn open(url: &str) -> Result<Self, String> {
        let mut config: Config = url
            .parse()
            .map_err(|e| format!("invalid PostgreSQL connection string: {e}"))?;
        if config.get_connect_timeout().is_none() {
            config.connect_timeout(Duration::from_secs(10));
        }
        if config.get_application_name().is_none() {
            config.application_name("thorn");
        }

        let mut waited = 0;
        let client = loop {
            match connect(&config) {
                Ok(client) => break client,
                Err(ConnectError::Unreachable(e)) if waited < CONNECT_RETRY_SECS => {
                    tracing::warn!(error = %e, "PostgreSQL not reachable yet; retrying");
                    std::thread::sleep(Duration::from_secs(1));
                    waited += 1;
                }
                Err(ConnectError::Unreachable(e) | ConnectError::Refused(e)) => return Err(e),
            }
        };

        let state = PgState {
            config,
            client,
            stmts: RefCell::new(HashMap::new()),
            typed_sqls: RefCell::new(HashSet::new()),
            id_tables: RefCell::new(HashSet::new()),
        };
        state.load_id_tables()?;
        Ok(Self {
            inner: Arc::new(Mutex::new(state)),
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, PgState>, String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "postgres mutex poisoned".to_string())?;
        if guard.client.is_closed() {
            tracing::warn!("PostgreSQL connection lost; reconnecting");
            guard.client = connect(&guard.config).map_err(ConnectError::into_message)?;
            guard.stmts.borrow_mut().clear();
            guard.load_id_tables()?;
        }
        Ok(guard)
    }

    /// Server version without the build suffix, e.g. `17.2`.
    pub(crate) fn server_version(&self) -> Result<String, String> {
        let guard = self.lock()?;
        let full = guard
            .simple_rows("SELECT current_setting('server_version')")?
            .into_iter()
            .next()
            .and_then(|mut row| row.pop())
            .flatten()
            .unwrap_or_default();
        Ok(full.split_whitespace().next().unwrap_or("").to_string())
    }

    pub(crate) fn exec_batch(&self, sql: &str) -> Result<(), String> {
        self.lock()?.exec_batch(sql)
    }

    pub(crate) fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<(usize, i64), String> {
        self.lock()?.execute(sql, params, false)
    }

    pub(crate) fn query(&self, sql: &str, params: &[SqlValue]) -> Result<Vec<SqlRow>, String> {
        self.lock()?.query(sql, params, false)
    }

    pub(crate) fn query_one(
        &self,
        sql: &str,
        params: &[SqlValue],
    ) -> Result<Option<SqlRow>, String> {
        Ok(self.query(sql, params)?.into_iter().next())
    }

    pub(crate) fn transaction<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&PgTx<'_>) -> Result<T, String>,
    {
        let guard = self.lock()?;
        guard.simple("BEGIN")?;
        let tx = PgTx {
            state: guard,
            failed: RefCell::new(None),
        };
        let result = f(&tx);
        // PostgreSQL abandons the whole transaction after any failed statement (a later
        // COMMIT quietly rolls back), so a swallowed error must not look like success.
        let result = match (result, tx.failed.borrow_mut().take()) {
            (Ok(_), Some(err)) => Err(format!("transaction aborted by an earlier error: {err}")),
            (result, _) => result,
        };
        match result {
            Ok(value) => match tx.state.simple("COMMIT") {
                Ok(()) => Ok(value),
                Err(err) => {
                    let _ = tx.state.simple("ROLLBACK");
                    Err(err)
                }
            },
            Err(err) => {
                let _ = tx.state.simple("ROLLBACK");
                Err(err)
            }
        }
    }
}

/// Exclusive handle to an open PostgreSQL transaction.
pub(crate) struct PgTx<'a> {
    state: MutexGuard<'a, PgState>,
    failed: RefCell<Option<String>>,
}

impl PgTx<'_> {
    fn track<T>(&self, result: Result<T, String>) -> Result<T, String> {
        if let Err(err) = &result {
            self.failed.borrow_mut().get_or_insert_with(|| err.clone());
        }
        result
    }

    pub(crate) fn exec_batch(&self, sql: &str) -> Result<(), String> {
        self.track(self.state.exec_batch(sql))
    }

    pub(crate) fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<(usize, i64), String> {
        self.track(self.state.execute(sql, params, true))
    }

    pub(crate) fn query(&self, sql: &str, params: &[SqlValue]) -> Result<Vec<SqlRow>, String> {
        self.track(self.state.query(sql, params, true))
    }

    pub(crate) fn query_one(
        &self,
        sql: &str,
        params: &[SqlValue],
    ) -> Result<Option<SqlRow>, String> {
        Ok(self.query(sql, params)?.into_iter().next())
    }
}

impl PgState {
    fn simple(&self, sql: &str) -> Result<(), String> {
        block_on(self.client.batch_execute(sql)).map_err(|e| pg_error(&e, sql))
    }

    /// Runs a parameterless query over the simple protocol and returns its text columns.
    fn simple_rows(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>, String> {
        let messages = block_on(self.client.simple_query(sql)).map_err(|e| pg_error(&e, sql))?;
        Ok(messages
            .into_iter()
            .filter_map(|m| match m {
                SimpleQueryMessage::Row(row) => Some(
                    (0..row.len())
                        .map(|i| row.get(i).map(str::to_owned))
                        .collect(),
                ),
                _ => None,
            })
            .collect())
    }

    fn load_id_tables(&self) -> Result<(), String> {
        let rows = self.simple_rows(
            "SELECT table_name FROM information_schema.columns
             WHERE table_schema = current_schema() AND column_name = 'id'
               AND (is_identity = 'YES' OR column_default LIKE 'nextval(%')",
        )?;
        *self.id_tables.borrow_mut() = rows
            .into_iter()
            .filter_map(|mut r| r.pop().flatten())
            .collect();
        Ok(())
    }

    fn exec_batch(&self, sql: &str) -> Result<(), String> {
        self.simple(sql)?;
        // Schema may have changed: drop plans that could now be stale.
        self.stmts.borrow_mut().clear();
        self.load_id_tables()
    }

    fn prepare(&self, sql: &str, params: &[SqlValue], in_tx: bool) -> Result<Statement, String> {
        if let Some(stmt) = self.stmts.borrow().get(sql) {
            return Ok(stmt.clone());
        }
        let types: Vec<Type> = params.iter().map(type_hint).collect();
        let typed_key = typed_key(sql, &types);
        if let Some(stmt) = self.stmts.borrow().get(&typed_key) {
            return Ok(stmt.clone());
        }
        let pg_sql = translate_placeholders(sql);
        // Inside a transaction a failed PREPARE would abort it; fence it with a savepoint
        // so the typed retry below can still run.
        if in_tx {
            self.simple("SAVEPOINT thorn_prepare")?;
        }
        let needs_types = self.typed_sqls.borrow().contains(sql);
        let first = if needs_types {
            None
        } else {
            Some(block_on(self.client.prepare(&pg_sql)))
        };
        let result = match first {
            Some(Ok(stmt)) => {
                self.stmts
                    .borrow_mut()
                    .insert(sql.to_string(), stmt.clone());
                Ok(stmt)
            }
            // PostgreSQL could not settle a parameter's type from the SQL alone (e.g. one
            // parameter compared with both an INTEGER literal and a BIGINT column): type the
            // parameters from the values bound this time instead.
            None => self.prepare_typed(sql, &pg_sql, &types, typed_key),
            Some(Err(e))
                if e.code() == Some(&SqlState::INDETERMINATE_DATATYPE)
                    || e.code() == Some(&SqlState::AMBIGUOUS_PARAMETER) =>
            {
                if in_tx {
                    self.simple("ROLLBACK TO SAVEPOINT thorn_prepare")?;
                }
                self.typed_sqls.borrow_mut().insert(sql.to_string());
                self.prepare_typed(sql, &pg_sql, &types, typed_key)
            }
            Some(Err(e)) => Err(pg_error(&e, sql)),
        };
        if in_tx {
            if result.is_err() {
                self.simple("ROLLBACK TO SAVEPOINT thorn_prepare")?;
            }
            self.simple("RELEASE SAVEPOINT thorn_prepare")?;
        }
        result
    }

    fn prepare_typed(
        &self,
        sql: &str,
        pg_sql: &str,
        types: &[Type],
        typed_key: String,
    ) -> Result<Statement, String> {
        let stmt =
            block_on(self.client.prepare_typed(pg_sql, types)).map_err(|e| pg_error(&e, sql))?;
        self.stmts.borrow_mut().insert(typed_key, stmt.clone());
        Ok(stmt)
    }

    fn execute(&self, sql: &str, params: &[SqlValue], in_tx: bool) -> Result<(usize, i64), String> {
        if let Some(table) = insert_target(sql)
            && self.id_tables.borrow().contains(&table)
            && !sql.to_ascii_uppercase().contains("RETURNING")
        {
            let returning = format!("{} RETURNING id", sql.trim_end().trim_end_matches(';'));
            let rows = self.query(&returning, params, in_tx)?;
            let id = rows.first().map(|r| r.get_i64(0)).transpose()?.unwrap_or(0);
            return Ok((rows.len(), id));
        }
        let stmt = self.prepare(sql, params, in_tx)?;
        let n = block_on(self.client.execute(&stmt, &param_refs(params)))
            .map_err(|e| pg_error(&e, sql))?;
        Ok((n as usize, 0))
    }

    fn query(&self, sql: &str, params: &[SqlValue], in_tx: bool) -> Result<Vec<SqlRow>, String> {
        let stmt = self.prepare(sql, params, in_tx)?;
        let rows = block_on(self.client.query(&stmt, &param_refs(params)))
            .map_err(|e| pg_error(&e, sql))?;
        rows.iter()
            .map(|row| {
                (0..row.len())
                    .map(|i| {
                        row.try_get::<_, PgValue>(i)
                            .map(|v| v.0)
                            .map_err(|e| pg_error(&e, sql))
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(SqlRow::new)
            })
            .collect()
    }
}

enum ConnectError {
    /// Network-level failure: the server may simply not be up yet.
    Unreachable(String),
    /// The server answered and said no (bad password, unknown database, ...).
    Refused(String),
}

impl ConnectError {
    fn into_message(self) -> String {
        match self {
            Self::Unreachable(e) | Self::Refused(e) => e,
        }
    }
}

/// Connects and parks the connection's I/O on a dedicated thread with its own runtime.
fn connect(config: &Config) -> Result<Client, ConnectError> {
    let config = config.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("thorn-postgres".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = tx.send(Err(ConnectError::Refused(format!(
                        "failed to start PostgreSQL runtime: {e}"
                    ))));
                    return;
                }
            };
            runtime.block_on(async move {
                match config.connect(NoTls).await {
                    Ok((client, connection)) => {
                        let _ = tx.send(Ok(client));
                        if let Err(e) = connection.await {
                            tracing::warn!(error = %e, "PostgreSQL connection closed");
                        }
                    }
                    Err(e) => {
                        let msg = format!("PostgreSQL connect failed: {}", describe(&e));
                        let _ = tx.send(Err(if e.as_db_error().is_some() {
                            ConnectError::Refused(msg)
                        } else {
                            ConnectError::Unreachable(msg)
                        }));
                    }
                }
            });
        })
        .map_err(|e| ConnectError::Refused(format!("failed to spawn PostgreSQL thread: {e}")))?;
    rx.recv().map_err(|_| {
        ConnectError::Refused("PostgreSQL connection thread exited early".to_string())
    })?
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    futures_executor::block_on(future)
}

fn describe(e: &tokio_postgres::Error) -> String {
    match e.as_db_error() {
        Some(db) => {
            let mut msg = format!("{} ({})", db.message(), db.code().code());
            if let Some(detail) = db.detail() {
                msg.push_str(": ");
                msg.push_str(detail);
            }
            msg
        }
        None => match e.source() {
            Some(source) => format!("{e}: {source}"),
            None => e.to_string(),
        },
    }
}

fn pg_error(e: &tokio_postgres::Error, sql: &str) -> String {
    format!("PostgreSQL error: {} [sql={sql}]", describe(e))
}

fn param_refs(params: &[SqlValue]) -> Vec<&(dyn ToSql + Sync)> {
    params.iter().map(|p| p as &(dyn ToSql + Sync)).collect()
}

/// The type a bound value suggests; NULL leaves the choice to PostgreSQL.
fn type_hint(value: &SqlValue) -> Type {
    match value {
        SqlValue::Int(_) => Type::INT8,
        SqlValue::Float(_) => Type::FLOAT8,
        SqlValue::Text(_) => Type::TEXT,
        SqlValue::Null => Type::UNKNOWN,
    }
}

/// Cache key for a statement prepared with explicit parameter types.
fn typed_key(sql: &str, types: &[Type]) -> String {
    let mut key = String::with_capacity(sql.len() + types.len() + 1);
    key.push_str(sql);
    key.push('\0');
    key.extend(types.iter().map(|t| {
        if *t == Type::INT8 {
            'i'
        } else if *t == Type::FLOAT8 {
            'f'
        } else if *t == Type::TEXT {
            't'
        } else {
            'n'
        }
    }));
    key
}

/// Rewrites SQLite placeholders (`?NNN`, bare `?`) to PostgreSQL's `$N`, leaving string
/// literals, quoted identifiers and comments alone.
pub(crate) fn translate_placeholders(sql: &str) -> String {
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len() + 8);
    let mut max_index = 0u32;
    let mut i = 0;
    let mut copy_from = 0;
    while i < bytes.len() {
        match bytes[i] {
            quote @ (b'\'' | b'"') => {
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                i += 1;
            }
            b'-' if bytes.get(i + 1) == Some(&b'-') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < bytes.len() && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/')) {
                    i += 1;
                }
                i += 2;
            }
            b'?' => {
                out.push_str(&sql[copy_from..i]);
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                let index = if end > start {
                    sql[start..end].parse().unwrap_or(0)
                } else {
                    max_index + 1
                };
                max_index = max_index.max(index);
                out.push('$');
                out.push_str(&index.to_string());
                i = end;
                copy_from = end;
            }
            _ => i += 1,
        }
    }
    out.push_str(&sql[copy_from.min(sql.len())..]);
    out
}

/// Table name of an `INSERT INTO <table>` statement, lower-cased.
fn insert_target(sql: &str) -> Option<String> {
    let mut words = sql.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("INSERT") || !words.next()?.eq_ignore_ascii_case("INTO")
    {
        return None;
    }
    let name: String = words
        .next()?
        .trim_matches('"')
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then(|| name.to_ascii_lowercase())
}

fn is_text(ty: &Type) -> bool {
    [
        Type::TEXT,
        Type::VARCHAR,
        Type::BPCHAR,
        Type::NAME,
        Type::UNKNOWN,
        Type::JSON,
    ]
    .contains(ty)
}

impl ToSql for SqlValue {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, BoxError> {
        let mismatch = || -> BoxError { format!("cannot bind {self:?} as PostgreSQL {ty}").into() };
        match self {
            SqlValue::Null => return Ok(IsNull::Yes),
            SqlValue::Int(v) => bind_int(*v, ty, out).ok_or_else(mismatch)??,
            SqlValue::Float(v) => {
                if *ty == Type::FLOAT8 {
                    out.put_f64(*v);
                } else if *ty == Type::FLOAT4 {
                    out.put_f32(*v as f32);
                } else if is_text(ty) {
                    out.put_slice(v.to_string().as_bytes());
                } else if v.fract() == 0.0 && v.abs() < 9.0e15 {
                    bind_int(*v as i64, ty, out).ok_or_else(mismatch)??;
                } else {
                    return Err(mismatch());
                }
            }
            SqlValue::Text(s) => {
                if is_text(ty) {
                    out.put_slice(s.as_bytes());
                } else if *ty == Type::JSONB {
                    out.put_u8(1);
                    out.put_slice(s.as_bytes());
                } else if *ty == Type::FLOAT8 || *ty == Type::FLOAT4 {
                    let v: f64 = s.trim().parse().map_err(|_| mismatch())?;
                    return SqlValue::Float(v).to_sql(ty, out);
                } else {
                    let v: i64 = s.trim().parse().map_err(|_| mismatch())?;
                    bind_int(v, ty, out).ok_or_else(mismatch)??;
                }
            }
        }
        Ok(IsNull::No)
    }

    fn accepts(_: &Type) -> bool {
        true
    }

    to_sql_checked!();
}

/// Encodes an integer for an integer-like column. `None` if the type is not one.
fn bind_int(v: i64, ty: &Type, out: &mut BytesMut) -> Option<Result<(), BoxError>> {
    let narrow = |e: std::num::TryFromIntError| -> BoxError {
        format!("{v} out of range for {ty}: {e}").into()
    };
    Some(if *ty == Type::INT8 {
        out.put_i64(v);
        Ok(())
    } else if *ty == Type::INT4 {
        i32::try_from(v).map(|n| out.put_i32(n)).map_err(narrow)
    } else if *ty == Type::INT2 {
        i16::try_from(v).map(|n| out.put_i16(n)).map_err(narrow)
    } else if *ty == Type::BOOL {
        out.put_u8(u8::from(v != 0));
        Ok(())
    } else if *ty == Type::FLOAT8 {
        out.put_f64(v as f64);
        Ok(())
    } else if *ty == Type::FLOAT4 {
        out.put_f32(v as f32);
        Ok(())
    } else if *ty == Type::NUMERIC {
        encode_numeric(v, out);
        Ok(())
    } else if is_text(ty) {
        out.put_slice(v.to_string().as_bytes());
        Ok(())
    } else {
        return None;
    })
}

/// PostgreSQL binary NUMERIC for an integer: base-10000 digits, most significant first.
fn encode_numeric(v: i64, out: &mut BytesMut) {
    let mut n = v.unsigned_abs();
    let mut digits = Vec::new();
    while n > 0 {
        digits.push((n % 10_000) as i16);
        n /= 10_000;
    }
    digits.reverse();
    let weight = digits.len().saturating_sub(1) as i16;
    while digits.last() == Some(&0) {
        digits.pop();
    }
    out.put_i16(digits.len() as i16);
    out.put_i16(weight);
    out.put_u16(if v < 0 { 0x4000 } else { 0 });
    out.put_u16(0);
    for d in digits {
        out.put_i16(d);
    }
}

fn decode_numeric(raw: &[u8]) -> Result<SqlValue, BoxError> {
    let word = |i: usize| -> Result<u16, BoxError> {
        raw.get(i..i + 2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .ok_or_else(|| "truncated NUMERIC".into())
    };
    let ndigits = word(0)? as usize;
    let weight = word(2)? as i16 as i32;
    let sign = word(4)?;
    if sign == 0xC000 {
        return Ok(SqlValue::Float(f64::NAN));
    }
    let digits = (0..ndigits)
        .map(|k| word(8 + 2 * k).map(i64::from))
        .collect::<Result<Vec<_>, _>>()?;
    let negative = sign == 0x4000;
    let integral = digits
        .iter()
        .enumerate()
        .all(|(k, d)| *d == 0 || weight - k as i32 >= 0);
    if integral && weight < 5 {
        let mut acc: i128 = 0;
        for k in 0..=weight.max(-1) {
            acc = acc * 10_000 + i128::from(digits.get(k as usize).copied().unwrap_or(0));
        }
        if let Ok(v) = i64::try_from(if negative { -acc } else { acc }) {
            return Ok(SqlValue::Int(v));
        }
    }
    let value: f64 = digits
        .iter()
        .enumerate()
        .map(|(k, d)| *d as f64 * 10_000f64.powi(weight - k as i32))
        .sum();
    Ok(SqlValue::Float(if negative { -value } else { value }))
}

/// Any PostgreSQL value, read back as the SQLite-like [`SqlValue`] the repositories use.
struct PgValue(SqlValue);

impl<'a> FromSql<'a> for PgValue {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, BoxError> {
        let value = if *ty == Type::INT8 {
            SqlValue::Int(i64::from_sql(ty, raw)?)
        } else if *ty == Type::INT4 {
            SqlValue::Int(i32::from_sql(ty, raw)?.into())
        } else if *ty == Type::INT2 {
            SqlValue::Int(i16::from_sql(ty, raw)?.into())
        } else if *ty == Type::OID {
            SqlValue::Int(u32::from_sql(ty, raw)?.into())
        } else if *ty == Type::BOOL {
            SqlValue::Int(bool::from_sql(ty, raw)?.into())
        } else if *ty == Type::FLOAT8 {
            SqlValue::Float(f64::from_sql(ty, raw)?)
        } else if *ty == Type::FLOAT4 {
            SqlValue::Float(f32::from_sql(ty, raw)?.into())
        } else if *ty == Type::NUMERIC {
            decode_numeric(raw)?
        } else if *ty == Type::JSONB {
            SqlValue::Text(String::from_utf8_lossy(raw.get(1..).unwrap_or_default()).into_owned())
        } else {
            SqlValue::Text(String::from_utf8_lossy(raw).into_owned())
        };
        Ok(Self(value))
    }

    fn from_sql_null(_: &Type) -> Result<Self, BoxError> {
        Ok(Self(SqlValue::Null))
    }

    fn accepts(_: &Type) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_become_dollar_params_outside_literals() {
        assert_eq!(
            translate_placeholders("SELECT a FROM t WHERE x = ?1 AND y = ?12"),
            "SELECT a FROM t WHERE x = $1 AND y = $12"
        );
        assert_eq!(
            translate_placeholders("INSERT INTO t VALUES (?, ?, ?3, ?)"),
            "INSERT INTO t VALUES ($1, $2, $3, $4)"
        );
        assert_eq!(
            translate_placeholders("SELECT '?1', \"a?\" -- why?\nFROM t /* ? */ WHERE b = ?2"),
            "SELECT '?1', \"a?\" -- why?\nFROM t /* ? */ WHERE b = $2"
        );
        assert_eq!(
            translate_placeholders("SELECT 'it''s ?'"),
            "SELECT 'it''s ?'"
        );
    }

    #[test]
    fn insert_target_reads_the_table() {
        assert_eq!(
            insert_target("  INSERT INTO users (a) VALUES (?1)"),
            Some("users".into())
        );
        assert_eq!(
            insert_target("insert into \"Sub_Endpoints\"(a)"),
            Some("sub_endpoints".into())
        );
        assert_eq!(insert_target("UPDATE users SET a = 1"), None);
    }

    #[test]
    fn numeric_round_trips_integers_and_reads_fractions() {
        for v in [
            0i64,
            1,
            -1,
            9_999,
            10_000,
            123_456_789,
            -9_007_199_254_740_993,
            i64::MAX,
        ] {
            let mut buf = BytesMut::new();
            encode_numeric(v, &mut buf);
            assert_eq!(decode_numeric(&buf).unwrap(), SqlValue::Int(v), "{v}");
        }
        // 12.5 = digits [12, 5000], weight 0, dscale 1
        let raw = [0, 2, 0, 0, 0, 0, 0, 1, 0, 12, 0x13, 0x88];
        assert_eq!(decode_numeric(&raw).unwrap(), SqlValue::Float(12.5));
    }
}
