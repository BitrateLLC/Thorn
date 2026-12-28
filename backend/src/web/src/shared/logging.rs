//! Structured logging initialization (`compact` / `json`, stdout + optional daily rolling file)
//! and HTTP request tracing middleware with `X-Request-Id`.

use axum::extract::Request;
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use tracing::Instrument;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

static REQUEST_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Compact,
    Json,
}

#[derive(Debug, Clone)]
pub struct LogConfig {
    pub filter: String,
    pub format: LogFormat,
    pub dir: Option<PathBuf>,
    pub file_prefix: String,
}

impl LogConfig {
    pub fn from_env() -> Self {
        let filter = std::env::var("RUST_LOG")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "thorn_web=info,thorn_data=info,tower_http=warn".to_string());

        let format = match std::env::var("THORN_LOG_FORMAT")
            .unwrap_or_else(|_| "compact".to_string())
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "json" => LogFormat::Json,
            _ => LogFormat::Compact,
        };

        let dir = std::env::var("THORN_LOG_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);

        let file_prefix = std::env::var("THORN_LOG_FILE_PREFIX")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "thorn.log".to_string());

        Self {
            filter,
            format,
            dir,
            file_prefix,
        }
    }
}

/// Guard keeping the background non-blocking file logger alive until process exit.
pub struct LogGuard {
    _file_guard: Option<WorkerGuard>,
}

/// Initializes global structured logging from environment variables.
pub fn init_logging(cfg: &LogConfig) -> Result<LogGuard, String> {
    let env_filter = EnvFilter::try_new(&cfg.filter)
        .map_err(|e| format!("invalid RUST_LOG '{}': {e}", cfg.filter))?;

    let (file_writer, file_guard) = if let Some(dir) = &cfg.dir {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("failed to create THORN_LOG_DIR '{}': {e}", dir.display()))?;
        let appender = tracing_appender::rolling::daily(dir, &cfg.file_prefix);
        let (nb, guard) = tracing_appender::non_blocking(appender);
        (Some(nb), Some(guard))
    } else {
        (None, None)
    };

    match cfg.format {
        LogFormat::Json => {
            let stdout_layer = tracing_subscriber::fmt::layer()
                .json()
                .flatten_event(true)
                .with_current_span(true)
                .with_span_list(false)
                .with_target(true);

            let file_layer = file_writer.map(|w| {
                tracing_subscriber::fmt::layer()
                    .json()
                    .flatten_event(true)
                    .with_current_span(true)
                    .with_span_list(false)
                    .with_target(true)
                    .with_ansi(false)
                    .with_writer(w)
            });

            tracing_subscriber::registry()
                .with(env_filter)
                .with(stdout_layer)
                .with(file_layer)
                .try_init()
                .map_err(|e| format!("failed to initialize JSON logger: {e}"))?;
        }
        LogFormat::Compact => {
            let stdout_layer = tracing_subscriber::fmt::layer().compact().with_target(true);

            let file_layer = file_writer.map(|w| {
                tracing_subscriber::fmt::layer()
                    .compact()
                    .with_target(true)
                    .with_ansi(false)
                    .with_writer(w)
            });

            tracing_subscriber::registry()
                .with(env_filter)
                .with(stdout_layer)
                .with(file_layer)
                .try_init()
                .map_err(|e| format!("failed to initialize compact logger: {e}"))?;
        }
    }

    Ok(LogGuard {
        _file_guard: file_guard,
    })
}

/// The path as it is logged: the token of a subscription link is a credential (whoever
/// has it pulls that subscription), so it is replaced.
fn loggable_path(path: &str) -> String {
    for prefix in [
        "/sub/",
        "/api/v1/sub/",
        "/unsubscribe/",
        "/api/v1/idc/console/",
        "/api/v1/idc/agent/console/",
        "/api/v1/public/mail/unsubscribe/",
        "/api/v1/public/mail/subscribers/",
    ] {
        if let Some(rest) = path.strip_prefix(prefix)
            && !rest.is_empty()
        {
            return format!("{prefix}[token]");
        }
    }
    path.to_owned()
}

/// Axum middleware assigning `X-Request-Id` and emitting structured HTTP access logs.
pub async fn http_access_log(req: Request, next: Next) -> Response {
    let seq = REQUEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let request_id = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("req-{seq:06}"));

    let method = req.method().as_str().to_owned();
    let path = loggable_path(req.uri().path());
    let is_static_asset = path.starts_with("/assets/") || path == "/favicon.ico";

    let span = tracing::info_span!(
        "http",
        request_id = %request_id,
        method = %method,
        path = %path,
    );

    let started = Instant::now();
    let mut response = next.run(req).instrument(span.clone()).await;
    let latency_ms = started.elapsed().as_millis() as u64;
    let status = response.status().as_u16();

    if let Ok(val) = HeaderValue::from_str(&request_id) {
        response.headers_mut().insert("x-request-id", val);
    }

    let _enter = span.enter();
    if status >= 500 {
        tracing::error!(
            event = "http.request",
            status,
            latency_ms,
            "request failed with server error"
        );
    } else if status >= 400 {
        tracing::warn!(
            event = "http.request",
            status,
            latency_ms,
            "request rejected with client error"
        );
    } else if is_static_asset {
        tracing::debug!(
            event = "http.request",
            status,
            latency_ms,
            "served static asset"
        );
    } else {
        tracing::info!(
            event = "http.request",
            status,
            latency_ms,
            "request completed"
        );
    }

    response
}

#[cfg(test)]
mod tests {
    use super::loggable_path;

    #[test]
    fn tokens_stay_out_of_the_log() {
        assert_eq!(loggable_path("/unsubscribe/abc"), "/unsubscribe/[token]");
        assert_eq!(loggable_path("/sub/abcDEF123"), "/sub/[token]");
        assert_eq!(
            loggable_path("/api/v1/sub/abcDEF123"),
            "/api/v1/sub/[token]"
        );
        assert_eq!(loggable_path("/sub/abc/extra"), "/sub/[token]");
        assert_eq!(loggable_path("/api/v1/users/7"), "/api/v1/users/7");
        assert_eq!(loggable_path("/sub/"), "/sub/");
    }
}
