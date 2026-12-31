use std::net::SocketAddr;
use thorn_data::{Database, DbConfig, run_migrations};
use thorn_web::shared::import_sqlite;
use thorn_web::shared::logging::{LogConfig, init_logging};
use thorn_web::shared::startup::PanelConfig;
use thorn_web::shared::startup::redact_database_url;
use thorn_web::{AppState, build_router};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("help" | "-h" | "--help") => {
            println!("{}", import_sqlite::USAGE);
            return Ok(());
        }
        Some(other) if other != "import-sqlite" => {
            eprintln!(
                "error: unknown command '{other}'\n\n{}",
                import_sqlite::USAGE
            );
            std::process::exit(2);
        }
        _ => {}
    }

    // Mail, Telegram and PostgreSQL TLS use rustls; make ring the process-wide crypto provider.
    let _ = thorn_web::modules::notify::telegram::crypto_provider().install_default();

    let log_cfg = LogConfig::from_env();
    let _log_guard = init_logging(&log_cfg)?;

    if args.first().map(String::as_str) == Some("import-sqlite") {
        let import = import_sqlite::parse_args(&args[1..]).unwrap_or_else(|e| {
            eprintln!("error: {e}\n\n{}", import_sqlite::USAGE);
            std::process::exit(2);
        });
        match import_sqlite::run(&import, std::env::var("THORN_DATABASE_URL").ok()) {
            Ok(report) => println!("{report}"),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    let cfg = PanelConfig::from_env()?;
    let target = match &cfg.database {
        DbConfig::Sqlite { path } => path.display().to_string(),
        DbConfig::Postgres { url } => redact_database_url(url),
    };
    let conn = Database::open(&cfg.database)?;
    tracing::info!(
        event = "server.db_open",
        database = %conn.version().unwrap_or_else(|_| conn.kind().as_str().into()),
        target = %target,
        log_format = ?log_cfg.format,
        log_dir = ?log_cfg.dir,
        "database opened"
    );
    let applied = run_migrations(&conn)?;
    tracing::info!(
        event = "server.migrations_ready",
        migrations = applied.len(),
        "database migrations up to date"
    );

    let mut state = AppState::with_options(conn, cfg.trust_proxy, cfg.allow_register);
    let _ = thorn_web::modules::iam::features::bootstrap_default_admin(&state)
        .map_err(|e| format!("failed to bootstrap initial administrator: {e}"))?;
    state
        .guard_setup()
        .map_err(|e| format!("failed to prepare first-run setup: {e}"))?;
    thorn_web::modules::iam::features::sync_admin_groups(&state)
        .map_err(|e| format!("failed to sync admin groups: {e}"))?;

    // Background reaper: every 60s mark expired subscriptions, evict them from online Rose agents, and
    // start traffic over where a reset is due.
    let reaper_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            interval.tick().await;
            match reaper_state.subscriptions.expire_due_subscriptions() {
                Ok(expired) if expired > 0 => {
                    tracing::info!(
                        event = "subscriptions.expired_reaped",
                        count = expired,
                        "reaped expired subscriptions; syncing online agents"
                    );
                    reaper_state.sync.changed("periodic expiry reaper");
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(error = %err, "periodic subscription expiry reaper failed");
                }
            }
            match reaper_state.subscriptions.reset_due_traffic() {
                Ok(0) => {}
                Ok(count) => {
                    tracing::info!(
                        event = "subscriptions.traffic_reset",
                        count,
                        "traffic reset"
                    );
                    reaper_state.sync.changed("periodic traffic reset");
                }
                Err(err) => tracing::warn!(error = %err, "periodic traffic reset failed"),
            }
        }
    });

    // Subscription expiry reminders by mail; each subscription once per end date.
    let reminder_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(600));
        loop {
            interval.tick().await;
            reminder_state.notify.send_expiry_reminders().await;
        }
    });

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
