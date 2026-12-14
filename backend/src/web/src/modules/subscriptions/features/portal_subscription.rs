use super::common::to_sub_view;
use crate::AppState;
use crate::modules::subscriptions::contracts::{
    ClientTargetInfo, PortalEndpointSummary, PortalSubscriptionView,
};
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::{
    endpoint_hop_ids, plan_endpoint_ids, sync_online_node_users,
};
use crate::shared::errors::AppResult;
use chrono::Utc;
use std::collections::HashMap;
use thorn_data::entities::{MachineEntity, NodeEntity, SubEndpointEntity};

pub async fn get_portal_subscription(
    state: &AppState,
    user_id: i64,
) -> AppResult<PortalSubscriptionView> {
    if state.subscriptions.expire_due_subscriptions().unwrap_or(0) > 0 {
        let _ = sync_online_node_users(state, None, "expired subscription eviction").await;
    }
    let user = state.iam.require_user(user_id)?;
    let sub = state.subscriptions.get_subscription_by_user(user_id)?;
    let now = Utc::now().timestamp();

    let Some(sub) = sub else {
        return Ok(PortalSubscriptionView {
            subscription: None,
            endpoints: Vec::new(),
            sub_path: None,
            clients: Vec::new(),
        });
    };

    let plan = match sub.plan_id {
        Some(pid) => state.subscriptions.get_plan(pid)?,
        None => None,
    };
    let allowed_ep_ids: Vec<i64> = plan.as_ref().map(plan_endpoint_ids).unwrap_or_default();
    let all_endpoints = state.subscriptions.list_endpoints()?;
    let ep_by_id: HashMap<i64, SubEndpointEntity> =
        all_endpoints.into_iter().map(|e| (e.id, e)).collect();
    let nodes_by_id: HashMap<i64, NodeEntity> = state
        .nodes
        .list(None)?
        .into_iter()
        .map(|n| (n.id, n))
        .collect();
    let machines_by_id: HashMap<String, MachineEntity> = state
        .machines
        .list()?
        .into_iter()
        .map(|m| (m.machine_id.clone(), m))
        .collect();
    let online = state.hub.online_machines().await;

    let mut endpoints = Vec::new();
    for eid in allowed_ep_ids {
        let Some(ep) = ep_by_id.get(&eid) else {
            continue;
        };
        if !ep.enabled {
            continue;
        }
        let hops = endpoint_hop_ids(ep);
        let exit_node = hops.last().and_then(|nid| nodes_by_id.get(nid));
        let exit_region = exit_node
            .and_then(|n| machines_by_id.get(&n.machine_id))
            .and_then(|m| m.region.clone());
        // A forward route is only up while its entry relay is up as well.
        let relay = ep.relay_node_id.filter(|_| ep.mode == forward::MODE);
        let all_online = !hops.is_empty()
            && hops.iter().chain(relay.iter()).all(|nid| {
                nodes_by_id
                    .get(nid)
                    .is_some_and(|n| n.enabled && online.contains(&n.machine_id))
            });
        endpoints.push(PortalEndpointSummary {
            id: ep.id,
            name: ep.name.clone(),
            mode: ep.mode.clone(),
            hop_count: hops.len(),
            exit_protocol: exit_node.map(|n| n.protocol.clone()),
            exit_region,
            rate_multiplier: ep.rate_multiplier,
            online: all_online,
        });
    }

    let token = sub.sub_token.clone();
    let sub_path = format!("/sub/{token}");
    let clients = vec![
        ClientTargetInfo {
            target: "mihomo".into(),
            label: "Mihomo / Clash Meta".into(),
            supports_chain: true,
            path: format!("/sub/{token}?target=mihomo"),
            provider_path: Some(format!("/sub/{token}?target=mihomo&mode=provider")),
        },
        ClientTargetInfo {
            target: "singbox".into(),
            label: "sing-box".into(),
            supports_chain: true,
            path: format!("/sub/{token}?target=singbox"),
            provider_path: Some(format!("/sub/{token}?target=singbox&mode=provider")),
        },
        ClientTargetInfo {
            target: "surge".into(),
            label: "Surge".into(),
            supports_chain: true,
            path: format!("/sub/{token}?target=surge"),
            provider_path: Some(format!("/sub/{token}?target=surge&mode=provider")),
        },
        ClientTargetInfo {
            target: "shadowrocket".into(),
            label: "Shadowrocket".into(),
            supports_chain: true,
            path: format!("/sub/{token}?target=shadowrocket"),
            provider_path: None,
        },
        ClientTargetInfo {
            target: "uri".into(),
            label: "通用 URI (Base64)".into(),
            supports_chain: false,
            path: format!("/sub/{token}?target=uri"),
            provider_path: None,
        },
    ];

    Ok(PortalSubscriptionView {
        subscription: Some(to_sub_view(
            sub,
            Some(&user.username),
            Some(&user.display_name),
            plan.as_ref(),
            now,
        )),
        endpoints,
        sub_path: Some(sub_path),
        clients,
    })
}
