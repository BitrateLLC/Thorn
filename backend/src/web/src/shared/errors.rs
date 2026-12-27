use super::response;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use std::fmt;

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    TooManyRequests(String),
    Internal(String),
}

impl AppError {
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::BadRequest(msg.into())
    }

    pub fn unauthorized(msg: impl Into<String>) -> Self {
        Self::Unauthorized(msg.into())
    }

    pub fn forbidden(msg: impl Into<String>) -> Self {
        Self::Forbidden(msg.into())
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }

    pub fn conflict(msg: impl Into<String>) -> Self {
        Self::Conflict(msg.into())
    }

    pub fn too_many_requests(msg: impl Into<String>) -> Self {
        Self::TooManyRequests(msg.into())
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }

    pub fn from_db(err: String) -> Self {
        // SQLite: "UNIQUE constraint failed: ..."; PostgreSQL: unique_violation (23505).
        if err.contains("UNIQUE constraint failed") || err.contains("(23505)") {
            Self::Conflict(err)
        } else {
            Self::Internal(err)
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest(m)
            | Self::Unauthorized(m)
            | Self::Forbidden(m)
            | Self::NotFound(m)
            | Self::Conflict(m)
            | Self::TooManyRequests(m)
            | Self::Internal(m) => write!(f, "{m}"),
        }
    }
}

/// Database errors name tables, columns and values; those stay in the server's log.
fn public_message(msg: String, instead: &str) -> String {
    let from_db = ["SQLite", "PostgreSQL"].iter().any(|p| msg.starts_with(p));
    if from_db || msg.contains(" [sql=") {
        instead.to_string()
    } else {
        msg
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            Self::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            Self::Unauthorized(m) => (StatusCode::UNAUTHORIZED, m),
            Self::Forbidden(m) => (StatusCode::FORBIDDEN, m),
            Self::NotFound(m) => (StatusCode::NOT_FOUND, m),
            Self::Conflict(m) => (
                StatusCode::CONFLICT,
                public_message(m, "和已有的数据重复了"),
            ),
            Self::TooManyRequests(m) => (StatusCode::TOO_MANY_REQUESTS, m),
            Self::Internal(m) => {
                tracing::error!(error = %m, "internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    public_message(m, "数据库出错，请查看服务端日志"),
                )
            }
        };
        response::error(status, msg)
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_violations_become_conflicts_on_both_engines() {
        let sqlite = "SQLite step error (rc=19): UNIQUE constraint failed: machines.machine_id";
        let postgres = "PostgreSQL error: duplicate key value violates unique constraint \
                        \"machines_machine_id_key\" (23505): Key (machine_id)=(hk) already exists.";
        assert!(matches!(
            AppError::from_db(sqlite.into()),
            AppError::Conflict(_)
        ));
        assert!(matches!(
            AppError::from_db(postgres.into()),
            AppError::Conflict(_)
        ));
        assert!(matches!(
            AppError::from_db("disk I/O error".into()),
            AppError::Internal(_)
        ));
    }

    #[test]
    fn database_errors_are_not_shown() {
        for raw in [
            "PostgreSQL error: duplicate key (23505) [sql=INSERT INTO users VALUES ($1)]",
            "SQLite step error (rc=19): UNIQUE constraint failed: machines.machine_id",
        ] {
            assert_eq!(public_message(raw.into(), "sorry"), "sorry");
        }
        assert_eq!(public_message("plain error".into(), "sorry"), "plain error");
    }
}
