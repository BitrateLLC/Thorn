//! The WebSocket the agents dial in to.

use super::abuse::{self, Seen, Verdict};
use super::catalog::load_settings;
use super::entities::{Cluster, Instance, Status, require_cluster};
use super::{alarms, jobs, now};
use crate::AppState;
use crate::modules::mail::templates::SystemMail;
use crate::modules::notify::notifier::format_time;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::constant_time_eq;
use crate::shared::tx::json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::HeaderMap;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use std::net::SocketAddr;
use std::time::Duration;
use thorn_idc_protocol::{
    AGENT_ID_HEADER, AgentMessage, Hello, Inventory, PROTOCOL_VERSION, PanelMessage, Report,
};
use tokio::time::{sleep_until, timeout};

const SEND_TIMEOUT: Duration = Duration::from_secs(10);

pub async fn connect(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let Some(cluster) = authenticate(&state, &headers)? else {
        if state.agent_log_limiter.attempt("idc") {
            tracing::warn!(event = "idc.agent_refused", remote_addr = %addr, "unknown IDC agent or wrong token");
        }
        return Err(AppError::unauthorized("unknown agent or wrong token"));
    };
    Ok(ws.on_upgrade(move |socket| serve(socket, state, cluster.id, cluster.name)))
}

/// The cluster whose agent this is.
pub(super) fn authenticate(state: &AppState, headers: &HeaderMap) -> AppResult<Option<Cluster>> {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let agent_id = header(AGENT_ID_HEADER).unwrap_or_default();
    let token = header("authorization")
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default();
    let cluster = state
        .idc
        .tx(|tx| tx.one::<Cluster>("WHERE agent_id = ?1", &[agent_id.into()]))?;
    Ok(cluster.filter(|c| constant_time_eq(c.token.as_bytes(), token.as_bytes())))
}

async fn serve(socket: WebSocket, state: AppState, cluster_id: i64, name: String) {
    let (session, mut outbox) = state.idc.hub.register(cluster_id);
    tracing::info!(event = "idc.agent_connected", cluster = %name, "IDC agent connected");
    state.idc.changed(None);

    let (mut tx, mut rx) = socket.split();
    // Of its own, so that a slow line does not keep the panel from reading.
    let mut writer = tokio::spawn(async move {
        while let Some(message) = outbox.recv().await {
            let text = serde_json::to_string(&message).expect("messages become JSON");
            match timeout(SEND_TIMEOUT, tx.send(Message::Text(text.into()))).await {
                Ok(Ok(())) => {}
                _ => return,
            }
        }
        let _ = timeout(SEND_TIMEOUT, tx.close()).await;
    });

    // An agent that loses power never says goodbye. It pings all the time, so any frame will
    // do as a sign of life.
    let idle = state.agent_idle_timeout;
    let mut deadline = tokio::time::Instant::now() + idle;
    loop {
        let frame = tokio::select! {
            // Replaced, revoked, or the line is dead.
            _ = &mut writer => break,
            _ = sleep_until(deadline) => break,
            frame = rx.next() => frame,
        };
        match frame {
            Some(Ok(Message::Text(text))) => {
                if let Err(e) = receive(&state, cluster_id, text.as_str()) {
                    tracing::warn!(event = "idc.message_failed", cluster = %name, error = %e, "could not handle a message of an IDC agent");
                }
            }
            Some(Ok(Message::Close(_)) | Err(_)) | None => break,
            Some(Ok(_)) => {}
        }
        deadline = tokio::time::Instant::now() + idle;
    }
    writer.abort();
    if state.idc.hub.unregister(cluster_id, session) {
        tracing::info!(event = "idc.agent_disconnected", cluster = %name, "IDC agent disconnected");
        state.idc.changed(None);
        state.notify.cluster_disconnected(&state, cluster_id, name);
    }
}

fn receive(state: &AppState, cluster_id: i64, text: &str) -> AppResult<()> {
    // Not the text in the error: nothing in it is secret today, but it might be one day.
    let message = serde_json::from_str(text)
        .map_err(|e| AppError::bad_request(format!("unknown message: {e}")))?;
    match message {
        AgentMessage::Hello(hello) => greet(state, cluster_id, hello),
        AgentMessage::JobUpdate { id, state: update } => {
            if jobs::job_update(state, cluster_id, &id, update)? {
                state.idc.hub.send(cluster_id, PanelMessage::JobAck { id });
            }
            Ok(())
        }
        AgentMessage::Inventory(inventory) => take_inventory(state, cluster_id, inventory),
        AgentMessage::Report(report) => take_report(state, cluster_id, report),
        AgentMessage::Answer { id, outcome } => {
            state.idc.hub.answer(cluster_id, &id, outcome);
            Ok(())
        }
    }
}

fn greet(state: &AppState, cluster_id: i64, hello: Hello) -> AppResult<()> {
    state.idc.agents.arrived(cluster_id, &hello.agent_version);
    state.idc.tx(|tx| {
        tx.run(
            "UPDATE idc.clusters SET agent_version = ?2, pve_version = COALESCE(?3, pve_version),
                 firewall_enabled = COALESCE(?4, firewall_enabled), last_seen_at = ?5,
                 features_json = ?6 WHERE id = ?1",
            &[
                cluster_id.into(),
                hello.agent_version.into(),
                hello.pve_version.into(),
                hello.firewall_enabled.map(i64::from).into(),
                now().into(),
                json(&hello.features),
            ],
        )
    })?;
    if hello.protocol != PROTOCOL_VERSION {
        state.idc.hub.disconnect(cluster_id);
        return Err(AppError::bad_request(format!(
            "the agent speaks version {} of the protocol, the panel {PROTOCOL_VERSION}",
            hello.protocol
        )));
    }
    state.idc.push_cluster(cluster_id)?;
    state.idc.push_chores(cluster_id)?;
    state.idc.changed(None);
    Ok(())
}

fn take_inventory(state: &AppState, cluster_id: i64, inventory: Inventory) -> AppResult<()> {
    state.idc.tx(|tx| {
        tx.run(
            "UPDATE idc.clusters SET inventory_json = ?2 WHERE id = ?1",
            &[cluster_id.into(), json(&inventory)],
        )
    })?;
    state.idc.changed(None);
    // A template may have been what was missing.
    super::worker::reconcile_waiting(state, cluster_id)
}

fn take_report(state: &AppState, cluster_id: i64, mut report: Report) -> AppResult<()> {
    let seen = std::mem::take(&mut report.instances);
    let cluster = state.idc.tx(|tx| require_cluster(tx, cluster_id))?;
    alarms::look(state, &cluster, &report);
    let first = state.idc.tx(|tx| {
        let known = tx.text(
            "SELECT usage_json FROM idc.clusters WHERE id = ?1",
            &[cluster_id.into()],
        )?;
        tx.run(
            "UPDATE idc.clusters SET usage_json = ?2, last_seen_at = ?3 WHERE id = ?1",
            &[cluster_id.into(), json(&report), now().into()],
        )?;
        Ok(known.as_deref() == Some("{}"))
    })?;
    let (touched, verdicts) = state.idc.tx(|tx| {
        let settings = load_settings(tx)?;
        let mut meters = state.idc.meters();
        let mut verdicts = Vec::new();
        let instances: Vec<Instance> = tx.list("WHERE i.cluster_id = ?1", &[cluster_id.into()])?;
        let busy =
            tx.0.query(
                "SELECT instance_id FROM idc.jobs WHERE cluster_id = ?1 AND state = 'open'",
                &[cluster_id.into()],
            )
            .map_err(AppError::from_db)?;
        let busy: Vec<String> = busy.iter().filter_map(|r| r.get_string(0).ok()).collect();
        let mut touched = Vec::new();
        for lost in &instances {
            let listed = seen.iter().any(|usage| usage.instance == lost.id);
            let up = |node: &str| report.nodes.iter().any(|n| n.online && n.name == node);
            if !listed
                && lost.missing_since.is_none()
                && lost.status == Status::Active
                && lost.node.as_deref().is_some_and(up)
                && !busy.contains(&lost.id)
            {
                tx.run(
                    "UPDATE idc.instances SET missing_since = ?2, running = 0 WHERE id = ?1",
                    &[lost.id.as_str().into(), now().into()],
                )?;
            }
        }
        for usage in seen {
            let Some(old) = instances.iter().find(|i| i.id == usage.instance) else {
                continue;
            };
            let (rx, tx_now) = (usage.rx_bytes as i64, usage.tx_bytes as i64);
            // Smaller than before: the agent lost its files and counts from zero.
            let since = |now: i64, before: i64| if now < before { now } else { now - before };
            let sent = since(tx_now, old.tx_seen);
            let used = old.traffic_used + since(rx, old.rx_seen) + sent;
            // While a job runs, its outcome tells the state; this report may be older.
            let (running, suspended, rescue, node) = if busy.contains(&old.id) {
                (old.running, old.suspended, old.rescue, old.node.clone())
            } else {
                let node = Some(usage.node);
                (usage.running, usage.suspended, usage.rescue, node)
            };
            tx.run(
                "UPDATE idc.instances SET running = ?2, suspended = ?3, uptime_secs = ?4,
                     cpu = ?5, memory_used = ?6, rx_seen = ?7, tx_seen = ?8, traffic_used = ?9,
                     seen_at = ?10, rescue = ?11, missing_since = NULL, node = ?12,
                     filesystems_json = ?13 WHERE id = ?1",
                &[
                    old.id.as_str().into(),
                    running.into(),
                    suspended.into(),
                    (usage.uptime_secs as i64).into(),
                    usage.cpu.into(),
                    (usage.memory_used as i64).into(),
                    rx.into(),
                    tx_now.into(),
                    used.into(),
                    now().into(),
                    rescue.into(),
                    node.into(),
                    json(&usage.filesystems.unwrap_or_default()),
                ],
            )?;
            let after = Instance {
                traffic_used: used,
                suspended,
                ..old.clone()
            };
            let seen = Seen {
                running: usage.running,
                cpu: usage.cpu,
                sent,
            };
            if let Some(verdict) = abuse::look(tx, &settings, &mut meters, old, &seen)? {
                verdicts.push((old.clone(), verdict));
            }
            let act =
                after.out_of_traffic() != old.out_of_traffic() || after.suspended != old.suspended;
            let slowed = after.out_of_traffic() && !old.out_of_traffic();
            touched.push((after, act, slowed));
        }
        Ok((touched, verdicts))
    })?;
    state.idc.changed(None);
    for (instance, verdict) in verdicts {
        if let Verdict::Busy(text) = verdict {
            tracing::warn!(event = "idc.abuse", instance = %instance.id, "{text}");
            state
                .notify
                .idc_problem(&instance.name, &instance.username, &text);
            jobs::reconcile(state, &instance.id)?;
        }
    }
    for (instance, act, slowed) in touched {
        state.idc.changed(Some(instance.user_id));
        if act {
            jobs::reconcile(state, &instance.id)?;
        }
        if slowed {
            let until = instance.traffic_reset_at.map(format_time);
            let gb = instance.size.traffic_gb.unwrap_or(0) + instance.bonus_gb;
            let vars = vec![
                ("instance", instance.name),
                ("traffic", format!("{gb} GB")),
                ("reset_at", until.unwrap_or_default()),
            ];
            jobs::mail_owner(state, instance.user_id, SystemMail::InstanceSlowed, vars);
        }
    }
    if first {
        super::worker::reconcile_waiting(state, cluster_id)?;
    }
    Ok(())
}
