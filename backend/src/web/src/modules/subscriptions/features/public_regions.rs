use crate::AppState;
use crate::modules::subscriptions::contracts::PublicRegionView;
use crate::modules::subscriptions::projection::{endpoint_hop_ids, plan_endpoint_ids};
use crate::shared::errors::AppResult;
use std::collections::{HashMap, HashSet};

/// The exit regions a visitor can buy access to, most lines first. Only lines in a plan
/// on sale count, so private lines do not show up on the home page.
pub fn list_public_regions(state: &AppState) -> AppResult<Vec<PublicRegionView>> {
    let on_sale: HashSet<i64> = state
        .subscriptions
        .list_plans(true)?
        .iter()
        .flat_map(plan_endpoint_ids)
        .collect();
    let machine_by_node: HashMap<i64, String> = state
        .nodes
        .list(None)?
        .into_iter()
        .filter(|n| n.enabled)
        .map(|n| (n.id, n.machine_id))
        .collect();
    let region_by_machine: HashMap<String, String> = state
        .machines
        .list()?
        .into_iter()
        .filter_map(|m| Some((m.machine_id, m.region?)))
        .collect();

    let mut regions: Vec<PublicRegionView> = Vec::new();
    for ep in state.subscriptions.list_endpoints()? {
        if !ep.enabled || !on_sale.contains(&ep.id) {
            continue;
        }
        let Some(code) = endpoint_hop_ids(&ep)
            .last()
            .and_then(|exit| machine_by_node.get(exit))
            .and_then(|machine| region_by_machine.get(machine))
        else {
            continue;
        };
        match regions.iter_mut().find(|r| &r.code == code) {
            Some(r) => r.line_count += 1,
            None => regions.push(PublicRegionView {
                code: code.clone(),
                line_count: 1,
            }),
        }
    }
    regions.sort_by_key(|r| std::cmp::Reverse(r.line_count));
    Ok(regions)
}
