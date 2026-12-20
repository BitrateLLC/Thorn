//! Thin WebSocket HTTP adapter for Rose Agent (`GET /api/v1/agent/ws`).

use crate::AppState;
use crate::modules::agent::features;
use crate::shared::errors::AppError;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::time::Instant;

const WS_SEND_TIMEOUT: Duration = Duration::from_secs(10);
const WS_CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/agent/ws", get(ws_upgrade))
}

async fn ws_upgrade(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Response, AppError> {
    let remote_addr = addr.to_string();

    let machine_id = headers
        .get("x-rose-machine-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::unauthorized("missing X-Rose-Machine-Id header"))?
        .to_string();

    let bearer = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            state
                .logs
                .append(&machine_id, "auth_failed", None, "missing Bearer token");
            AppError::unauthorized("missing Authorization: Bearer <token> header")
        })?;

    features::authenticate_agent(&state, &machine_id, bearer, &remote_addr)?;
    tracing::info!(
        event = "agent.connected",
        machine_id = %machine_id,
        remote_addr = %remote_addr,
        "rose-agent WebSocket authenticated"
    );

    Ok(ws.on_upgrade(move |socket| serve_socket(socket, state, machine_id, remote_addr)))
}

async fn serve_socket(socket: WebSocket, state: AppState, machine_id: String, remote_addr: String) {
    let (session_id, mut outbox, mut shutdown_rx) = state.hub.register(machine_id.clone()).await;
    state.logs.append(
        &machine_id,
        "connected",
        None,
        format!("agent WebSocket connected from {remote_addr}"),
    );
    state.notify.machine_connected(&state, &machine_id);

    let (mut ws_tx, mut ws_rx) = socket.split();

    let write_mid = machine_id.clone();
    let write_hub = state.hub.clone();
    let mut write_shutdown = shutdown_rx.clone();
    let mut writer = tokio::spawn(async move {
        loop {
            tokio::select! {
                biased;
                changed = write_shutdown.changed() => {
                    if changed.is_err() || *write_shutdown.borrow() {
                        break;
                    }
                }
                msg = outbox.next() => {
                    match serde_json::to_string(&msg) {
                        Ok(text) => {
                            match tokio::time::timeout(WS_SEND_TIMEOUT, ws_tx.send(Message::Text(text.into()))).await {
                                Ok(Ok(())) => {}
                                Ok(Err(_)) | Err(_) => {
                                    tracing::warn!(machine_id = %write_mid, session_id, "agent WebSocket send failed or timed out");
                                    // Unregister & signal shutdown immediately so the read loop never lingers as a zombie.
                                    write_hub.unregister(&write_mid, session_id).await;
                                    break;
                                }
                            }
                        }
                        Err(err) => {
                            tracing::error!(machine_id = %write_mid, error = %err, "failed to serialize panel message");
                        }
                    }
                }
            }
        }
        let _ = tokio::time::timeout(WS_CLOSE_TIMEOUT, ws_tx.close()).await;
    });

    let mut session_boot_id: Option<String> = None;
    // A machine that loses power or network never closes its socket, so silence is the only
    // sign. Agents ping regularly; any frame counts.
    let idle_timeout = state.agent_idle_timeout;
    let mut idle_deadline = Instant::now() + idle_timeout;
    let mut timed_out = false;

    loop {
        tokio::select! {
            biased;
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    tracing::info!(
                        event = "agent.session_revoked",
                        machine_id = %machine_id,
                        session_id,
                        "closing agent session due to replacement, token rotation, or deletion"
                    );
                    break;
                }
            }
            maybe_frame = ws_rx.next() => {
                let Some(frame_res) = maybe_frame else {
                    break;
                };
                match frame_res {
                    Ok(Message::Text(text)) => {
                        features::handle_agent_message(
                            &state,
                            &machine_id,
                            session_id,
                            &mut session_boot_id,
                            &remote_addr,
                            text.as_str(),
                        )
                        .await;
                    }
                    Ok(Message::Binary(bytes)) => {
                        if let Ok(text) = std::str::from_utf8(&bytes) {
                            features::handle_agent_message(
                                &state,
                                &machine_id,
                                session_id,
                                &mut session_boot_id,
                                &remote_addr,
                                text,
                            )
                            .await;
                        }
                    }
                    Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {}
                    Ok(Message::Close(_)) => break,
                    Err(err) => {
                        tracing::debug!(machine_id = %machine_id, error = %err, "agent WebSocket read error");
                        break;
                    }
                }
                // Set after handling, so a slow database is not mistaken for a silent agent.
                idle_deadline = Instant::now() + idle_timeout;
            }
            _ = tokio::time::sleep_until(idle_deadline) => {
                tracing::warn!(
                    event = "agent.timed_out",
                    machine_id = %machine_id,
                    session_id,
                    silent_secs = idle_timeout.as_secs(),
                    "agent went silent; closing its session"
                );
                timed_out = true;
                break;
            }
        }
    }

    state.hub.unregister(&machine_id, session_id).await;
    if tokio::time::timeout(WS_CLOSE_TIMEOUT, &mut writer)
        .await
        .is_err()
    {
        writer.abort();
    }
    state.logs.append(
        &machine_id,
        "disconnected",
        None,
        if timed_out {
            format!(
                "agent silent for {} s, session closed ({remote_addr})",
                idle_timeout.as_secs()
            )
        } else {
            format!("agent WebSocket disconnected ({remote_addr})")
        },
    );
    state.notify.machine_disconnected(&state, &machine_id);
    tracing::info!(
        event = "agent.disconnected",
        machine_id = %machine_id,
        session_id,
        remote_addr = %remote_addr,
        "rose-agent disconnected"
    );
}
