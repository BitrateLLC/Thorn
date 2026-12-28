//! What happens by itself as time goes on: ends, new months, reminders, second tries.

use super::db::Tx;
use super::entities::Instance;
use super::{jobs, now};
use crate::AppState;
use crate::modules::mail::templates::SystemMail;
use crate::modules::notify::notifier::format_time;
use crate::modules::subscriptions::terms;
use crate::shared::errors::AppResult;
use std::time::Duration;

const DAY: i64 = 86_400;
const ROUND: Duration = Duration::from_secs(60);
/// Reminders and tidying up need not be on the minute.
const SLOW_EVERY: u64 = 10;
const KEEP_JOBS_DAYS: i64 = 90;

/// Starts the worker; later calls for the same state do nothing.
pub fn spawn(state: &AppState) {
    if !state.idc.claim_worker() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(ROUND);
        let mut round = 0u64;
        loop {
            interval.tick().await;
            if let Err(e) = pass(&state) {
                tracing::warn!(event = "idc.pass_failed", error = %e, "could not look after the instances");
            }
            if round.is_multiple_of(SLOW_EVERY)
                && let Err(e) = slow_pass(&state).await
            {
                tracing::warn!(event = "idc.pass_failed", error = %e, "could not remind of ending instances");
            }
            round += 1;
        }
    });
}

/// Starts traffic over where a month is full, then compares every instance with what it
/// should be.
pub fn pass(state: &AppState) -> AppResult<()> {
    let ids = state.idc.tx(|tx| {
        let now = now();
        let due: Vec<Instance> = tx.list("WHERE i.traffic_reset_at <= ?1", &[now.into()])?;
        for instance in due {
            tx.run(
                "UPDATE idc.instances SET traffic_used = 0, traffic_reset_at = ?2 WHERE id = ?1",
                &[
                    instance.id.as_str().into(),
                    terms::next_month(instance.created_at, now).into(),
                ],
            )?;
        }
        ids(tx, "", &[])
    })?;
    reconcile_all(state, ids);
    Ok(())
}

pub(super) fn reconcile_waiting(state: &AppState, cluster_id: i64) -> AppResult<()> {
    let ids = state.idc.tx(|tx| {
        ids(
            tx,
            "WHERE i.cluster_id = ?1 AND i.status = 'waiting'",
            &[cluster_id.into()],
        )
    })?;
    reconcile_all(state, ids);
    Ok(())
}

/// The oldest first: they have waited longest for a place.
fn ids(tx: &Tx<'_>, which: &str, params: &[thorn_data::SqlValue]) -> AppResult<Vec<String>> {
    let list: Vec<Instance> = tx.list(&format!("{which} ORDER BY i.created_at"), params)?;
    Ok(list.into_iter().map(|i| i.id).collect())
}

/// One that cannot be handled does not keep the others waiting.
fn reconcile_all(state: &AppState, ids: Vec<String>) {
    for id in ids {
        if let Err(e) = jobs::reconcile(state, &id) {
            tracing::warn!(instance = %id, error = %e, "could not go on with an instance");
        }
    }
}

async fn slow_pass(state: &AppState) -> AppResult<()> {
    let now = now();
    state.idc.tx(|tx| {
        tx.run(
            "DELETE FROM idc.jobs WHERE state <> 'open' AND finished_at < ?1",
            &[(now - KEEP_JOBS_DAYS * DAY).into()],
        )
    })?;
    let Some(days) = state.notify.reminder_days() else {
        return Ok(());
    };
    let ending: Vec<Instance> = state.idc.tx(|tx| {
        tx.list(
            "WHERE i.status = 'active' AND i.expires_at > ?1 AND i.expires_at <= ?2
               AND (i.reminded_for IS NULL OR i.reminded_for <> i.expires_at)",
            &[now.into(), (now + days * DAY).into()],
        )
    })?;
    for instance in ending {
        let (Some(at), Some(user)) = (instance.expires_at, state.iam.get_user(instance.user_id)?)
        else {
            continue;
        };
        let left = (at - now + DAY - 1) / DAY;
        let vars = vec![
            ("instance", instance.name),
            ("expires_at", format_time(at)),
            ("days", left.to_string()),
        ];
        // Not written down if it failed, so a later round tries again.
        if state
            .notify
            .mail_owner(&user, SystemMail::InstanceExpiry, vars)
            .await
        {
            state.idc.tx(|tx| {
                tx.run(
                    "UPDATE idc.instances SET reminded_for = ?2 WHERE id = ?1",
                    &[instance.id.as_str().into(), at.into()],
                )
            })?;
        }
    }
    Ok(())
}
