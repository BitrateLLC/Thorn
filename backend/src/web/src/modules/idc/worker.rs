//! What happens by itself as time goes on: ends, new months, reminders, second tries.

use super::catalog::load_settings;
use super::entities::{Instance, MISSING_AFTER_SECS};
use super::{drift, hourly, jobs, maintenance, meters, now, orders, rdns};
use crate::AppState;
use crate::modules::balance::topups;
use crate::modules::mail::templates::SystemMail;
use crate::modules::notify::notifier::format_time;
use crate::modules::subscriptions::terms;
use crate::shared::errors::AppResult;
use crate::shared::tx::Tx;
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
    // On its own: agents may take their time to answer.
    let other = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(ROUND);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if let Err(e) = drift::round(&other).await {
                tracing::warn!(event = "idc.pass_failed", error = %e, "could not compare the machines");
            }
        }
    });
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
                tracing::warn!(event = "idc.pass_failed", error = %e, "could not look after what ends");
            }
            round += 1;
        }
    });
}

/// What an administrator reads about a machine that is not there.
const GONE: &str = "PVE 里找不到这台机器，可能被手动删除了";

/// Tells of machines that were deleted by hand, once each.
fn missing(tx: &Tx<'_>, now: i64) -> AppResult<Vec<Instance>> {
    tx.run(
        "UPDATE idc.instances SET note = '' WHERE note = ?1 AND missing_since IS NULL",
        &[GONE.into()],
    )?;
    let gone: Vec<Instance> = tx.list(
        "WHERE i.status = 'active' AND i.missing_since <= ?1 AND i.note <> ?2",
        &[(now - MISSING_AFTER_SECS).into(), GONE.into()],
    )?;
    for instance in &gone {
        tx.run(
            "UPDATE idc.instances SET note = ?2 WHERE id = ?1",
            &[instance.id.as_str().into(), GONE.into()],
        )?;
    }
    Ok(gone)
}

/// Starts traffic over where a month is full, then compares every instance with what it
/// should be.
pub fn pass(state: &AppState) -> AppResult<()> {
    let (ids, gone) = state.idc.tx(|tx| {
        let now = now();
        let hours = load_settings(tx)?.cancel_after_hours;
        if hours > 0 {
            orders::cancel_old(tx, now - hours * 3600)?;
            topups::cancel_old(tx, now - hours * 3600)?;
        }
        let due: Vec<Instance> = tx.list("WHERE i.traffic_reset_at <= ?1", &[now.into()])?;
        for instance in due {
            tx.run(
                "UPDATE idc.instances SET traffic_used = 0, bonus_gb = 0, traffic_reset_at = ?2
                 WHERE id = ?1",
                &[
                    instance.id.as_str().into(),
                    terms::next_month(instance.traffic_anchor(), now).into(),
                ],
            )?;
        }
        Ok((ids(tx, "", &[])?, missing(tx, now)?))
    })?;
    for instance in gone {
        state
            .notify
            .idc_problem(&instance.name, &instance.username, GONE);
        state.idc.changed(Some(instance.user_id));
    }
    // Before they are compared: one that is paid just now must not stop.
    hourly::charge_all(state)?;
    reconcile_all(state, ids);
    for cluster_id in state.idc.emptying()? {
        maintenance::go_on(state, cluster_id)?;
    }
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

/// What need not be on the minute.
pub async fn slow_pass(state: &AppState) -> AppResult<()> {
    let now = now();
    state.idc.tx(|tx| {
        tx.run(
            "DELETE FROM idc.jobs WHERE state <> 'open' AND finished_at < ?1",
            &[(now - KEEP_JOBS_DAYS * DAY).into()],
        )?;
        meters::clean_up(tx)?;
        tx.run(
            "DELETE FROM idc.chores WHERE state <> 'open' AND finished_at < ?1",
            &[(now - KEEP_JOBS_DAYS * DAY).into()],
        )
    })?;
    renew_by_itself(state, now).await?;
    warn_of_deletion(state, now).await?;
    remind(state, now).await?;
    rdns::clean_up(state).await
}

/// Pays the next term of those whose owners wanted that. When the balance was too low it is
/// tried again until some days after the end, so that topping up is all it takes.
async fn renew_by_itself(state: &AppState, now: i64) -> AppResult<()> {
    let ending: Vec<Instance> = state.idc.tx(|tx| {
        tx.list(
            "WHERE i.auto_renew = 1 AND i.hourly_cents IS NULL AND i.held = 0 AND i.status = 'active'
               AND i.expires_at > ?1 AND i.expires_at <= ?2",
            &[(now - 3 * DAY).into(), (now + DAY).into()],
        )
    })?;
    for instance in ending {
        let (Some(at), Some(user)) = (instance.expires_at, state.iam.get_user(instance.user_id)?)
        else {
            continue;
        };
        let cost = match orders::renew_from_balance(state, &user, &instance).await {
            Ok(Ok(())) => continue,
            Ok(Err(cost)) => cost,
            Err(e) => {
                tracing::warn!(instance = %instance.id, error = %e, "could not renew an instance by itself");
                continue;
            }
        };
        if instance.renew_failed_for == Some(at) {
            continue;
        }
        let vars = vec![
            ("instance", instance.name),
            (
                "amount",
                format!("{:.2} {}", cost as f64 / 100.0, instance.currency),
            ),
            ("expires_at", format_time(at)),
        ];
        let unreachable = !state.notify.can_mail(&user);
        if unreachable
            || state
                .notify
                .mail_owner(&user, SystemMail::RenewFailed, vars)
                .await
        {
            state.idc.tx(|tx| {
                tx.run(
                    "UPDATE idc.instances SET renew_failed_for = ?2 WHERE id = ?1",
                    &[instance.id.as_str().into(), at.into()],
                )
            })?;
        }
    }
    Ok(())
}

/// Nothing is deleted without telling its owner some days before; see [`jobs`]. That also
/// holds for everything that ended long before deleting was switched on.
async fn warn_of_deletion(state: &AppState, now: i64) -> AppResult<()> {
    /// A mail that cannot be sent does not keep a machine for ever.
    const GIVE_UP_DAYS: i64 = 7;
    let (days, ending) = state.idc.tx(|tx| {
        let days = load_settings(tx)?.delete_after_days;
        if days == 0 {
            // Should it be switched on again, everyone is told anew.
            tx.run(
                "UPDATE idc.instances SET warned_at = NULL WHERE warned_at IS NOT NULL",
                &[],
            )?;
            return Ok((days, Vec::new()));
        }
        let ended = now - (days - days.min(jobs::WARN_DAYS)) * DAY;
        let ending: Vec<Instance> = tx.list(
            "WHERE i.status IN ('active', 'failed') AND i.expires_at <= ?1
               AND i.warned_at IS NULL",
            &[ended.into()],
        )?;
        Ok((days, ending))
    })?;
    for instance in ending {
        let at = instance.expires_at.unwrap_or(now);
        let delete_at = (at + days * DAY).max(now + days.min(jobs::WARN_DAYS) * DAY);
        if let Some(user) = state.iam.get_user(instance.user_id)?
            && state.notify.can_mail(&user)
        {
            let vars = vec![
                ("instance", instance.name),
                ("delete_at", format_time(delete_at)),
            ];
            let sent = state
                .notify
                .mail_owner(&user, SystemMail::InstanceDeleteSoon, vars)
                .await;
            if !sent && now < at + (days + GIVE_UP_DAYS) * DAY {
                continue;
            }
        }
        state.idc.tx(|tx| {
            tx.run(
                "UPDATE idc.instances SET warned_at = ?2 WHERE id = ?1",
                &[instance.id.as_str().into(), now.into()],
            )
        })?;
    }
    Ok(())
}

async fn remind(state: &AppState, now: i64) -> AppResult<()> {
    let Some(days) = state.notify.reminder_days() else {
        return Ok(());
    };
    let ending: Vec<Instance> = state.idc.tx(|tx| {
        tx.list(
            "WHERE i.status = 'active' AND (i.hourly_cents IS NULL OR i.auto_renew = 0)
               AND i.expires_at > ?1 AND i.expires_at <= ?2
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
