//! Machines without a term. They are paid from the balance a day ahead, or as far as it
//! reaches, and `expires_at` says how far that is: when nothing more comes, they stop like
//! any other that ended, and go on by themselves once there is money again. What is left of
//! the day goes back when one is deleted. Whoever is given one is not charged before they
//! say so (`auto_renew`).

use super::entities::*;
use super::now;
use crate::AppState;
use crate::modules::balance::ledger;
use crate::modules::mail::templates::SystemMail;
use crate::modules::notify::notifier::format_time;
use crate::shared::errors::AppResult;
use crate::shared::tx::Tx;

pub(super) const HOUR: i64 = 3600;
/// Paid at once, and needed to get one.
pub(super) const HOURS_AHEAD: i64 = 24;

/// Looks for those that are paid for less than another hour.
pub(super) fn charge_all(state: &AppState) -> AppResult<()> {
    let due: Vec<Instance> = state.idc.tx(|tx| {
        tx.list(
            "WHERE i.hourly_cents IS NOT NULL AND i.auto_renew = 1 AND i.status = 'active'
               AND i.held = 0
               AND i.expires_at <= ?1 ORDER BY i.created_at, i.id",
            &[(now() + HOUR).into()],
        )
    })?;
    for instance in due {
        if instance.missing(now()) {
            continue;
        }
        let charged = state.idc.tx(|tx| charge(tx, &instance.id));
        let (until, cost) = match charged {
            // Nothing there: it stops by itself, and its owner is told of that.
            Ok(None) => continue,
            Ok(Some(Charge { short: None, .. })) => {
                state.idc.changed(Some(instance.user_id));
                continue;
            }
            Ok(Some(Charge {
                until,
                short: Some(cost),
            })) => (until, cost),
            Err(e) => {
                tracing::warn!(instance = %instance.id, error = %e, "could not charge for an instance");
                continue;
            }
        };
        state.idc.changed(Some(instance.user_id));
        let amount = format!("{:.2} {}", cost as f64 / 100.0, instance.currency);
        let vars = vec![
            ("instance", instance.name),
            ("amount", amount),
            ("expires_at", format_time(until)),
        ];
        super::jobs::mail_owner(state, instance.user_id, SystemMail::RenewFailed, vars);
    }
    Ok(())
}

struct Charge {
    until: i64,
    /// What a day costs, if the balance was not enough for one.
    short: Option<i64>,
}

fn charge(tx: &Tx<'_>, id: &str) -> AppResult<Option<Charge>> {
    let now = now();
    let instance = require_instance(tx, id)?;
    let (Some(hour), Some(end)) = (instance.hour(), instance.expires_at) else {
        return Ok(None);
    };
    if instance.status != Status::Active || !instance.auto_renew || end > now + HOUR {
        return Ok(None);
    }
    let held = ledger::held(tx, instance.user_id, &instance.currency)?;
    let hours = (held / hour.max(1)).min(HOURS_AHEAD);
    if hours <= 0 {
        return Ok(None);
    }
    let note = format!("按小时计费 · {} · {hours} 小时", instance.name);
    if !move_money(tx, &instance, -hours * hour, ledger::Kind::Payment, &note)? {
        return Ok(None);
    }
    let until = end.max(now) + hours * HOUR;
    tx.run(
        "UPDATE idc.instances SET expires_at = ?2, retry_at = NULL, warned_at = NULL,
             updated_at = ?3, charged_at = ?3 WHERE id = ?1",
        &[id.into(), until.into(), now.into()],
    )?;
    Ok(Some(Charge {
        until,
        short: (hours < HOURS_AHEAD).then_some(HOURS_AHEAD * hour),
    }))
}

/// Gives back the whole hours that were paid but not used, when a machine is to be deleted.
pub(super) fn give_back(tx: &Tx<'_>, instance: &Instance) -> AppResult<()> {
    let (Some(cents), Some(end)) = (instance.hourly_cents, instance.expires_at) else {
        return Ok(());
    };
    let hours = (end - unused_from(instance)) / HOUR;
    if instance.status == Status::Deleting || hours <= 0 {
        return Ok(());
    }
    // Rounded down, where charging rounds up: nobody is to earn from it.
    let hour = cents + (instance.monthly() - instance.price_cents) / (30 * 24);
    let note = format!("退回未用完的 {hours} 小时 · {}", instance.name);
    move_money(tx, instance, hours * hour, ledger::Kind::Refund, &note)?;
    Ok(())
}

/// From when on the time of a machine was paid and neither used nor given back.
fn unused_from(instance: &Instance) -> i64 {
    // One that never was there was not used either.
    let built = instance.traffic_reset_at.is_some();
    let from = if built { now() } else { instance.created_at };
    from.max(instance.free_until.unwrap_or(0))
}

/// Writes down that the time an order paid for is free of charge now that its money went
/// back, so that it does not go back once more with the machine.
pub(super) fn refunded(tx: &Tx<'_>, order: &Order) -> AppResult<()> {
    let for_time = matches!(order.kind.as_str(), "new" | "upgrade" | "disk" | "address");
    let Some(id) = order.instance_id.as_deref().filter(|_| for_time) else {
        return Ok(());
    };
    // Otherwise nothing came of it.
    if !order.problem.is_empty() {
        return Ok(());
    }
    let instance: Option<Instance> = tx.one("WHERE i.id = ?1", &[id.into()])?;
    let Some(instance) = instance else {
        return Ok(());
    };
    let (Some(hour), Some(end)) = (instance.hour(), instance.expires_at) else {
        return Ok(());
    };
    let settled_at = tx.count(
        "SELECT updated_at FROM idc.orders WHERE id = ?1",
        &[order.id.into()],
    )?;
    // Charged since: then the time of the order was used up.
    if instance.charged_at.is_some_and(|at| at > settled_at) {
        return Ok(());
    }
    let time = order.amount_cents.saturating_mul(HOUR) / hour.max(1);
    let until = unused_from(&instance).saturating_add(time).min(end);
    tx.run(
        "UPDATE idc.instances SET free_until = ?2 WHERE id = ?1",
        &[id.into(), until.into()],
    )?;
    Ok(())
}

/// Moves the end of a machine after an order made `before` into `after`: what is left and what
/// the order cost are worth the same as ever, at the new price. So nobody earns from it, also
/// if the order was paid late or prices changed meanwhile.
pub(super) fn spend(
    tx: &Tx<'_>,
    order: &Order,
    (before, old): (&Instance, i64),
    new: i64,
) -> AppResult<()> {
    let now = now();
    let left = |at: Option<i64>| i128::from((at.unwrap_or(0) - now).max(0)) * i128::from(old);
    let lasts = |worth: i128| {
        let time = i64::try_from(worth / i128::from(new.max(1))).unwrap_or(i64::MAX);
        now.saturating_add(time)
    };
    let paid = i128::from(order.amount_cents) * i128::from(HOUR);
    let free = before.free_until.filter(|&at| at > now);
    tx.run(
        "UPDATE idc.instances SET expires_at = ?2, free_until = ?3, warned_at = NULL
         WHERE id = ?1",
        &[
            before.id.as_str().into(),
            lasts(left(before.expires_at) + paid).into(),
            free.map(|at| lasts(left(Some(at)))).into(),
        ],
    )?;
    Ok(())
}

fn move_money(
    tx: &Tx<'_>,
    instance: &Instance,
    cents: i64,
    kind: ledger::Kind,
    note: &str,
) -> AppResult<bool> {
    ledger::change(
        tx,
        &ledger::Change {
            user_id: instance.user_id,
            currency: &instance.currency,
            cents,
            kind,
            order_no: None,
            note,
            actor: "",
        },
    )
}
