pub mod modules;
pub mod shared;

use axum::Router;
use modules::agent::services::AgentHub;
use modules::machines::repositories::MachineRepository;
use modules::nodes::repositories::NodeRepository;
use modules::system::repositories::SyncLogRepository;
use std::path::PathBuf;
use thorn_data::SqliteConnection;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
pub struct AppState {
    pub machines: MachineRepository,
    pub nodes: NodeRepository,
    pub logs: SyncLogRepository,
    pub hub: AgentHub,
}

impl AppState {
    pub fn from_connection(conn: SqliteConnection) -> Self {
        Self {
            machines: MachineRepository::new(conn.clone()),
            nodes: NodeRepository::new(conn.clone()),
            logs: SyncLogRepository::new(conn),
            hub: AgentHub::new(),
        }
    }
}

pub fn build_router(state: AppState, static_dir: Option<PathBuf>) -> Router {
    let api_routes = Router::new()
        .merge(modules::agent::controller::routes())
        .merge(modules::system::controller::routes())
        .merge(modules::machines::controller::routes())
        .merge(modules::nodes::controller::routes())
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

    router
        .layer(axum::middleware::from_fn(shared::logging::http_access_log))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
}
