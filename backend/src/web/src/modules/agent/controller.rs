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
    let (session_id, mut outbound_rx) = state.hub.register(machine_id.clone()).await;
    state.logs.append(
        &machine_id,
        "connected",
        None,
        format!("agent WebSocket connected from {remote_addr}"),
    );

    let (mut ws_tx, mut ws_rx) = socket.split();

    let write_mid = machine_id.clone();
    let writer = tokio::spawn(async move {
        while let Some(msg) = outbound_rx.recv().await {
            match serde_json::to_string(&msg) {
                Ok(text) => {
                    if ws_tx.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                Err(err) => {
                    tracing::error!(machine_id = %write_mid, error = %err, "failed to serialize panel message");
                }
            }
        }
        let _ = ws_tx.close().await;
    });

    while let Some(frame_res) = ws_rx.next().await {
        match frame_res {
            Ok(Message::Text(text)) => {
                features::handle_agent_message(&state, &machine_id, &remote_addr, text.as_str())
                    .await;
            }
            Ok(Message::Binary(bytes)) => {
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    features::handle_agent_message(&state, &machine_id, &remote_addr, text).await;
                }
            }
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {}
            Ok(Message::Close(_)) => break,
            Err(err) => {
                tracing::debug!(machine_id = %machine_id, error = %err, "agent WebSocket read error");
                break;
            }
        }
    }

    state.hub.unregister(&machine_id, session_id).await;
    writer.abort();
    state.logs.append(
        &machine_id,
        "disconnected",
        None,
        format!("agent WebSocket disconnected ({remote_addr})"),
    );
    tracing::info!(
        event = "agent.disconnected",
        machine_id = %machine_id,
        remote_addr = %remote_addr,
        "rose-agent disconnected"
    );
}
