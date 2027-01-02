//! Brings agents in line with the database.
//!
//! Features save their change and call `state.sync.changed(..)`; nothing else pushes to an
//! agent. One worker collects changes that arrive together, works out what every connected
//! machine should run, and sends only what differs from what that machine last received:
//! `update_users` when only user lists changed, the whole `sync_nodes` otherwise.

mod desired;
mod worker;

pub use desired::{DesiredState, build_desired_state};
pub use worker::{deliver_pending, spawn_worker};

use crate::AppState;
use crate::modules::machines::contracts::DispatchResult;
use crate::shared::errors::AppResult;

/// The nodes or routing of this machine changed. Reports whether it will get them now.
pub async fn machine_state_changed(
    state: &AppState,
    machine_id: &str,
    reason: &str,
) -> AppResult<DispatchResult> {
    state.sync.changed(reason);
    dispatch_result(state, machine_id, reason).await
}

/// Sends this machine its whole state again.
pub async fn resend(state: &AppState, machine_id: &str, reason: &str) -> AppResult<DispatchResult> {
    state.sync.resend(machine_id, reason);
    dispatch_result(state, machine_id, reason).await
}

async fn dispatch_result(
    state: &AppState,
    machine_id: &str,
    reason: &str,
) -> AppResult<DispatchResult> {
    let machine = state.machines.require(machine_id)?;
    let node_count = state
        .nodes
        .list(Some(machine_id))?
        .iter()
        .filter(|n| n.enabled)
        .count();
    let pushed = state.hub.is_online(machine_id).await;
    if !pushed {
        // The worker logs what it sends; an offline machine gets its state when it connects.
        state.logs.append(
            machine_id,
            "sync_nodes",
            Some(machine.desired_revision),
            format!("{reason}: {node_count} enabled node(s), queued (agent offline)"),
        );
    }
    Ok(DispatchResult {
        machine_id: machine.machine_id,
        revision: machine.desired_revision,
        pushed,
        node_count,
        needs_upgrade: false,
    })
}
