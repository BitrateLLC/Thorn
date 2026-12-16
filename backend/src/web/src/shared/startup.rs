use std::path::PathBuf;
use thorn_data::DbConfig;

#[derive(Debug, Clone)]
pub struct PanelConfig {
    pub bind: String,
    pub database: DbConfig,
    pub static_dir: Option<PathBuf>,
    pub trust_proxy: bool,
    pub allow_register: bool,
}

impl PanelConfig {
    pub fn from_env() -> Result<Self, String> {
        let bind = std::env::var("THORN_BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
        let database = database_from_env(|key| std::env::var(key).ok())?;
        let static_dir = std::env::var("THORN_STATIC_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let trust_proxy = env_bool("THORN_TRUST_PROXY", false);
        let allow_register = env_bool("THORN_ALLOW_REGISTER", false);

        Ok(Self {
            bind,
            database,
            static_dir,
            trust_proxy,
            allow_register,
        })
    }
}

/// Picks the database from `THORN_DB_TYPE`:
///
/// * `sqlite` (default): file at `THORN_DB_PATH` (default `data/thorn.db`).
/// * `postgres` / `postgresql` / `pg`: server at `THORN_DATABASE_URL`, e.g.
///   `postgres://thorn:secret@db:5432/thorn`.
pub fn database_from_env(var: impl Fn(&str) -> Option<String>) -> Result<DbConfig, String> {
    let var = |key: &str| {
        var(key)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let kind = var("THORN_DB_TYPE").unwrap_or_else(|| "sqlite".into());
    match kind.to_ascii_lowercase().as_str() {
        "sqlite" | "sqlite3" => Ok(DbConfig::Sqlite {
            path: var("THORN_DB_PATH")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("data/thorn.db")),
        }),
        "postgres" | "postgresql" | "pg" => match var("THORN_DATABASE_URL") {
            Some(url) => Ok(DbConfig::Postgres { url }),
            None => Err("THORN_DB_TYPE=postgres needs THORN_DATABASE_URL, \
                 e.g. postgres://thorn:secret@db:5432/thorn"
                .into()),
        },
        other => Err(format!(
            "unknown THORN_DB_TYPE '{other}'; use sqlite or postgres"
        )),
    }
}

/// The connection string with its password masked, for logs.
///
/// Handles URI syntax (`postgres://user:pass@host/db`, including passwords with `@` and
/// `?password=...` query parameters) as well as libpq key-value syntax
/// (`host=db user=thorn password=secret dbname=thorn`).
pub fn redact_database_url(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(authority_end);
        let redacted_authority = match authority.rsplit_once('@') {
            Some((userinfo, host)) => match userinfo.split_once(':') {
                Some((user, _)) => format!("{user}:***@{host}"),
                None => authority.to_string(),
            },
            None => authority.to_string(),
        };
        let redacted_tail = redact_query_password(tail);
        return format!("{scheme}://{redacted_authority}{redacted_tail}");
    }
    redact_kv_password(url)
}

fn redact_query_password(tail: &str) -> String {
    let Some(q) = tail.find('?') else {
        return tail.to_string();
    };
    let (path, rest) = tail.split_at(q + 1);
    let (query, frag) = match rest.find('#') {
        Some(idx) => rest.split_at(idx),
        None => (rest, ""),
    };
    let params: Vec<String> = query
        .split('&')
        .map(|part| match part.split_once('=') {
            Some((k, _)) if k.eq_ignore_ascii_case("password") => format!("{k}=***"),
            _ => part.to_string(),
        })
        .collect();
    format!("{path}{}{frag}", params.join("&"))
}

fn redact_kv_password(conn: &str) -> String {
    let bytes = conn.as_bytes();
    let mut out = String::with_capacity(conn.len());
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            out.push(bytes[i] as char);
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key = &conn[key_start..i];
        out.push_str(key);
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            out.push(bytes[i] as char);
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        out.push('=');
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            out.push(bytes[i] as char);
            i += 1;
        }
        let val_start = i;
        if i < bytes.len() && bytes[i] == b'\'' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else if bytes[i] == b'\'' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
        } else {
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        }
        if key.eq_ignore_ascii_case("password") {
            out.push_str("***");
        } else {
            out.push_str(&conn[val_start..i]);
        }
    }
    out
}

pub fn env_bool(key: &str, default: bool) -> bool {
    match std::env::var(key) {
        Ok(val) => match val.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        Err(_) => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn pick(vars: &[(&str, &str)]) -> Result<DbConfig, String> {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        database_from_env(|k| vars.get(k).cloned())
    }

    #[test]
    fn database_type_comes_from_the_environment() {
        assert_eq!(
            pick(&[]).unwrap(),
            DbConfig::Sqlite {
                path: "data/thorn.db".into()
            }
        );
        assert_eq!(
            pick(&[("THORN_DB_TYPE", "SQLite"), ("THORN_DB_PATH", "/data/x.db")]).unwrap(),
            DbConfig::Sqlite {
                path: "/data/x.db".into()
            }
        );
        let url = "postgres://thorn:pw@db:5432/thorn";
        assert_eq!(
            pick(&[("THORN_DB_TYPE", "postgres"), ("THORN_DATABASE_URL", url)]).unwrap(),
            DbConfig::Postgres { url: url.into() }
        );
        assert!(
            pick(&[("THORN_DB_TYPE", "pg")])
                .unwrap_err()
                .contains("THORN_DATABASE_URL")
        );
        assert!(pick(&[("THORN_DB_TYPE", "mysql")]).is_err());
    }

    #[test]
    fn database_url_password_is_masked() {
        assert_eq!(
            redact_database_url("postgres://thorn:s3cr3t@db:5432/thorn?sslmode=disable"),
            "postgres://thorn:***@db:5432/thorn?sslmode=disable"
        );
        assert_eq!(
            redact_database_url("postgres://thorn:p@ss:w@rd@db:5432/thorn"),
            "postgres://thorn:***@db:5432/thorn"
        );
        assert_eq!(
            redact_database_url("postgres://db:5432/thorn?application_name=a:b@c"),
            "postgres://db:5432/thorn?application_name=a:b@c"
        );
        assert_eq!(
            redact_database_url("postgres://thorn@db:5432/thorn?sslmode=require&password=s3cr3t"),
            "postgres://thorn@db:5432/thorn?sslmode=require&password=***"
        );
        assert_eq!(
            redact_database_url("host=db user=thorn password=s3cr3t dbname=thorn"),
            "host=db user=thorn password=*** dbname=thorn"
        );
        assert_eq!(
            redact_database_url("host=db user=thorn password='my \\'secret\\' pass' dbname=thorn"),
            "host=db user=thorn password=*** dbname=thorn"
        );
        assert_eq!(
            redact_database_url("postgres://db/thorn"),
            "postgres://db/thorn"
        );
    }
}
