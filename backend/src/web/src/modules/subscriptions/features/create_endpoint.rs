use super::common::{get_endpoint_view, validate_endpoint_req};
use crate::AppState;
use crate::modules::subscriptions::contracts::{SubEndpointView, UpsertEndpointReq};
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;

pub async fn create_endpoint(
    state: &AppState,
    req: UpsertEndpointReq,
) -> AppResult<SubEndpointView> {
    let validated = validate_endpoint_req(state, req)?;
    // Settle the entry port before anything is written, so a taken port fails cleanly.
    let relay_port = match &validated.relay {
        Some(relay) => {
            let landing = state
                .nodes
                .require(validated.exit_node_id.unwrap_or(0) as u64)?;
            Some(forward::choose_port(
                state,
                &relay.entry_machine_id,
                None,
                relay.port,
                &landing,
            )?)
        }
        None => None,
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
    if let (Some(relay), Some(port)) = (&validated.relay, relay_port) {
        let request = forward::RelayRequest {
            entry_machine_id: &relay.entry_machine_id,
            port,
            proxy_protocol: relay.proxy_protocol,
        };
        ep = match forward::apply(state, ep.clone(), None, request).await {
            Ok(ep) => ep,
            Err(e) => {
                let _ = state.subscriptions.delete_endpoint(ep.id);
                return Err(e);
            }
        };
    }
    let _ = sync_online_node_users(state, None, "endpoint created").await;
    get_endpoint_view(state, ep).await
}
