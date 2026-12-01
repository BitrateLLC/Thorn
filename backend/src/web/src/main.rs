use std::net::SocketAddr;
use thorn_data::{SqliteConnection, run_migrations};
use thorn_web::shared::logging::{LogConfig, init_logging};
use thorn_web::shared::startup::PanelConfig;
use thorn_web::{AppState, build_router};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let log_cfg = LogConfig::from_env();
    let _log_guard = init_logging(&log_cfg)?;

    let cfg = PanelConfig::from_env();
    let sqlite_ver = SqliteConnection::sqlite_version()?;
    tracing::info!(
        event = "server.db_open",
        sqlite_version = %sqlite_ver,
        db_path = %cfg.db_path.display(),
        log_format = ?log_cfg.format,
        log_dir = ?log_cfg.dir,
        "opening SQLite database"
    );

    let conn = SqliteConnection::open(&cfg.db_path)?;
    let applied = run_migrations(&conn)?;
    tracing::info!(
        event = "server.migrations_ready",
        migrations = applied.len(),
        "database migrations up to date"
    );

    let state = AppState::with_options(conn, cfg.trust_proxy, cfg.allow_register);
    let _ = thorn_web::modules::iam::features::bootstrap_default_admin(&state)
        .map_err(|e| format!("failed to bootstrap initial administrator: {e}"))?;
    let app = build_router(state, cfg.static_dir.clone());
    let listener = tokio::net::TcpListener::bind(&cfg.bind).await?;
    tracing::info!(
        event = "server.listening",
        bind = %cfg.bind,
        ws_endpoint = format!("ws://{}/api/v1/agent/ws", cfg.bind),
        embedded_frontend = thorn_web::shared::embedded_frontend::IS_EMBEDDED,
        static_dir = ?cfg.static_dir,
        trust_proxy = cfg.trust_proxy,
        allow_register = cfg.allow_register,
        "Thorn panel server listening"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;

    Ok(())
}
