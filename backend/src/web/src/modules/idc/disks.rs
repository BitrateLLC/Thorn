//! Data disks: disks a customer adds to a machine, pays for by the month, and keeps when the
//! system is installed anew.

use super::capacity::{Room, Want};
use super::contracts::*;
use super::entities::*;
use super::instances::Caller;
use super::orders::{self, NewOrder};
use super::{jobs, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_uuid_v4;
use crate::shared::tx::{Tx, json};
use thorn_data::entities::UserEntity;
use thorn_idc_protocol::{self as protocol, Action, DataDisk};

/// Every kind of controller has room for so many.
const MOST: usize = 8;
const BIGGEST_GB: i64 = 1 << 20;
const DEAREST_CENTS: i64 = 10_000_000_000;

pub(super) fn checked_offer(
    offer: Option<DiskOffer>,
    container: bool,
) -> AppResult<Option<DiskOffer>> {
    let Some(offer) = offer else {
        return Ok(None);
    };
    if container {
        return Err(AppError::bad_request("容器不支持数据盘"));
    }
    let fine = (1..=100_000).contains(&offer.step_gb)
        && (1..=DEAREST_CENTS).contains(&offer.price_cents)
        && (offer.step_gb..=BIGGEST_GB).contains(&offer.max_gb)
        && (1..=MOST as i64).contains(&offer.max_disks);
    if !fine {
        return Err(AppError::bad_request(format!(
            "数据盘的步长和价格要大于 0，单盘上限不能小于步长，每台最多 {MOST} 块"
        )));
    }
    Ok(Some(offer))
}

/// What can be bought for this instance now.
pub(super) fn offer_for(
    instance: &Instance,
    product: Option<&Product>,
    cluster: Option<&Cluster>,
) -> Option<DiskOffer> {
    let able = !instance.container && cluster.is_some_and(|c| c.can(protocol::DISKS));
    product?.disks.clone().filter(|_| able)
}

pub(super) fn save(tx: &Tx<'_>, id: &str, disks: &[InstanceDisk]) -> AppResult<()> {
    tx.run(
        "UPDATE idc.instances SET disks_json = ?2, retry_at = NULL, updated_at = ?3
         WHERE id = ?1",
        &[id.into(), json(&disks), now().into()],
    )?;
    Ok(())
}

fn new_id() -> String {
    generate_uuid_v4().replace('-', "")[..12].to_string()
}

/// Whether the node has room for so many GB more next to what the machine has.
fn has_room(tx: &Tx<'_>, instance: &Instance, more_gb: i64) -> AppResult<bool> {
    let cluster = require_cluster(tx, instance.cluster_id)?;
    let Some(node) = &instance.node else {
        return Ok(false);
    };
    let want = Want {
        // It has that already.
        memory_mb: 0,
        disk_gb: instance.size.disk_gb + instance.data_gb() + more_gb,
        growth_gb: more_gb,
        storage: instance.storage.as_deref(),
        nodes: &[],
        bridges: Vec::new(),
        image: None,
    };
    let room = Room::of(tx, &cluster, &instance.id)?;
    Ok(room.fits_on(&want, node).is_ok())
}

// ---- Buying ----

/// What a new or bigger disk comes to.
struct Purchase {
    instance: Instance,
    /// With the disk.
    after: Instance,
    end: i64,
    disk: DiskOrder,
}

impl Purchase {
    fn amount(&self) -> i64 {
        orders::cost(&self.instance, &self.after, self.end)
    }
}

fn purchase(tx: &Tx<'_>, user: &UserEntity, id: &str, choice: &DiskChoice) -> AppResult<Purchase> {
    let (instance, end) = orders::upgradable(tx, user, id)?;
    let product = require_product(tx, instance.product_id)?;
    let cluster = require_cluster(tx, instance.cluster_id)?;
    let Some(offer) = offer_for(&instance, Some(&product), Some(&cluster)) else {
        return Err(AppError::conflict("这台云主机不能加购数据盘"));
    };
    let (disk_id, has, costs) = match &choice.disk {
        Some(disk_id) => {
            let disk = usable(&instance, disk_id)?;
            (disk_id.clone(), disk.gb, disk.price_cents)
        }
        None if instance.disks.len() as i64 >= offer.max_disks => {
            return Err(AppError::conflict(format!(
                "最多 {} 块数据盘",
                offer.max_disks
            )));
        }
        None => (new_id(), 0, 0),
    };
    // The range first: it is any number, and some would overflow.
    let bigger = choice.gb > has && choice.gb <= offer.max_gb;
    if !bigger || (choice.gb - has) % offer.step_gb != 0 {
        return Err(AppError::bad_request(format!(
            "数据盘只能扩大，每次加 {} GB 的整数倍，单盘最大 {} GB",
            offer.step_gb, offer.max_gb
        )));
    }
    let more = choice.gb - has;
    if !has_room(tx, &instance, more)? {
        return Err(AppError::conflict("所在节点的硬盘空间不够，暂时不能加购"));
    }
    // What is there keeps its price.
    let price_cents = costs + more / offer.step_gb * offer.price_cents;
    let disk = DiskOrder {
        id: disk_id,
        had_gb: has,
        gb: choice.gb,
        price_cents,
    };
    Ok(Purchase {
        after: with_disk(&instance, &disk),
        disk,
        instance,
        end,
    })
}

/// The instance as it is once it has this disk.
fn with_disk(instance: &Instance, bought: &DiskOrder) -> Instance {
    let mut after = instance.clone();
    let mut disks = after.disks.iter_mut();
    match disks.find(|d| d.id == bought.id && !d.deleting) {
        Some(disk) => (disk.gb, disk.price_cents) = (bought.gb, bought.price_cents),
        None => {
            let disk = InstanceDisk::new(&bought.id, bought.gb, bought.price_cents);
            after.disks.push(disk);
        }
    }
    after
}

fn usable<'a>(instance: &'a Instance, disk_id: &str) -> AppResult<&'a InstanceDisk> {
    let disk = instance.disks.iter().find(|d| d.id == disk_id);
    let disk = disk.ok_or_else(|| AppError::not_found("数据盘不存在"))?;
    if disk.deleting {
        return Err(AppError::conflict("这块数据盘正在删除"));
    }
    if disk.lost {
        return Err(AppError::conflict("机房里找不到这块数据盘，请联系客服"));
    }
    Ok(disk)
}

pub fn quote(
    state: &AppState,
    user: &UserEntity,
    id: &str,
    choice: &DiskChoice,
) -> AppResult<AddOnQuoteView> {
    state.idc.tx(|tx| {
        let p = purchase(tx, user, id, choice)?;
        Ok(AddOnQuoteView {
            amount_cents: p.amount(),
            price_cents: p.disk.price_cents,
            monthly_cents: p.after.monthly(),
        })
    })
}

pub async fn buy(
    state: &AppState,
    user: &UserEntity,
    id: &str,
    req: BuyDiskReq,
) -> AppResult<OrderView> {
    let make = |tx: &Tx<'_>| {
        let p = purchase(tx, user, id, &req.choice)?;
        orders::refuse_others(tx, id, orders::PRICED)?;
        let what = match p.disk.had_gb {
            0 => format!("{} GB", p.disk.gb),
            had => format!("{had} → {} GB", p.disk.gb),
        };
        Ok(NewOrder {
            kind: "disk",
            product_id: p.instance.product_id,
            instance_id: Some(id),
            title: format!("数据盘 {} · {what}", p.instance.name),
            months: 0,
            amount_cents: p.amount(),
            currency: p.instance.currency.clone(),
            config: OrderConfig {
                basis: Some(Basis {
                    price_cents: p.instance.monthly(),
                    expires_at: p.end,
                }),
                hourly_cents: p.instance.hourly_cents,
                disk: Some(p.disk),
                ..OrderConfig::default()
            },
            offer: None,
        })
    };
    orders::place(state, user, &req.payment_provider, None, make).await
}

/// Writes down the disk that was paid for.
pub(super) fn hand_over(tx: &Tx<'_>, order: &Order) -> AppResult<orders::Done> {
    let id = order.instance_id.as_deref().unwrap_or_default();
    let instance: Option<Instance> =
        tx.one("WHERE i.id = ?1 AND i.status = 'active'", &[id.into()])?;
    let (Some(instance), Some(basis), Some(bought)) =
        (instance, order.config.basis, &order.config.disk)
    else {
        return Ok(Err("云主机已删除或正在重装"));
    };
    let mut disks = instance.disks.iter();
    let has = disks.find(|d| d.id == bought.id && !d.deleting);
    let had_gb = has.map_or(0, |d| d.gb);
    if instance.monthly() != basis.price_cents || had_gb != bought.had_gb {
        return Ok(Err("云主机的配置已经变过"));
    }
    if !has_room(tx, &instance, bought.gb - had_gb)? {
        return Ok(Err("节点的硬盘空间不够"));
    }
    let after = with_disk(&instance, bought);
    save(tx, id, &after.disks)?;
    orders::set_end(tx, order, &basis, &instance, &after)?;
    Ok(Ok(instance.id))
}

// ---- Without an order ----

/// An administrator adds a disk, or makes one bigger or gives it another price.
pub fn set(state: &AppState, id: &str, req: SetDiskReq) -> AppResult<()> {
    if !(1..=BIGGEST_GB).contains(&req.gb) || !(0..=DEAREST_CENTS).contains(&req.price_cents) {
        return Err(AppError::bad_request("数据盘的大小或价格超出允许范围"));
    }
    change(state, Caller::Admin(""), id, |tx, instance| {
        if instance.container {
            return Err(AppError::conflict("容器不支持数据盘"));
        }
        if !require_cluster(tx, instance.cluster_id)?.can(protocol::DISKS) {
            return Err(AppError::conflict("机房的 Orris 版本太旧，不支持数据盘"));
        }
        let mut disks = instance.disks.clone();
        let had_gb = match &req.disk {
            Some(disk_id) => usable(instance, disk_id)?.gb,
            None if disks.len() >= MOST => {
                return Err(AppError::conflict(format!("最多 {MOST} 块数据盘")));
            }
            None => 0,
        };
        if req.gb < had_gb {
            return Err(AppError::bad_request("硬盘只能扩大，不能缩小"));
        }
        if req.gb > had_gb && !has_room(tx, instance, req.gb - had_gb)? {
            return Err(AppError::conflict("所在节点的硬盘空间不够"));
        }
        let wanted = req.disk.as_deref();
        match disks.iter_mut().find(|d| Some(d.id.as_str()) == wanted) {
            Some(disk) => (disk.gb, disk.price_cents) = (req.gb, req.price_cents),
            None => disks.push(InstanceDisk::new(&new_id(), req.gb, req.price_cents)),
        }
        Ok(disks)
    })
}

/// Deletes a disk with all that is on it. What was paid for it is not given back.
pub fn delete(state: &AppState, caller: Caller<'_>, id: &str, disk_id: &str) -> AppResult<()> {
    change(state, caller, id, |tx, instance| {
        caller.refuse_if_held(instance)?;
        let mut disks = instance.disks.clone();
        let disk = disks.iter_mut().find(|d| d.id == disk_id);
        let disk = disk.ok_or_else(|| AppError::not_found("数据盘不存在"))?;
        if disk.deleting {
            return Err(AppError::conflict("这块数据盘正在删除"));
        }
        // They would bring it back, or hold on to it.
        if !instance.snapshots.is_empty() {
            return Err(AppError::conflict("请先删除这台云主机的快照，再删除数据盘"));
        }
        if matches!(caller, Caller::Owner(..)) {
            orders::refuse_others(tx, id, orders::PRICED)?;
        }
        disk.deleting = true;
        Ok(disks)
    })
}

fn change(
    state: &AppState,
    caller: Caller<'_>,
    id: &str,
    f: impl FnOnce(&Tx<'_>, &Instance) -> AppResult<Vec<InstanceDisk>>,
) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = caller.instance(tx, id)?;
        if instance.status != Status::Active || instance.missing(now()) {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        if open_job(tx, id)?.is_some() {
            return Err(AppError::conflict("上一个操作还没有完成"));
        }
        let disks = f(tx, &instance)?;
        save(tx, id, &disks)?;
        Ok(instance.user_id)
    })?;
    jobs::reconcile(state, id)?;
    state.idc.changed(Some(owner));
    Ok(())
}

// ---- The machine ----

/// The first thing to do about the disks of a machine.
pub(super) fn next_step(instance: &Instance) -> Option<Action> {
    let order = |d: &InstanceDisk| DataDisk {
        id: d.id.clone(),
        gb: d.gb as u32,
    };
    instance.disks.iter().find_map(|d| {
        if d.deleting {
            // Snapshots cannot be made meanwhile, but one may have been under way.
            let id = d.id.clone();
            return instance
                .snapshots
                .is_empty()
                .then_some(Action::DeleteDisk { id });
        }
        match d.applied_gb {
            _ if d.lost => None,
            0 => Some(Action::CreateDisk(order(d))),
            has if has < d.gb => Some(Action::GrowDisk(order(d))),
            _ => None,
        }
    })
}

/// Writes down what a job did and what the machine has now. Gives the sizes of those that
/// are not there any more, once each.
pub(super) fn settle(
    tx: &Tx<'_>,
    instance: &Instance,
    action: &Action,
    there: Option<&[DataDisk]>,
) -> AppResult<Vec<i64>> {
    let mut disks = instance.disks.clone();
    match action {
        Action::CreateDisk(done) | Action::GrowDisk(done) => {
            if let Some(disk) = disks.iter_mut().find(|d| d.id == done.id) {
                disk.applied_gb = done.gb.into();
            }
        }
        // They came with the machine, and cost nothing until somebody says so.
        Action::Adopt { .. } => {
            let there = there.unwrap_or_default().iter();
            disks = there
                .map(|d| InstanceDisk {
                    applied_gb: d.gb.into(),
                    ..InstanceDisk::new(&d.id, d.gb.into(), 0)
                })
                .collect();
        }
        // As big as they were then; they grow again if they have to.
        Action::RestoreBackup { .. } => {
            for disk in disks.iter_mut().filter(|d| d.applied_gb > 0) {
                let mut there = there.unwrap_or_default().iter();
                if let Some(now) = there.find(|t| t.id == disk.id) {
                    disk.applied_gb = now.gb.into();
                }
            }
        }
        Action::DeleteDisk { id } => disks.retain(|d| d.id != *id),
        _ => {}
    }
    let mut lost = Vec::new();
    for disk in disks.iter_mut().filter(|d| d.applied_gb > 0) {
        let Some(there) = there else { continue };
        let gone = !there.iter().any(|t| t.id == disk.id);
        if gone && !disk.lost && !disk.deleting {
            lost.push(disk.gb);
        }
        disk.lost = gone;
    }
    if disks != instance.disks {
        tx.run(
            "UPDATE idc.instances SET disks_json = ?2 WHERE id = ?1",
            &[instance.id.as_str().into(), json(&disks)],
        )?;
    }
    Ok(lost)
}
