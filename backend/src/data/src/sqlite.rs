//! Zero-C-compiler SQLite 3 driver backed by dynamic loading of the host OS SQLite
//! shared library (`winsqlite3.dll` / `sqlite3.dll` on Windows, `libsqlite3.so.0` on
//! Linux, `libsqlite3.dylib` on macOS).

use crate::db::{SqlRow, SqlValue};

use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;

const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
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
        if let Ok(custom) = std::env::var("THORN_SQLITE_LIB")
            && !custom.trim().is_empty()
        {
            candidates.push(custom);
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

/// SQLite has no schemas, so the `idc` one is a file of its own next to the main one:
/// `thorn.db` and `thorn-idc.db`. `None` for a database in memory.
fn idc_path(main: &Path) -> Option<PathBuf> {
    if main == Path::new(":memory:") {
        return None;
    }
    let mut name = main.file_stem().unwrap_or_default().to_os_string();
    name.push("-idc");
    if let Some(ext) = main.extension() {
        name.push(".");
        name.push(ext);
    }
    Some(main.with_file_name(name))
}

/// Thread-safe handle to a SQLite database connection.
#[derive(Clone)]
pub(crate) struct SqliteConn {
    inner: Arc<Mutex<ConnGuard>>,
    readonly: bool,
}

impl SqliteConn {
    pub(crate) fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::open_with_mode(path, false)
    }

    pub(crate) fn open_readonly(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::open_with_mode(path, true)
    }

    pub(crate) fn is_readonly(&self) -> bool {
        self.readonly
    }

    fn open_with_mode(path: impl AsRef<Path>, readonly: bool) -> Result<Self, String> {
        let api = load_api()?;
        let path_ref = path.as_ref();
        if !readonly
            && path_ref != Path::new(":memory:")
            && let Some(parent) = path_ref.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create db dir '{}': {e}", parent.display()))?;
        }
        let path_str = path_ref.to_string_lossy().into_owned();
        let c_path = CString::new(path_str.clone())
            .map_err(|_| format!("invalid SQLite path containing NUL: '{path_str}'"))?;

        let mut raw: *mut Sqlite3Raw = ptr::null_mut();
        let flags = if readonly {
            SQLITE_OPEN_READONLY | SQLITE_OPEN_FULLMUTEX
        } else {
            SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_FULLMUTEX
        };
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
            readonly,
        };
        let idc = idc_path(path_ref)
            .filter(|p| !readonly || p.exists())
            .map_or(":memory:".into(), |p| p.to_string_lossy().into_owned());
        conn.exec_batch(&format!(
            "ATTACH DATABASE '{}' AS idc;",
            idc.replace('\'', "''")
        ))?;
        if readonly {
            conn.exec_batch("PRAGMA foreign_keys = ON; PRAGMA query_only = ON;")?;
        } else {
            conn.exec_batch(
                "PRAGMA main.journal_mode = WAL; PRAGMA idc.journal_mode = WAL;
                 PRAGMA main.synchronous = NORMAL; PRAGMA idc.synchronous = NORMAL;
                 PRAGMA foreign_keys = ON;",
            )?;
        }
        Ok(conn)
    }

    pub(crate) fn sqlite_version() -> Result<String, String> {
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
        exec_batch_locked(&guard, sql)
    }

    /// Execute a single DML statement and return `(rows_affected, last_insert_rowid)`.
    pub fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<(usize, i64), String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "sqlite mutex poisoned".to_string())?;
        execute_locked(&guard, sql, params)
    }

    /// Execute a SELECT query and collect all rows.
    pub fn query(&self, sql: &str, params: &[SqlValue]) -> Result<Vec<SqlRow>, String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "sqlite mutex poisoned".to_string())?;
        query_locked(&guard, sql, params)
    }

    pub fn query_one(&self, sql: &str, params: &[SqlValue]) -> Result<Option<SqlRow>, String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "sqlite mutex poisoned".to_string())?;
        query_one_locked(&guard, sql, params)
    }

    /// Runs a closure inside an exclusive `BEGIN IMMEDIATE ... COMMIT` transaction.
    ///
    /// Holds the connection mutex continuously from `BEGIN IMMEDIATE` through `COMMIT` or
    /// `ROLLBACK`, preventing concurrent writes on cloned handles from interleaving into
    /// this transaction or triggering nested-transaction errors.
    pub fn transaction<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&SqliteTx<'_>) -> Result<T, String>,
    {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "sqlite mutex poisoned".to_string())?;
        let tx = SqliteTx { guard };
        tx.exec_batch(if self.readonly {
            "BEGIN;"
        } else {
            "BEGIN IMMEDIATE;"
        })?;
        match f(&tx) {
            Ok(val) => {
                if let Err(commit_err) = tx.exec_batch("COMMIT;") {
                    let _ = tx.exec_batch("ROLLBACK;");
                    return Err(commit_err);
                }
                Ok(val)
            }
            Err(err) => {
                let _ = tx.exec_batch("ROLLBACK;");
                Err(err)
            }
        }
    }
}

/// Exclusive handle to an active SQLite transaction (holds the connection lock until drop).
pub(crate) struct SqliteTx<'a> {
    guard: MutexGuard<'a, ConnGuard>,
}

impl SqliteTx<'_> {
    pub fn exec_batch(&self, sql: &str) -> Result<(), String> {
        exec_batch_locked(&self.guard, sql)
    }

    pub fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<(usize, i64), String> {
        execute_locked(&self.guard, sql, params)
    }

    pub fn query(&self, sql: &str, params: &[SqlValue]) -> Result<Vec<SqlRow>, String> {
        query_locked(&self.guard, sql, params)
    }

    pub fn query_one(&self, sql: &str, params: &[SqlValue]) -> Result<Option<SqlRow>, String> {
        query_one_locked(&self.guard, sql, params)
    }
}

fn exec_batch_locked(guard: &ConnGuard, sql: &str) -> Result<(), String> {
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

fn execute_locked(
    guard: &ConnGuard,
    sql: &str,
    params: &[SqlValue],
) -> Result<(usize, i64), String> {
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

fn query_locked(guard: &ConnGuard, sql: &str, params: &[SqlValue]) -> Result<Vec<SqlRow>, String> {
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
                            let len = unsafe { (guard.api.column_bytes)(stmt.raw, ci) } as usize;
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
                rows.push(SqlRow::new(cols));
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

fn query_one_locked(
    guard: &ConnGuard,
    sql: &str,
    params: &[SqlValue],
) -> Result<Option<SqlRow>, String> {
    let mut rows = query_locked(guard, sql, params)?;
    if rows.is_empty() {
        Ok(None)
    } else {
        Ok(Some(rows.swap_remove(0)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn concurrent_transaction_rollback_does_not_revert_independent_write() {
        let conn = SqliteConn::open(":memory:").expect("open sqlite");
        conn.exec_batch("CREATE TABLE items (name TEXT NOT NULL);")
            .expect("create table");

        let (entered_tx, entered_rx) = mpsc::channel();
        let conn_a = conn.clone();
        let conn_b = conn.clone();

        let thread_a = std::thread::spawn(move || {
            let res: Result<(), String> = conn_a.transaction(|tx| {
                tx.execute(
                    "INSERT INTO items (name) VALUES (?1)",
                    &[SqlValue::from("rolled_back")],
                )?;
                let _ = entered_tx.send(());
                std::thread::sleep(Duration::from_millis(80));
                Err("intentional rollback".to_string())
            });
            assert!(res.is_err());
        });

        entered_rx.recv().expect("thread A entered transaction");

        let thread_b = std::thread::spawn(move || {
            let (changes, _) = conn_b
                .execute(
                    "INSERT INTO items (name) VALUES (?1)",
                    &[SqlValue::from("committed")],
                )
                .expect("independent write succeeds");
            assert_eq!(changes, 1);
        });

        thread_a.join().expect("join A");
        thread_b.join().expect("join B");

        let rows = conn
            .query("SELECT name FROM items ORDER BY name ASC", &[])
            .expect("query items");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get_string(0).unwrap(), "committed");
    }

    #[test]
    fn readonly_connection_reads_inside_transaction_and_refuses_writes() {
        let dir = std::env::temp_dir().join(format!(
            "thorn-sqlite-ro-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.db");

        {
            let rw = SqliteConn::open(&path).unwrap();
            rw.exec_batch("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL);")
                .unwrap();
            rw.execute(
                "INSERT INTO items (name) VALUES (?1)",
                &[SqlValue::from("ok")],
            )
            .unwrap();
        }

        let ro = SqliteConn::open_readonly(&path).unwrap();
        assert!(ro.is_readonly());
        let name = ro
            .transaction(|tx| {
                let row = tx
                    .query_one("SELECT name FROM items WHERE id = 1", &[])?
                    .unwrap();
                row.get_string(0)
            })
            .unwrap();
        assert_eq!(name, "ok");
        assert!(
            ro.execute(
                "INSERT INTO items (name) VALUES (?1)",
                &[SqlValue::from("nope")]
            )
            .is_err()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
