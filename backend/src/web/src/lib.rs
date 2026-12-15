pub mod modules;
pub mod shared;

use axum::Router;
use axum::http::HeaderValue;
use modules::iam::repositories::IamRepository;
use modules::machines::repositories::MachineRepository;
use modules::nodes::repositories::NodeRepository;
use modules::notify::notifier::Notifier;
use modules::notify::repositories::NotifyRepository;
use modules::payments::Payments;
use modules::payments::gateway::PaymentGateways;
use modules::payments::repositories::PaymentRepository;
use modules::subscriptions::repositories::SubscriptionRepository;
use modules::system::repositories::{DashboardRepository, SyncLogRepository};
use modules::tickets::repositories::TicketRepository;
use shared::agent_hub::AgentHub;
use shared::security::LoginRateLimiter;
use shared::startup::env_bool;
use std::path::PathBuf;
use std::time::Duration;
use thorn_data::Database;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
pub struct AppState {
    /// The panel database; repositories hold their own clones.
    pub db: Database,
    pub machines: MachineRepository,
    pub nodes: NodeRepository,
    pub logs: SyncLogRepository,
    pub dashboard: DashboardRepository,
    pub iam: IamRepository,
    pub subscriptions: SubscriptionRepository,
    pub tickets: TicketRepository,
    pub payments: Payments,
    pub hub: AgentHub,
    pub trust_proxy: bool,
    pub allow_register: bool,
    pub login_limiter: LoginRateLimiter,
    pub notify: Notifier,
}

impl AppState {
    pub fn from_connection(conn: Database) -> Self {
        Self::with_options(
            conn,
            env_bool("THORN_TRUST_PROXY", false),
            env_bool("THORN_ALLOW_REGISTER", false),
        )
    }

    pub fn with_options(conn: Database, trust_proxy: bool, allow_register: bool) -> Self {
        Self {
            db: conn.clone(),
            machines: MachineRepository::new(conn.clone()),
            nodes: NodeRepository::new(conn.clone()),
            logs: SyncLogRepository::new(conn.clone()),
            dashboard: DashboardRepository::new(conn.clone()),
            iam: IamRepository::new(conn.clone()),
            subscriptions: SubscriptionRepository::new(conn.clone()),
            tickets: TicketRepository::new(conn.clone()),
            payments: Payments {
                gateways: PaymentGateways::new(modules::payments::providers::builtin()),
                settings: PaymentRepository::new(conn.clone()),
            },
            notify: Notifier::new(NotifyRepository::new(conn)),
            hub: AgentHub::new(),
            trust_proxy,
            allow_register,
            login_limiter: LoginRateLimiter::new(Duration::from_secs(60), 10),
        }
    }
}

pub fn build_router(state: AppState, static_dir: Option<PathBuf>) -> Router {
    let api_routes = Router::new()
        .merge(modules::agent::controller::routes())
        .merge(modules::iam::controller::routes())
        .merge(modules::system::controller::routes())
        .merge(modules::machines::controller::routes())
        .merge(modules::nodes::controller::routes())
        .merge(modules::subscriptions::controller::routes())
        .merge(modules::notify::controller::routes())
        .merge(modules::payments::controller::routes())
        .merge(modules::tickets::controller::routes())
        .with_state(state);

    let router = if let Some(dir) = static_dir {
        let index = dir.join("index.html");
        let static_service = ServeDir::new(dir).not_found_service(ServeFile::new(index));
        api_routes.fallback_service(static_service)
    } else if shared::embedded_frontend::IS_EMBEDDED {
        api_routes.fallback(shared::embedded_frontend::serve_embedded)
    } else {
        api_routes
    };

    let router = router.layer(axum::middleware::from_fn(shared::logging::http_access_log));

    if let Some(cors) = build_cors_layer() {
        router.layer(cors)
    } else {
        router
    }
}

/// Restricts CORS to explicitly configured `THORN_CORS_ORIGINS` (comma-separated, or `*` to opt-in).
/// When unset, no wildcard `Access-Control-Allow-Origin` header is emitted (same-origin by default).
fn build_cors_layer() -> Option<CorsLayer> {
    let raw = std::env::var("THORN_CORS_ORIGINS").ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "*" {
        return Some(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        );
    }
    let origins: Vec<HeaderValue> = trimmed
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| HeaderValue::from_str(s).ok())
        .collect();
    if origins.is_empty() {
        return None;
    }
    Some(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods(Any)
            .allow_headers(Any),
    )
}
