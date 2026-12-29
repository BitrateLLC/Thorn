//! A thin layer over transactions: rows become entities, errors become [`AppError`].

use crate::shared::errors::{AppError, AppResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use thorn_data::{Database, SqlRow, SqlTx, SqlValue};

pub struct Tx<'a>(pub &'a SqlTx<'a>);

/// Runs `f` in a transaction. An error undoes it.
pub fn transaction<T>(db: &Database, f: impl FnOnce(&Tx<'_>) -> AppResult<T>) -> AppResult<T> {
    let mut refused = None;
    let result = db.transaction(|tx| {
        f(&Tx(tx)).map_err(|e| {
            refused = Some(e);
            String::new()
        })
    });
    result.map_err(|e| refused.unwrap_or_else(|| AppError::from_db(e)))
}

/// Something that can be read from a row.
pub trait Entity: Sized {
    /// Everything between `SELECT` and `WHERE`; the columns in the order [`Self::read`]
    /// takes them.
    const SELECT: &'static str;
    fn read(cols: &mut Cols<'_>) -> Result<Self, String>;
}

impl Tx<'_> {
    /// The rows that `rest` (`WHERE …`, `ORDER BY …`) leaves.
    pub fn list<T: Entity>(&self, rest: &str, params: &[SqlValue]) -> AppResult<Vec<T>> {
        self.0
            .query(&format!("SELECT {} {rest}", T::SELECT), params)
            .map_err(AppError::from_db)?
            .iter()
            .map(|row| T::read(&mut Cols { row, at: 0 }).map_err(AppError::internal))
            .collect()
    }

    pub fn one<T: Entity>(&self, rest: &str, params: &[SqlValue]) -> AppResult<Option<T>> {
        Ok(self.list(rest, params)?.into_iter().next())
    }

    /// Changes rows and returns how many.
    pub fn run(&self, sql: &str, params: &[SqlValue]) -> AppResult<usize> {
        self.0
            .execute(sql, params)
            .map(|(n, _)| n)
            .map_err(AppError::from_db)
    }

    /// Inserts a row and returns its id.
    pub fn insert(&self, sql: &str, params: &[SqlValue]) -> AppResult<i64> {
        self.0
            .execute(sql, params)
            .map(|(_, id)| id)
            .map_err(AppError::from_db)
    }

    pub fn count(&self, sql: &str, params: &[SqlValue]) -> AppResult<i64> {
        let row = self.0.query_one(sql, params).map_err(AppError::from_db)?;
        row.map_or(Ok(0), |r| r.get_i64(0).map_err(AppError::internal))
    }

    /// The first column of the first row.
    pub fn text(&self, sql: &str, params: &[SqlValue]) -> AppResult<Option<String>> {
        let row = self.0.query_one(sql, params).map_err(AppError::from_db)?;
        row.map_or(Ok(None), |r| {
            r.get_opt_string(0).map_err(AppError::internal)
        })
    }
}

/// Takes the values of a row one after the other.
pub struct Cols<'a> {
    row: &'a SqlRow,
    at: usize,
}

impl Cols<'_> {
    fn next(&mut self) -> usize {
        self.at += 1;
        self.at - 1
    }

    pub fn int(&mut self) -> Result<i64, String> {
        self.row.get_i64(self.next())
    }

    pub fn opt_int(&mut self) -> Result<Option<i64>, String> {
        self.row.get_opt_i64(self.next())
    }

    pub fn opt_float(&mut self) -> Result<Option<f64>, String> {
        self.row.get_opt_f64(self.next())
    }

    pub fn flag(&mut self) -> Result<bool, String> {
        Ok(self.int()? != 0)
    }

    pub fn text(&mut self) -> Result<String, String> {
        self.row.get_string(self.next())
    }

    pub fn opt_text(&mut self) -> Result<Option<String>, String> {
        self.row.get_opt_string(self.next())
    }

    pub fn json<T: DeserializeOwned + Default>(&mut self) -> Result<T, String> {
        let text = self.opt_text()?.unwrap_or_default();
        if text.is_empty() {
            return Ok(T::default());
        }
        serde_json::from_str(&text).map_err(|e| format!("column {}: {e}", self.at - 1))
    }
}

pub fn json(value: &impl Serialize) -> SqlValue {
    serde_json::to_string(value)
        .expect("plain data becomes JSON")
        .into()
}
