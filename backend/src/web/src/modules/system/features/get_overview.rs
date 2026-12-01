use crate::AppState;
use crate::modules::system::contracts::OverviewResponse;
use crate::shared::errors::AppResult;
use std::collections::HashSet;
use thorn_data::SqliteConnection;
use thorn_data::entities::MachineEntity;

pub async fn get_overview(state: &AppState) -> AppResult<OverviewResponse> {
    get_overview_filtered(state, |_| true).await
}

pub async fn get_overview_filtered<F>(
    state: &AppState,
    mut allow_machine: F,
) -> AppResult<OverviewResponse>
where
    F: FnMut(&MachineEntity) -> bool,
{
    let machines: Vec<_> = state
        .machines
        .list()?
        .into_iter()
        .filter(|m| allow_machine(m))
        .collect();
    let allowed_ids: HashSet<&str> = machines.iter().map(|m| m.machine_id.as_str()).collect();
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
