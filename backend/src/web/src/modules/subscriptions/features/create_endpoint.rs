use super::common::{ValidatedRelay, get_endpoint_view, validate_endpoint_req, validate_plan_ids};
use crate::AppState;
use crate::modules::subscriptions::contracts::{SubEndpointView, UpsertEndpointReq};
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn create_endpoint(
    state: &AppState,
    req: UpsertEndpointReq,
) -> AppResult<SubEndpointView> {
    let plan_ids = validate_plan_ids(state, req.plan_ids.as_deref())?;
    let validated = validate_endpoint_req(state, req)?;
    // Settle the entry port before anything is written, so a taken port fails cleanly.
    let relay_port = match &validated.relay {
        Some(ValidatedRelay::Managed {
            entry_machine_id,
            port,
            ..
        }) => {
            let landing = state
                .nodes
                .require(validated.exit_node_id.unwrap_or(0) as u64)?;
            Some(forward::choose_port(
                state,
                entry_machine_id,
                None,
                *port,
                &landing,
            )?)
        }
        _ => None,
    };
    let mut ep = state.subscriptions.insert_endpoint(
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
    let applied = match (&validated.relay, relay_port) {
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
            Some(forward::apply(state, ep.clone(), None, request).await)
        }
        (
            Some(ValidatedRelay::External {
                proxy_protocol,
                trusted_ips,
            }),
            _,
        ) => Some(
            forward::apply_external(state, ep.clone(), None, *proxy_protocol, trusted_ips).await,
        ),
        _ => None,
    };
    match applied {
        Some(Ok(applied)) => ep = applied,
        Some(Err(e)) => {
            let _ = state.subscriptions.delete_endpoint(ep.id);
            return Err(e);
        }
        None => {}
    }
    if let Some(plan_ids) = &plan_ids {
        state.subscriptions.set_endpoint_plans(ep.id, plan_ids)?;
    }
    let _ = sync_online_node_users(state, None, "endpoint created").await;
    get_endpoint_view(state, ep).await
}
