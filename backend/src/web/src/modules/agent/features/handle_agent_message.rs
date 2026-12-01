use crate::AppState;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::modules::subscriptions::projection::{BillingWeightMap, sync_online_node_users};
use crate::shared::rose_protocol::{AgentMessage, PanelMessage};
use std::collections::HashMap;

pub async fn handle_agent_message(
    state: &AppState,
    machine_id: &str,
    session_id: u64,
    session_boot_id: &mut Option<String>,
    remote_addr: &str,
    raw_text: &str,
) {
    let parsed: AgentMessage = match serde_json::from_str(raw_text) {
        Ok(m) => m,
        Err(err) => {
            tracing::warn!(machine_id = %machine_id, error = %err, "ignoring invalid agent JSON");
            return;
        }
    };

    match parsed {
        AgentMessage::Hello {
            machine_id: hello_mid,
            boot_id,
            version,
            current_revision,
            os,
            arch,
            host_info,
            protocols,
            transports,
        } => {
            if let Some(b) = boot_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                *session_boot_id = Some(b.to_owned());
            }
            if !hello_mid.is_empty() && hello_mid != machine_id {
                tracing::warn!(
                    header_machine_id = %machine_id,
                    hello_machine_id = %hello_mid,
                    "agent hello machine_id differs from auth header"
                );
            }
            if let Err(err) = state.machines.record_hello(
                machine_id,
                &version,
                current_revision,
                &os,
                &arch,
                host_info.as_ref(),
                &protocols,
                &transports,
                remote_addr,
            ) {
                tracing::error!(machine_id = %machine_id, error = %err, "failed to save agent hello");
            }
            tracing::info!(
                event = "agent.hello",
                machine_id = %machine_id,
                remote_addr = %remote_addr,
                version = %version,
                os = %os,
                arch = %arch,
                current_revision,
                protocols = protocols.len(),
                transports = transports.len(),
                "received agent hello"
            );
            state.logs.append(
                machine_id,
                "hello",
                Some(current_revision),
                format!(
                    "rose {version} ({os}/{arch}), {} protocols, {} transports",
                    protocols.len(),
                    transports.len()
                ),
            );
            if let Err(err) = dispatch_sync_nodes(state, machine_id, "auto sync on hello").await {
                tracing::error!(machine_id = %machine_id, error = %err, "failed to dispatch initial sync_nodes");
            }
        }
        AgentMessage::ReportMetrics {
            batch_id,
            boot_id,
            timestamp: _,
            current_revision,
            system,
            nodes,
        } => {
            let node_count = nodes.len();
            let dedup_boot = boot_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| session_boot_id.as_deref())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("session-{session_id}"));
            match state.machines.record_metrics_batch(
                machine_id,
                &dedup_boot,
                batch_id,
                current_revision,
                &system,
                &nodes,
            ) {
                Ok(applied) => {
                    let _ = state
                        .hub
                        .send_to_session(machine_id, session_id, PanelMessage::Ack { batch_id })
                        .await;
                    if applied {
                        // Credit subscription user usage (`sub:<user_id>`) from newly applied non-duplicate batches,
                        // using per-hop distributed `rate_multiplier` weights (`rate_multiplier / hops.len()`) so
                        // multi-hop Relay chains sum cleanly to `rate_multiplier` while every hop stays strictly positive.
                        let weights = BillingWeightMap::build(state).ok();
                        let mut by_user: HashMap<i64, (u64, u64)> = HashMap::new();
                        for n in &nodes {
                            for u in &n.users {
                                if let Some(raw_uid) = u.user.strip_prefix("sub:") {
                                    if let Ok(uid) = raw_uid.parse::<i64>() {
                                        let mult = weights
                                            .as_ref()
                                            .map(|w| w.multiplier(uid, n.node_id as i64))
                                            .unwrap_or(1.0);
                                        if mult <= 0.0 {
                                            continue;
                                        }
                                        let scaled_up = ((u.up as f64) * mult).round() as u64;
                                        let scaled_down = ((u.down as f64) * mult).round() as u64;
                                        if scaled_up == 0 && scaled_down == 0 {
                                            continue;
                                        }
                                        let acc = by_user.entry(uid).or_insert((0, 0));
                                        acc.0 = acc.0.saturating_add(scaled_up);
                                        acc.1 = acc.1.saturating_add(scaled_down);
                                    }
                                }
                            }
                        }
                        if !by_user.is_empty() {
                            let deltas: Vec<(i64, u64, u64)> =
                                by_user.into_iter().map(|(id, (u, d))| (id, u, d)).collect();
                            match state.subscriptions.record_user_usage(&deltas) {
                                Ok(newly_inactive) if !newly_inactive.is_empty() => {
                                    let _ = sync_online_node_users(
                                        state,
                                        None,
                                        "subscription quota/expiry eviction",
                                    )
                                    .await;
                                }
                                Ok(_) => {}
                                Err(err) => {
                                    tracing::error!(
                                        machine_id = %machine_id,
                                        error = %err,
                                        "failed to credit subscription user usage"
                                    );
                                }
                            }
                        }
                    }
                    tracing::debug!(
                        machine_id = %machine_id,
                        session_id,
                        batch_id = batch_id,
                        boot_id = %dedup_boot,
                        duplicate = !applied,
                        revision = current_revision,
                        nodes = node_count,
                        "metrics persisted and ACK sent"
                    );
                }
                Err(err) => {
                    tracing::error!(machine_id = %machine_id, error = %err, "failed to persist metrics report");
                }
            }
        }
    }
}
