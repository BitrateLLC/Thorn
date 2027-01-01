//! Traffic of machines paid by the hour that are gone. The next one of the same
//! product goes on counting where that one stopped, until its month is over.

use super::entities::Instance;
use super::now;
use crate::modules::subscriptions::terms;
use crate::shared::errors::AppResult;
use crate::shared::tx::{Cols, Entity, Tx};

struct Meter {
    id: i64,
    used: i64,
    bonus_gb: i64,
    anchor: i64,
}

impl Entity for Meter {
    const SELECT: &'static str = "id, used, bonus_gb, anchor FROM idc.traffic_meters";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            used: c.int()?,
            bonus_gb: c.int()?,
            anchor: c.int()?,
        })
    }
}

/// Keeps what a machine used, when its owner deletes it or lets it end.
pub(super) fn keep(tx: &Tx<'_>, instance: &Instance) -> AppResult<()> {
    // One that was not built yet may have taken over a meter of its own.
    let reset_at = instance
        .traffic_reset_at
        .unwrap_or_else(|| terms::next_month(instance.traffic_anchor(), instance.created_at));
    if instance.traffic_used <= 0 && instance.bonus_gb <= 0 || reset_at <= now() {
        return Ok(());
    }
    // As what it was bought: upgrading it first is no way around this. None if that product is
    // gone, and with it any way to get another.
    let product_id = tx.count(
        "SELECT product_id FROM idc.orders
         WHERE instance_id = ?1 AND kind = 'new' AND product_id IS NOT NULL",
        &[instance.id.as_str().into()],
    )?;
    if product_id == 0 {
        return Ok(());
    }
    tx.insert(
        "INSERT INTO idc.traffic_meters (user_id, product_id, used, bonus_gb, anchor, reset_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        &[
            instance.user_id.into(),
            product_id.into(),
            instance.traffic_used.into(),
            instance.bonus_gb.into(),
            instance.traffic_anchor().into(),
            reset_at.into(),
        ],
    )?;
    Ok(())
}

/// Lets a new machine go on from one that was deleted, if there is one.
pub(super) fn take(tx: &Tx<'_>, user_id: i64, product_id: i64, instance_id: &str) -> AppResult<()> {
    let meter: Option<Meter> = tx.one(
        "WHERE user_id = ?1 AND product_id = ?2 AND reset_at > ?3 ORDER BY used, id LIMIT 1",
        &[user_id.into(), product_id.into(), now().into()],
    )?;
    let Some(meter) = meter else { return Ok(()) };
    tx.run(
        "UPDATE idc.instances SET traffic_used = ?2, bonus_gb = ?3, traffic_anchor = ?4
         WHERE id = ?1",
        &[
            instance_id.into(),
            meter.used.into(),
            meter.bonus_gb.into(),
            meter.anchor.into(),
        ],
    )?;
    tx.run(
        "DELETE FROM idc.traffic_meters WHERE id = ?1",
        &[meter.id.into()],
    )?;
    Ok(())
}

pub(super) fn clean_up(tx: &Tx<'_>) -> AppResult<()> {
    tx.run(
        "DELETE FROM idc.traffic_meters WHERE reset_at <= ?1",
        &[now().into()],
    )?;
    Ok(())
}

pub(super) fn forget_user(tx: &Tx<'_>, user_id: i64) -> AppResult<()> {
    tx.run(
        "DELETE FROM idc.traffic_meters WHERE user_id = ?1",
        &[user_id.into()],
    )?;
    Ok(())
}
