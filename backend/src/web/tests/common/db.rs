//! Databases for tests.

use thorn_data::Database;

/// A fresh, empty database for one test: in-memory SQLite, or — when
/// `THORN_TEST_DATABASE_URL` is set — a new schema of its own on that PostgreSQL server,
/// so the whole suite can run against either engine.
pub fn test_db() -> Database {
    test_pg().unwrap_or_else(|| Database::open_sqlite(":memory:").expect("open in-memory sqlite"))
}

/// A new, empty schema on the PostgreSQL server at `THORN_TEST_DATABASE_URL`, if set.
pub fn test_pg() -> Option<Database> {
    let url = std::env::var("THORN_TEST_DATABASE_URL")
        .ok()
        .filter(|u| !u.is_empty())?;
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let schema = format!(
        "t_{}_{}_{}",
        std::process::id(),
        chrono::Utc::now().timestamp_micros(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    Database::open_postgres(&url)
        .expect("open postgres")
        .exec_batch(&format!("CREATE SCHEMA {schema}"))
        .expect("create test schema");
    let sep = if url.contains('?') { '&' } else { '?' };
    Some(
        Database::open_postgres(&format!("{url}{sep}options=-csearch_path%3D{schema}"))
            .expect("open postgres test schema"),
    )
}
