//! Zero-C-compiler SQLite 3 driver backed by dynamic loading of the host OS SQLite
//! shared library (`winsqlite3.dll` / `sqlite3.dll` on Windows, `libsqlite3.so.0` on
//! Linux, `libsqlite3.dylib` on macOS).

use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

pub const SQLITE_OK: c_int = 0;
pub const SQLITE_ROW: c_int = 100;
pub const SQLITE_DONE: c_int = 101;

const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;
const SQLITE_OPEN_FULLMUTEX: c_int = 0x0001_0000;

const SQLITE_INTEGER: c_int = 1;
const SQLITE_FLOAT: c_int = 2;
const SQLITE_TEXT: c_int = 3;
const SQLITE_BLOB: c_int = 4;
const SQLITE_NULL: c_int = 5;

#[repr(C)]
struct Sqlite3Raw {
    _private: [u8; 0],
}

#[repr(C)]
struct Sqlite3StmtRaw {
    _private: [u8; 0],
}

type DestructorFn = Option<unsafe extern "C" fn(*mut c_void)>;

struct SqliteApi {
    _lib: Library,
    libversion: unsafe extern "C" fn() -> *const c_char,
    open_v2:
        unsafe extern "C" fn(*const c_char, *mut *mut Sqlite3Raw, c_int, *const c_char) -> c_int,
    close_v2: unsafe extern "C" fn(*mut Sqlite3Raw) -> c_int,
    busy_timeout: unsafe extern "C" fn(*mut Sqlite3Raw, c_int) -> c_int,
    exec: unsafe extern "C" fn(
        *mut Sqlite3Raw,
        *const c_char,
        Option<
            unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int,
        >,
        *mut c_void,
        *mut *mut c_char,
    ) -> c_int,
    free: unsafe extern "C" fn(*mut c_void),
    prepare_v2: unsafe extern "C" fn(
        *mut Sqlite3Raw,
        *const c_char,
        c_int,
        *mut *mut Sqlite3StmtRaw,
        *mut *const c_char,
    ) -> c_int,
    step: unsafe extern "C" fn(*mut Sqlite3StmtRaw) -> c_int,
    finalize: unsafe extern "C" fn(*mut Sqlite3StmtRaw) -> c_int,
    bind_null: unsafe extern "C" fn(*mut Sqlite3StmtRaw, c_int) -> c_int,
    bind_int64: unsafe extern "C" fn(*mut Sqlite3StmtRaw, c_int, i64) -> c_int,
    bind_double: unsafe extern "C" fn(*mut Sqlite3StmtRaw, c_int, c_double) -> c_int,
    bind_text: unsafe extern "C" fn(
        *mut Sqlite3StmtRaw,
        c_int,
        *const c_char,
        c_int,
        DestructorFn,
    ) -> c_int,
    column_count: unsafe extern "C" fn(*mut Sqlite3StmtRaw) -> c_int,
    column_type: unsafe extern "C" fn(*mut Sqlite3StmtRaw, c_int) -> c_int,
    column_int64: unsafe extern "C" fn(*mut Sqlite3StmtRaw, c_int) -> i64,
    column_double: unsafe extern "C" fn(*mut Sqlite3StmtRaw, c_int) -> c_double,
    column_text: unsafe extern "C" fn(*mut Sqlite3StmtRaw, c_int) -> *const u8,
    column_bytes: unsafe extern "C" fn(*mut Sqlite3StmtRaw, c_int) -> c_int,
    last_insert_rowid: unsafe extern "C" fn(*mut Sqlite3Raw) -> i64,
    changes: unsafe extern "C" fn(*mut Sqlite3Raw) -> c_int,
    errmsg: unsafe extern "C" fn(*mut Sqlite3Raw) -> *const c_char,
}

unsafe impl Send for SqliteApi {}
unsafe impl Sync for SqliteApi {}

static SQLITE_API: OnceLock<Result<SqliteApi, String>> = OnceLock::new();

fn sqlite_transient() -> DestructorFn {
    // SQLITE_TRANSIENT is ((sqlite3_destructor_type)-1) in sqlite3.h
    unsafe { std::mem::transmute::<isize, DestructorFn>(-1isize) }
}

fn load_api() -> Result<&'static SqliteApi, String> {
    let res = SQLITE_API.get_or_init(|| {
        let mut candidates: Vec<String> = Vec::new();
        if let Ok(custom) = std::env::var("THORN_SQLITE_LIB") {
            if !custom.trim().is_empty() {
                candidates.push(custom);
            }
        }
        #[cfg(target_os = "windows")]
        {
            candidates.push("sqlite3.dll".to_string());
            candidates.push("winsqlite3.dll".to_string());
        }
        #[cfg(target_os = "linux")]
        {
            candidates.push("libsqlite3.so.0".to_string());
            candidates.push("libsqlite3.so".to_string());
        }
        #[cfg(target_os = "macos")]
        {
            candidates.push("libsqlite3.dylib".to_string());
            candidates.push("/usr/lib/libsqlite3.dylib".to_string());
        }

        let mut last_err = String::new();
        let mut loaded: Option<Library> = None;
        for name in &candidates {
            match unsafe { Library::new(name) } {
                Ok(lib) => {
                    loaded = Some(lib);
                    break;
                }
                Err(e) => {
                    last_err = format!("{name}: {e}");
                }
            }
        }
        let lib = loaded.ok_or_else(|| {
            format!(
                "failed to load SQLite shared library (tried {}): {}",
                candidates.join(", "),
                last_err
            )
        })?;

        macro_rules! sym {
            ($name:literal) => {
                *unsafe { lib.get($name) }.map_err(|e| {
                    format!("missing symbol {}: {e}", String::from_utf8_lossy($name))
                })?
            };
        }

        let api = SqliteApi {
            libversion: sym!(b"sqlite3_libversion\0"),
            open_v2: sym!(b"sqlite3_open_v2\0"),
            close_v2: sym!(b"sqlite3_close_v2\0"),
            busy_timeout: sym!(b"sqlite3_busy_timeout\0"),
            exec: sym!(b"sqlite3_exec\0"),
            free: sym!(b"sqlite3_free\0"),
            prepare_v2: sym!(b"sqlite3_prepare_v2\0"),
            step: sym!(b"sqlite3_step\0"),
            finalize: sym!(b"sqlite3_finalize\0"),
            bind_null: sym!(b"sqlite3_bind_null\0"),
            bind_int64: sym!(b"sqlite3_bind_int64\0"),
            bind_double: sym!(b"sqlite3_bind_double\0"),
            bind_text: sym!(b"sqlite3_bind_text\0"),
            column_count: sym!(b"sqlite3_column_count\0"),
            column_type: sym!(b"sqlite3_column_type\0"),
            column_int64: sym!(b"sqlite3_column_int64\0"),
            column_double: sym!(b"sqlite3_column_double\0"),
            column_text: sym!(b"sqlite3_column_text\0"),
            column_bytes: sym!(b"sqlite3_column_bytes\0"),
            last_insert_rowid: sym!(b"sqlite3_last_insert_rowid\0"),
            changes: sym!(b"sqlite3_changes\0"),
            errmsg: sym!(b"sqlite3_errmsg\0"),
            _lib: lib,
        };
        Ok(api)
    });

    res.as_ref().map_err(Clone::clone)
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

struct ConnGuard {
    api: &'static SqliteApi,
    raw: *mut Sqlite3Raw,
}

unsafe impl Send for ConnGuard {}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                (self.api.close_v2)(self.raw);
            }
            self.raw = ptr::null_mut();
        }
    }
}

struct StmtGuard {
    api: &'static SqliteApi,
    raw: *mut Sqlite3StmtRaw,
}

impl Drop for StmtGuard {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                (self.api.finalize)(self.raw);
            }
        }
    }
}

/// Thread-safe handle to a SQLite database connection.
#[derive(Clone)]
pub struct SqliteConnection {
    inner: Arc<Mutex<ConnGuard>>,
}

impl SqliteConnection {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        let api = load_api()?;
        let path_ref = path.as_ref();
        if path_ref != Path::new(":memory:") {
            if let Some(parent) = path_ref.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|e| {
                        format!("failed to create db dir '{}': {e}", parent.display())
                    })?;
                }
            }
        }
        let path_str = path_ref.to_string_lossy().into_owned();
        let c_path = CString::new(path_str.clone())
            .map_err(|_| format!("invalid SQLite path containing NUL: '{path_str}'"))?;

        let mut raw: *mut Sqlite3Raw = ptr::null_mut();
        let flags = SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_FULLMUTEX;
        let rc = unsafe { (api.open_v2)(c_path.as_ptr(), &mut raw, flags, ptr::null()) };
        if rc != SQLITE_OK {
            let msg = if !raw.is_null() {
                let err = unsafe {
                    CStr::from_ptr((api.errmsg)(raw))
                        .to_string_lossy()
                        .into_owned()
                };
                unsafe {
                    (api.close_v2)(raw);
                }
                err
            } else {
                format!("sqlite3_open_v2 failed with code {rc}")
            };
            return Err(msg);
        }

        unsafe {
            (api.busy_timeout)(raw, 5_000);
        }

        let conn = Self {
            inner: Arc::new(Mutex::new(ConnGuard { api, raw })),
        };
        conn.exec_batch(
            "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;",
        )?;
        Ok(conn)
    }

    pub fn sqlite_version() -> Result<String, String> {
        let api = load_api()?;
        let ptr = unsafe { (api.libversion)() };
        if ptr.is_null() {
            return Ok("unknown".to_string());
        }
        Ok(unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() })
    }

    /// Execute one or more semicolon-separated SQL statements without bound parameters.
    pub fn exec_batch(&self, sql: &str) -> Result<(), String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "sqlite mutex poisoned".to_string())?;
        let c_sql = CString::new(sql).map_err(|_| "SQL contains NUL byte".to_string())?;
        let mut err_ptr: *mut c_char = ptr::null_mut();
        let rc = unsafe {
            (guard.api.exec)(
                guard.raw,
                c_sql.as_ptr(),
                None,
                ptr::null_mut(),
                &mut err_ptr,
            )
        };
        if rc != SQLITE_OK {
            let msg = if !err_ptr.is_null() {
                let s = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
                unsafe {
                    (guard.api.free)(err_ptr as *mut c_void);
                }
                s
            } else {
                last_error(guard.api, guard.raw)
            };
            return Err(format!("SQLite exec error (rc={rc}): {msg}"));
        }
        Ok(())
    }

    /// Execute a single DML statement and return `(rows_affected, last_insert_rowid)`.
    pub fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<(usize, i64), String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "sqlite mutex poisoned".to_string())?;
        let stmt = prepare_and_bind(guard.api, guard.raw, sql, params)?;
        let rc = unsafe { (guard.api.step)(stmt.raw) };
        if rc != SQLITE_DONE && rc != SQLITE_ROW {
            return Err(format!(
                "SQLite step error (rc={rc}): {}",
                last_error(guard.api, guard.raw)
            ));
        }
        let changes = unsafe { (guard.api.changes)(guard.raw) } as usize;
        let last_id = unsafe { (guard.api.last_insert_rowid)(guard.raw) };
        Ok((changes, last_id))
    }

    /// Execute a SELECT query and collect all rows.
    pub fn query(&self, sql: &str, params: &[SqlValue]) -> Result<Vec<SqlRow>, String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "sqlite mutex poisoned".to_string())?;
        let stmt = prepare_and_bind(guard.api, guard.raw, sql, params)?;
        let col_count = unsafe { (guard.api.column_count)(stmt.raw) } as usize;
        let mut rows = Vec::new();
        loop {
            let rc = unsafe { (guard.api.step)(stmt.raw) };
            match rc {
                SQLITE_ROW => {
                    let mut cols = Vec::with_capacity(col_count);
                    for i in 0..col_count {
                        let ci = i as c_int;
                        let col_type = unsafe { (guard.api.column_type)(stmt.raw, ci) };
                        let val = match col_type {
                            SQLITE_NULL => SqlValue::Null,
                            SQLITE_INTEGER => {
                                SqlValue::Int(unsafe { (guard.api.column_int64)(stmt.raw, ci) })
                            }
                            SQLITE_FLOAT => {
                                SqlValue::Float(unsafe { (guard.api.column_double)(stmt.raw, ci) })
                            }
                            SQLITE_TEXT | SQLITE_BLOB => {
                                let ptr = unsafe { (guard.api.column_text)(stmt.raw, ci) };
                                let len =
                                    unsafe { (guard.api.column_bytes)(stmt.raw, ci) } as usize;
                                if ptr.is_null() || len == 0 {
                                    SqlValue::Text(String::new())
                                } else {
                                    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
                                    SqlValue::Text(String::from_utf8_lossy(bytes).into_owned())
                                }
                            }
                            _ => SqlValue::Null,
                        };
                        cols.push(val);
                    }
                    rows.push(SqlRow { cols });
                }
                SQLITE_DONE => break,
                other => {
                    return Err(format!(
                        "SQLite query error (rc={other}): {}",
                        last_error(guard.api, guard.raw)
                    ));
                }
            }
        }
        Ok(rows)
    }

    pub fn query_one(&self, sql: &str, params: &[SqlValue]) -> Result<Option<SqlRow>, String> {
        let mut rows = self.query(sql, params)?;
        if rows.is_empty() {
            Ok(None)
        } else {
            Ok(Some(rows.swap_remove(0)))
        }
    }

    /// Runs a closure inside an `BEGIN IMMEDIATE ... COMMIT` transaction (auto rollback on error).
    pub fn transaction<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&Self) -> Result<T, String>,
    {
        self.exec_batch("BEGIN IMMEDIATE;")?;
        match f(self) {
            Ok(val) => {
                self.exec_batch("COMMIT;")?;
                Ok(val)
            }
            Err(err) => {
                let _ = self.exec_batch("ROLLBACK;");
                Err(err)
            }
        }
    }
}

fn prepare_and_bind(
    api: &'static SqliteApi,
    db: *mut Sqlite3Raw,
    sql: &str,
    params: &[SqlValue],
) -> Result<StmtGuard, String> {
    let c_sql = CString::new(sql).map_err(|_| "SQL contains NUL byte".to_string())?;
    let mut stmt: *mut Sqlite3StmtRaw = ptr::null_mut();
    let rc = unsafe { (api.prepare_v2)(db, c_sql.as_ptr(), -1, &mut stmt, ptr::null_mut()) };
    if rc != SQLITE_OK || stmt.is_null() {
        return Err(format!(
            "SQLite prepare error (rc={rc}): {} [sql={sql}]",
            last_error(api, db)
        ));
    }
    let guard = StmtGuard { api, raw: stmt };

    for (idx, param) in params.iter().enumerate() {
        let pos = (idx + 1) as c_int;
        let bind_rc = match param {
            SqlValue::Null => unsafe { (api.bind_null)(guard.raw, pos) },
            SqlValue::Int(v) => unsafe { (api.bind_int64)(guard.raw, pos, *v) },
            SqlValue::Float(v) => unsafe { (api.bind_double)(guard.raw, pos, *v) },
            SqlValue::Text(s) => unsafe {
                (api.bind_text)(
                    guard.raw,
                    pos,
                    s.as_ptr() as *const c_char,
                    s.len() as c_int,
                    sqlite_transient(),
                )
            },
        };
        if bind_rc != SQLITE_OK {
            return Err(format!(
                "SQLite bind error at param {pos} (rc={bind_rc}): {}",
                last_error(api, db)
            ));
        }
    }

    Ok(guard)
}

fn last_error(api: &'static SqliteApi, db: *mut Sqlite3Raw) -> String {
    if db.is_null() {
        return "null sqlite handle".to_string();
    }
    let ptr = unsafe { (api.errmsg)(db) };
    if ptr.is_null() {
        "unknown sqlite error".to_string()
    } else {
        unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() }
    }
}
