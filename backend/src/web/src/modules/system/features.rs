use crate::AppState;
use crate::modules::system::contracts::{OverviewResponse, SyncLogView};
use crate::shared::errors::AppResult;
use crate::shared::rose_protocol::{SUPPORTED_PROTOCOLS, SUPPORTED_TRANSPORTS};
use serde_json::{Value, json};
use thorn_data::SqliteConnection;

pub fn get_health(state: &AppState) -> AppResult<Value> {
    let migrations = state.logs.applied_migrations()?;
    let sqlite_version = SqliteConnection::sqlite_version().unwrap_or_else(|_| "unknown".into());
    Ok(json!({
        "status": "ok",
        "panel": "thorn",
        "version": env!("CARGO_PKG_VERSION"),
        "embedded_frontend": crate::shared::embedded_frontend::IS_EMBEDDED,
        "sqlite_version": sqlite_version,
        "migrations_applied": migrations.len(),
        "supported_protocols": SUPPORTED_PROTOCOLS,
        "supported_transports": SUPPORTED_TRANSPORTS,
    }))
}

pub fn get_migrations(state: &AppState) -> AppResult<Value> {
    let migrations = state.logs.applied_migrations()?;
    let sqlite_version = SqliteConnection::sqlite_version().unwrap_or_else(|_| "unknown".into());
    Ok(json!({
        "sqlite_version": sqlite_version,
        "migrations": migrations,
    }))
}

pub async fn get_overview(state: &AppState) -> AppResult<OverviewResponse> {
    get_overview_filtered(state, |_| true).await
}

pub async fn get_overview_filtered<F>(
    state: &AppState,
    mut allow_machine: F,
) -> AppResult<OverviewResponse>
where
    F: FnMut(&thorn_data::entities::MachineEntity) -> bool,
{
    let machines: Vec<_> = state
        .machines
        .list()?
        .into_iter()
        .filter(|m| allow_machine(m))
        .collect();
    let allowed_ids: std::collections::HashSet<&str> = machines
        .iter()
        .map(|m| m.machine_id.as_str())
        .collect();
    let nodes: Vec<_> = state
        .nodes
        .list(None)?
        .into_iter()
        .filter(|n| allowed_ids.contains(n.machine_id.as_str()))
        .collect();
    let online = state.hub.online_machines().await;
    let migrations = state.logs.applied_migrations()?;
    let sqlite_version = SqliteConnection::sqlite_version().unwrap_or_else(|_| "unknown".into());

    let machines_online = machines
        .iter()
        .filter(|m| online.contains(&m.machine_id))
        .count();

    let mut nodes_enabled = 0usize;
    let mut nodes_running = 0usize;
    let mut nodes_error = 0usize;
    let mut active_conns = 0u64;
    let mut total_up = machines
        .iter()
        .fold(0u64, |acc, m| acc.saturating_add(m.archived_up));
    let mut total_down = machines
        .iter()
        .fold(0u64, |acc, m| acc.saturating_add(m.archived_down));

    for n in &nodes {
        if n.enabled {
            nodes_enabled += 1;
            if online.contains(&n.machine_id) {
                match n.runtime_status.as_str() {
                    "running" => nodes_running += 1,
                    "error" => nodes_error += 1,
                    _ => {}
                }
                active_conns = active_conns.saturating_add(n.active_conns);
            }
        }
        total_up = total_up.saturating_add(n.total_up);
        total_down = total_down.saturating_add(n.total_down);
    }

    Ok(OverviewResponse {
        machines_total: machines.len(),
        machines_online,
        nodes_total: nodes.len(),
        nodes_enabled,
        nodes_running,
        nodes_error,
        active_conns,
        total_up,
        total_down,
        sqlite_version,
        migrations_applied: migrations.len(),
    })
}

pub fn list_logs(
    state: &AppState,
    machine_id: Option<&str>,
    limit: usize,
) -> AppResult<Vec<SyncLogView>> {
    let rows = state.logs.list(machine_id, limit)?;
    Ok(rows.into_iter().map(SyncLogView::from).collect())
}
