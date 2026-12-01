use crate::AppState;
use crate::modules::machines::features::dispatch_sync_nodes;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::{AgentMessage, PanelMessage};
use crate::shared::security::constant_time_eq;

pub fn authenticate_agent(
    state: &AppState,
    machine_id: &str,
    bearer_token: &str,
    remote_addr: &str,
) -> AppResult<()> {
    let machine = state.machines.get(machine_id)?.ok_or_else(|| {
        tracing::warn!(
            event = "agent.auth_failed",
            machine_id = %machine_id,
            remote_addr = %remote_addr,
            reason = "unknown_machine_id",
            "rejected agent WebSocket authentication"
        );
        state.logs.append(
            machine_id,
            "auth_failed",
            None,
            format!("unregistered machine_id from {remote_addr}"),
        );
        AppError::unauthorized("unknown machine_id")
    })?;

    if !constant_time_eq(machine.token.as_bytes(), bearer_token.as_bytes()) {
        tracing::warn!(
            event = "agent.auth_failed",
            machine_id = %machine_id,
            remote_addr = %remote_addr,
            reason = "invalid_token",
            "rejected agent WebSocket authentication"
        );
        state.logs.append(
            machine_id,
            "auth_failed",
            None,
            format!("invalid token from {remote_addr}"),
        );
        return Err(AppError::unauthorized("invalid machine token"));
    }

    Ok(())
}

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
