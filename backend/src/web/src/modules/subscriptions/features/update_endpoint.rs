use super::common::{ValidatedRelay, get_endpoint_view, validate_endpoint_req, validate_plan_ids};
use crate::AppState;
use crate::modules::subscriptions::contracts::{SubEndpointView, UpsertEndpointReq};
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn update_endpoint(
    state: &AppState,
    id: i64,
    req: UpsertEndpointReq,
) -> AppResult<SubEndpointView> {
    let before = state.subscriptions.require_endpoint(id)?;
    let plan_ids = validate_plan_ids(state, req.plan_ids.as_deref())?;
    let validated = validate_endpoint_req(state, req)?;
    let relay_port = match &validated.relay {
        Some(ValidatedRelay::Managed {
            entry_machine_id,
            port,
            ..
        }) => {
            let landing = state
                .nodes
                .require(validated.exit_node_id.unwrap_or(0) as u64)?;
            let current = before
                .relay_node_id
                .map(|nid| state.nodes.get(nid as u64))
                .transpose()?
                .flatten();
            Some(forward::choose_port(
                state,
                entry_machine_id,
                current.as_ref(),
                *port,
                &landing,
            )?)
        }
        _ => None,
    };
    let mut ep = state.subscriptions.update_endpoint(
        id,
        &validated.name,
        &validated.mode,
        validated.exit_node_id,
        &validated.chain_json,
        validated.host_override.as_deref(),
        validated.port_override,
        validated.sni_override.as_deref(),
        validated.fingerprint.as_deref(),
        validated.skip_cert_verify,
        validated.rate_multiplier,
        validated.sort_order,
        validated.enabled,
        &validated.client_overrides_json,
        &validated.remark,
    )?;
    match (&validated.relay, relay_port) {
        (
            Some(ValidatedRelay::Managed {
                entry_machine_id,
                proxy_protocol,
                ..
            }),
            Some(port),
        ) => {
            let request = forward::RelayRequest {
                entry_machine_id,
                port,
                proxy_protocol: *proxy_protocol,
            };
            ep = forward::apply(state, ep, Some(&before), request).await?;
        }
        (
            Some(ValidatedRelay::External {
                proxy_protocol,
                trusted_ips,
            }),
            _,
        ) => {
            ep = forward::apply_external(state, ep, Some(&before), *proxy_protocol, trusted_ips)
                .await?;
        }
        _ if before.mode == forward::MODE => {
            // No longer a forward route: its entry listener goes away.
            forward::remove(state, &before, true).await?;
            ep = state.subscriptions.require_endpoint(id)?;
        }
        _ => {}
    }
    if let Some(plan_ids) = &plan_ids {
        state.subscriptions.set_endpoint_plans(id, plan_ids)?;
    }
    let _ = sync_online_node_users(state, None, "endpoint updated").await;
    get_endpoint_view(state, ep).await
}
