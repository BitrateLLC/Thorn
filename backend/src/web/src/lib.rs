pub mod modules;
pub mod shared;

use axum::Router;
use axum::http::{HeaderMap, HeaderValue, Uri};
use modules::announcements::repositories::AnnouncementRepository;
use modules::faqs::repositories::FaqRepository;
use modules::iam::repositories::IamRepository;
use modules::idc::Idc;
use modules::machines::repositories::MachineRepository;
use modules::mail::outbox::Outbox;
use modules::mail::repositories::MailRepository;
use modules::nodes::repositories::NodeRepository;
use modules::notify::notifier::Notifier;
use modules::notify::repositories::NotifyRepository;
use modules::payments::Payments;
use modules::payments::gateway::PaymentGateways;
use modules::payments::repositories::PaymentRepository;
use modules::signin::Signin;
use modules::subscriptions::repositories::SubscriptionRepository;
use modules::system::repositories::{
    DashboardRepository, SiteSettingsRepository, SyncLogRepository,
};
use modules::tickets::repositories::TicketRepository;
use modules::turnstile::Turnstile;
use modules::upgrades::Upgrades;
use shared::agent_hub::AgentHub;
use shared::errors::AppResult;
use shared::live::Live;
use shared::security::AttemptLimiter;
use shared::startup::env_bool;
use shared::sync_queue::SyncQueue;
use std::path::PathBuf;
use std::time::Duration;
use thorn_data::Database;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

/// Agents ping every 25 s and report every 30 s, so this is three missed pings in a row.
const AGENT_IDLE_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Clone)]
pub struct AppState {
    /// The panel database; repositories hold their own clones.
    pub db: Database,
    pub machines: MachineRepository,
    pub nodes: NodeRepository,
    pub logs: SyncLogRepository,
    pub dashboard: DashboardRepository,
    pub site: SiteSettingsRepository,
    pub iam: IamRepository,
    pub subscriptions: SubscriptionRepository,
    pub tickets: TicketRepository,
    pub faqs: FaqRepository,
    pub announcements: AnnouncementRepository,
    /// Sends and logs mails.
    pub mail: Outbox,
    pub payments: Payments,
    pub hub: AgentHub,
    /// Tells open admin pages what changed.
    pub live: Live,
    /// Changes that agents have yet to hear about; see [`modules::delivery`].
    pub sync: SyncQueue,
    pub trust_proxy: bool,
    /// `THORN_ALLOW_REGISTER`; see [`AppState::registration_open`] for what applies.
    pub allow_register: bool,
    pub login_limiter: AttemptLimiter,
    /// Failed logins per address, whatever the username.
    pub login_ip_limiter: AttemptLimiter,
    /// Accounts registered per address.
    pub register_limiter: AttemptLimiter,
    /// Accounts registered through a proxy the panel was not told to trust, all together.
    pub register_proxied_limiter: AttemptLimiter,
    /// What first-run setup must present: `THORN_SETUP_TOKEN` or, once
    /// [`AppState::guard_setup`] ran, one of the panel's own.
    pub setup_token: Option<String>,
    /// Wrong gift card codes per user, so codes cannot be found by trying them out.
    pub gift_limiter: AttemptLimiter,
    /// Refused agent connections written to the log, per machine.
    pub agent_log_limiter: AttemptLimiter,
    pub notify: Notifier,
    /// Passkeys, identity providers, email codes and two-step verification.
    pub signin: Signin,
    /// Cloudflare Turnstile on the login and sign-up pages.
    pub turnstile: Turnstile,
    /// Rose upgrades under way.
    pub upgrades: Upgrades,
    /// Virtual machines: products, orders, instances and the agents that run them.
    pub idc: Idc,
    /// How long an agent may stay silent before its session counts as dead.
    pub agent_idle_timeout: Duration,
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
        let live = Live::default();
        let mail = Outbox::new(MailRepository::new(conn.clone()));
        Self {
            db: conn.clone(),
            machines: MachineRepository::new(conn.clone(), live.clone()),
            nodes: NodeRepository::new(conn.clone(), live.clone()),
            logs: SyncLogRepository::new(conn.clone(), live.clone()),
            dashboard: DashboardRepository::new(conn.clone()),
            site: SiteSettingsRepository::new(conn.clone()),
            iam: IamRepository::new(conn.clone()),
            subscriptions: SubscriptionRepository::new(conn.clone()),
            tickets: TicketRepository::new(conn.clone()),
            faqs: FaqRepository::new(conn.clone()),
            announcements: AnnouncementRepository::new(conn.clone()),
            payments: Payments {
                gateways: PaymentGateways::new(modules::payments::providers::builtin()),
                settings: PaymentRepository::new(conn.clone()),
            },
            signin: Signin::new(conn.clone()),
            turnstile: Turnstile::new(conn.clone()),
            notify: Notifier::new(
                NotifyRepository::new(conn.clone()),
                SiteSettingsRepository::new(conn.clone()),
                mail.clone(),
            ),
            mail,
            idc: Idc::new(conn, live.clone()),
            hub: AgentHub::new(live.clone()),
            live,
            upgrades: Upgrades::default(),
            sync: SyncQueue::default(),
            trust_proxy,
            allow_register,
            login_limiter: AttemptLimiter::new(Duration::from_secs(15 * 60), 10),
            login_ip_limiter: AttemptLimiter::new(Duration::from_secs(15 * 60), 100),
            register_limiter: AttemptLimiter::new(Duration::from_secs(3600), 10),
            register_proxied_limiter: AttemptLimiter::new(Duration::from_secs(3600), 100),
            setup_token: std::env::var("THORN_SETUP_TOKEN")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            agent_log_limiter: AttemptLimiter::new(Duration::from_secs(60), 3),
            gift_limiter: AttemptLimiter::new(Duration::from_secs(3600), 10),
            agent_idle_timeout: AGENT_IDLE_TIMEOUT,
        }
    }

    /// While the panel waits for its first administrator, makes sure setup needs a token, so
    /// that a panel reachable from the internet cannot be claimed by whoever opens it first.
    /// Without `THORN_SETUP_TOKEN` it is a new one, which only the log shows.
    pub fn guard_setup(&mut self) -> AppResult<()> {
        if self.iam.count_users()? > 0 {
            return Ok(());
        }
        if self.setup_token.is_some() {
            tracing::warn!(
                event = "iam.setup_pending",
                "no administrator yet: open the panel in a browser and create one with the value of THORN_SETUP_TOKEN (or set THORN_ADMIN_PASSWORD)"
            );
            return Ok(());
        }
        let token = shared::ttl_store::random_id();
        tracing::warn!(
            event = "iam.setup_pending",
            setup_token = %token,
            "no administrator yet: open the panel in a browser and create one with this setup token (or set THORN_ADMIN_PASSWORD)"
        );
        self.setup_token = Some(token);
        Ok(())
    }

    /// Whether anyone may register: the settings page decides once it has been saved,
    /// `THORN_ALLOW_REGISTER` until then.
    pub fn registration_open(&self) -> AppResult<bool> {
        Ok(self
            .site
            .load()?
            .register_open
            .unwrap_or(self.allow_register))
    }
}

/// The panel's HTTP and agent API. Also starts the workers that keep agents up to date and
/// send mail campaigns, so this must run inside a Tokio runtime.
pub fn build_router(state: AppState, static_dir: Option<PathBuf>) -> Router {
    modules::delivery::spawn_worker(&state);
    modules::mail::worker::spawn(&state);
    modules::idc::worker::spawn(&state);
    let site = state.site.clone();
    let api_routes = Router::new()
        .merge(modules::agent::controller::routes())
        .merge(modules::iam::controller::routes())
        .merge(modules::idc::controller::routes())
        .merge(modules::balance::controller::routes())
        .merge(modules::gifts::controller::routes())
        .merge(modules::signin::controller::routes())
        .merge(modules::turnstile::controller::routes())
        .merge(modules::system::controller::routes())
        .merge(modules::machines::controller::routes())
        .merge(modules::nodes::controller::routes())
        .merge(modules::subscriptions::controller::routes())
        .merge(modules::notify::controller::routes())
        .merge(modules::payments::controller::routes())
        .merge(modules::tickets::controller::routes())
        .merge(modules::faqs::controller::routes())
        .merge(modules::announcements::controller::routes())
        .merge(modules::mail::controller::routes())
        .merge(modules::upgrades::controller::routes())
        .with_state(state);

    let router = if let Some(dir) = static_dir {
        let admin = ServeFile::new(dir.join("admin/index.html"));
        let pages = Router::new()
            .route_service("/admin/{*path}", admin)
            .fallback_service(ServeFile::new(dir.join("index.html")));
        let static_service = ServeDir::new(dir)
            .precompressed_br()
            .precompressed_gzip()
            .fallback(pages);
        api_routes.fallback_service(static_service)
    } else if shared::embedded_frontend::IS_EMBEDDED {
        api_routes.fallback(move |uri: Uri, headers: HeaderMap| async move {
            shared::embedded_frontend::serve_embedded(&uri, &headers, &site)
        })
    } else {
        api_routes
    };

    let router = router
        .layer(axum::middleware::from_fn(
            shared::response::wrap_plain_errors,
        ))
        .layer(axum::middleware::from_fn(shared::page_security::headers))
        .layer(axum::middleware::from_fn(shared::logging::http_access_log));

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
