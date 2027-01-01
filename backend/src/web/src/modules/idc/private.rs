//! The private networks: the machines of one customer on one cluster reach each other through
//! a card of their own, in a VLAN that is theirs alone.

use super::entities::*;
use super::instances::Caller;
use super::{jobs, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::Tx;
use std::net::{IpAddr, Ipv4Addr};
use thorn_data::SqlValue;
use thorn_idc_protocol::{self as protocol, Cidr, PrivateCard};

/// The same for everyone: nobody sees the network of anybody else.
const BASE: [u8; 3] = [10, 66, 0];
const PREFIX: u8 = 24;

pub(super) fn checked_range(
    tx: &Tx<'_>,
    cluster: Option<i64>,
    range: Option<PrivateRange>,
) -> AppResult<Option<PrivateRange>> {
    let used = match cluster {
        Some(id) => tx.count(
            "SELECT COUNT(*) FROM idc.instances WHERE cluster_id = ?1 AND private_ip IS NOT NULL",
            &[id.into()],
        )?,
        None => 0,
    };
    let Some(mut range) = range else {
        if used > 0 {
            return Err(AppError::conflict(format!(
                "还有 {used} 台云主机在私有网络里，不能关闭"
            )));
        }
        return Ok(None);
    };
    range.bridge = super::catalog::checked_bridge(&range.bridge)?;
    if !(2..=4094).contains(&range.first_vlan)
        || !(range.first_vlan..=4094).contains(&range.last_vlan)
    {
        return Err(AppError::bad_request("私有网络的 VLAN 需在 2~4094 之间"));
    }
    if let Some(id) = cluster {
        let pools: Vec<Pool> = tx.list("WHERE cluster_id = ?1", &[id.into()])?;
        if let Some(pool) = pools.iter().find(|p| is_inside(&range, &p.bridge, p.vlan)) {
            return Err(AppError::conflict(format!(
                "IP 池「{}」用着这段 VLAN，请换一段",
                pool.name
            )));
        }
    }
    Ok(Some(range))
}

/// Whether a pool on this bridge would be in the network of some customer.
pub(super) fn is_inside(range: &PrivateRange, bridge: &str, vlan: Option<i64>) -> bool {
    let vlans = range.first_vlan..=range.last_vlan;
    range.bridge == bridge && vlan.is_some_and(|v| vlans.contains(&v))
}

pub(super) fn is_offered(cluster: &Cluster, instance: &Instance) -> bool {
    !instance.container && cluster.private.is_some() && cluster.can(protocol::PRIVATE)
}

/// Puts a machine into the private network of its owner or takes it out.
pub fn set(state: &AppState, caller: Caller<'_>, id: &str, on: bool) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = caller.instance(tx, id)?;
        let cluster = require_cluster(tx, instance.cluster_id)?;
        if instance.status != Status::Active || instance.missing(now()) {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        if open_job(tx, id)?.is_some() {
            return Err(AppError::conflict("上一个操作还没有完成"));
        }
        if on == instance.private_ip.is_some() {
            return Ok(instance.user_id);
        }
        let address = match &cluster.private {
            _ if !on => None,
            Some(range) if is_offered(&cluster, &instance) => {
                claim_vlan(tx, &cluster, range, instance.user_id)?;
                Some(free_address(tx, &instance)?)
            }
            _ => return Err(AppError::conflict("这台云主机不能加入私有网络")),
        };
        tx.run(
            "UPDATE idc.instances SET private_ip = ?2, retry_at = NULL, updated_at = ?3
             WHERE id = ?1",
            &[id.into(), address.into(), now().into()],
        )?;
        Ok(instance.user_id)
    })?;
    jobs::reconcile(state, id)?;
    state.idc.changed(Some(owner));
    Ok(())
}

fn whose(cluster_id: i64, user_id: i64) -> [SqlValue; 2] {
    [cluster_id.into(), user_id.into()]
}

fn vlan_of(tx: &Tx<'_>, cluster_id: i64, user_id: i64) -> AppResult<Option<i64>> {
    // There is no VLAN 0.
    let vlan = tx.count(
        "SELECT vlan FROM idc.private_networks WHERE cluster_id = ?1 AND user_id = ?2",
        &whose(cluster_id, user_id),
    )?;
    Ok((vlan > 0).then_some(vlan))
}

fn claim_vlan(tx: &Tx<'_>, cluster: &Cluster, range: &PrivateRange, user_id: i64) -> AppResult<()> {
    if vlan_of(tx, cluster.id, user_id)?.is_some() {
        return Ok(());
    }
    let rows =
        tx.0.query(
            "SELECT vlan FROM idc.private_networks WHERE cluster_id = ?1",
            &[cluster.id.into()],
        )
        .map_err(AppError::from_db)?;
    let taken: Vec<i64> = rows.iter().filter_map(|r| r.get_i64(0).ok()).collect();
    let free = (range.first_vlan..=range.last_vlan).find(|v| !taken.contains(v));
    let free = free.ok_or_else(|| AppError::conflict("机房的私有网络已分完，请联系客服"))?;
    tx.run(
        "INSERT INTO idc.private_networks (cluster_id, user_id, vlan) VALUES (?1, ?2, ?3)",
        &[cluster.id.into(), user_id.into(), free.into()],
    )?;
    Ok(())
}

fn free_address(tx: &Tx<'_>, instance: &Instance) -> AppResult<String> {
    let others: Vec<Instance> = tx.list(
        "WHERE i.cluster_id = ?1 AND i.user_id = ?2 AND i.private_ip IS NOT NULL",
        &whose(instance.cluster_id, instance.user_id),
    )?;
    let taken: Vec<String> = others.into_iter().filter_map(|i| i.private_ip).collect();
    let [a, b, c] = BASE;
    // The first one is where people look for a gateway.
    (2..=254)
        .map(|n| Ipv4Addr::new(a, b, c, n).to_string())
        .find(|ip| !taken.contains(ip))
        .ok_or_else(|| AppError::conflict("私有网络里已经有 253 台云主机"))
}

/// The second card an instance should have.
pub(super) fn card_of(tx: &Tx<'_>, instance: &Instance) -> AppResult<Option<PrivateCard>> {
    let Some(address) = &instance.private_ip else {
        return Ok(None);
    };
    let cluster = require_cluster(tx, instance.cluster_id)?;
    let vlan = vlan_of(tx, instance.cluster_id, instance.user_id)?;
    let offered = is_offered(&cluster, instance);
    let (Some(range), Some(vlan), true) = (cluster.private, vlan, offered) else {
        return Ok(None);
    };
    let addr: IpAddr = address
        .parse()
        .map_err(|_| AppError::internal("stored address is invalid"))?;
    Ok(Some(PrivateCard {
        bridge: range.bridge,
        vlan: vlan as u16,
        address: Cidr {
            addr,
            prefix: PREFIX,
        },
    }))
}

/// Somebody else may have the VLAN of a user who has no machine left there.
pub(super) fn tidy(tx: &Tx<'_>, cluster_id: i64, user_id: i64) -> AppResult<()> {
    tx.run(
        "DELETE FROM idc.private_networks WHERE cluster_id = ?1 AND user_id = ?2
           AND NOT EXISTS (SELECT 1 FROM idc.instances
                           WHERE cluster_id = ?1 AND user_id = ?2)",
        &whose(cluster_id, user_id),
    )?;
    Ok(())
}
