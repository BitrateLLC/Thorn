use super::common::build_auth_user_view;
use crate::AppState;
use crate::modules::iam::contracts::{PortalServiceItem, PortalSummaryView};
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::AppResult;
use std::collections::{BTreeSet, HashMap};

pub async fn get_portal_summary(
    state: &AppState,
    principal: &AuthPrincipal,
) -> AppResult<PortalSummaryView> {
    principal.require_portal("portal:access", "portal")?;
    let user_view = build_auth_user_view(
        state,
        &principal.user,
        &principal.group,
        &principal.subject,
        &principal.session_scope,
        principal.client_ip.as_deref(),
    )?;

    let machines = state.machines.list()?;
    let nodes = state.nodes.list(None)?;
    let online_set = state.hub.online_machines().await;

    let mut running_by_machine: HashMap<String, usize> = HashMap::new();
    let mut nodes_running = 0usize;
    for n in &nodes {
        if n.enabled && n.runtime_status == "running" && online_set.contains(&n.machine_id) {
            *running_by_machine.entry(n.machine_id.clone()).or_default() += 1;
            nodes_running += 1;
        }
    }

    let mut regions = BTreeSet::new();
    let mut services = Vec::with_capacity(machines.len());
    let mut machines_online = 0usize;
    for m in machines {
        let online = online_set.contains(&m.machine_id);
        if online {
            machines_online += 1;
            if let Some(ref r) = m.region {
                regions.insert(r.clone());
            }
        }
        let protocols: Vec<String> =
            serde_json::from_str(&m.supported_protocols_json).unwrap_or_default();
        let running_nodes = running_by_machine.get(&m.machine_id).copied().unwrap_or(0);
        services.push(PortalServiceItem {
            machine_id: m.machine_id,
            name: m.name,
            region: m.region,
            online,
            running_nodes,
            protocols,
        });
    }

    Ok(PortalSummaryView {
        user: user_view,
        machines_total: services.len(),
        machines_online,
        nodes_running,
        active_regions: regions.into_iter().collect(),
        services,
    })
}
