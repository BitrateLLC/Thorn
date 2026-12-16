//! `thorn-panel import-sqlite <file> [--replace]`: copies a SQLite panel database into
//! the PostgreSQL database at `THORN_DATABASE_URL`, for moving a panel from SQLite to
//! PostgreSQL.

use crate::shared::startup::redact_database_url;
use std::path::{Path, PathBuf};
use thorn_data::{Database, copy_sqlite_to_postgres};

pub const USAGE: &str = "\
Usage:
  thorn-panel                                start the panel
  thorn-panel import-sqlite <file> [--replace]
                                             copy a SQLite panel database into the
                                             PostgreSQL database at THORN_DATABASE_URL
  thorn-panel help                           show this text

import-sqlite expects an empty PostgreSQL database (or one the panel has only been
started on); --replace overwrites whatever it already holds. Stop the panel that uses
the SQLite file first. The SQLite file is upgraded to the current schema, never emptied.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportArgs {
    pub sqlite_path: PathBuf,
    pub replace: bool,
}

/// Parses the arguments after `import-sqlite`.
pub fn parse_args(args: &[String]) -> Result<ImportArgs, String> {
    let mut path = None;
    let mut replace = false;
    for arg in args {
        match arg.as_str() {
            "--replace" => replace = true,
            flag if flag.starts_with('-') => return Err(format!("unknown option '{flag}'")),
            file if path.is_none() => path = Some(PathBuf::from(file)),
            extra => return Err(format!("unexpected argument '{extra}'")),
        }
    }
    let sqlite_path = path.ok_or("import-sqlite needs the SQLite file to copy")?;
    Ok(ImportArgs {
        sqlite_path,
        replace,
    })
}

/// Runs the copy and returns a report to print.
pub fn run(args: &ImportArgs, database_url: Option<String>) -> Result<String, String> {
    let url = database_url
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .ok_or("set THORN_DATABASE_URL to the PostgreSQL database to copy into")?;
    if !Path::new(&args.sqlite_path).is_file() {
        return Err(format!(
            "SQLite file '{}' not found",
            args.sqlite_path.display()
        ));
    }

    // Prefer read-write so older SQLite files can be upgraded in place, but fall back to
    // read-only when the file (or its mount) is read-only and already on the latest schema.
    let src = match Database::open_sqlite(&args.sqlite_path) {
        Ok(db) => db,
        Err(rw_err) => Database::open_sqlite_readonly(&args.sqlite_path)
            .map_err(|_| rw_err)?,
    };
    let dst = Database::open_postgres(&url)?;
    let tables = copy_sqlite_to_postgres(&src, &dst, args.replace)?;

    let mut report = format!(
        "Copied {} → {} ({})\n\n",
        args.sqlite_path.display(),
        redact_database_url(&url),
        dst.version().unwrap_or_else(|_| "PostgreSQL".into()),
    );
    for t in &tables {
        report.push_str(&format!("  {:<30} {:>9} rows\n", t.table, t.rows));
    }
    let total: u64 = tables.iter().map(|t| t.rows).sum();
    report.push_str(&format!(
        "\n{total} rows in {} tables. Start the panel with THORN_DB_TYPE=postgres and the same THORN_DATABASE_URL.",
        tables.len()
    ));
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn import_arguments_are_a_file_and_an_optional_replace() {
        assert_eq!(
            parse_args(&args(&["/data/thorn.db"])).unwrap(),
            ImportArgs {
                sqlite_path: "/data/thorn.db".into(),
                replace: false
            }
        );
        assert!(parse_args(&args(&["--replace", "a.db"])).unwrap().replace);
        assert!(parse_args(&args(&[])).is_err());
        assert!(parse_args(&args(&["a.db", "b.db"])).is_err());
        assert!(parse_args(&args(&["a.db", "--force"])).is_err());
    }

    #[test]
    fn import_needs_a_target_and_an_existing_file() {
        let a = parse_args(&args(&["/nonexistent/thorn.db"])).unwrap();
        assert!(run(&a, None).unwrap_err().contains("THORN_DATABASE_URL"));
        assert!(
            run(&a, Some("postgres://x@127.0.0.1:1/x".into()))
                .unwrap_err()
                .contains("not found")
        );
    }
}
