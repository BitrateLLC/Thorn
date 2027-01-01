//! Machines in a cluster that the panel does not know: those made by hand can become
//! instances, and what is left of instances that are gone can be cleared.

use super::chores::{self, NewChore};
use super::contracts::{AdoptReq, FoundAddress, FoundMachineView, FoundView, LeftBackups};
use super::entities::*;
use super::instances::{self, NewInstance};
use super::{addresses, console, jobs, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::Tx;
use std::collections::BTreeMap;
use thorn_idc_protocol::{self as protocol, Action, FoundBackup, FoundMachine, Question, Reply};

fn able(state: &AppState, cluster_id: i64) -> AppResult<()> {
    let cluster = state.idc.tx(|tx| require_cluster(tx, cluster_id))?;
    if cluster.can(protocol::ADOPT) {
        Ok(())
    } else {
        Err(AppError::conflict("机房的 Orris 版本太旧，不支持这个功能"))
    }
}

async fn machines(state: &AppState, cluster_id: i64) -> AppResult<Vec<FoundMachine>> {
    match console::ask_cluster(&state.idc, cluster_id, Question::Machines).await? {
        Reply::Machines { machines } => Ok(machines),
        _ => Err(AppError::internal("the agent answered something else")),
    }
}

fn is_known(tx: &Tx<'_>, instance: &str) -> AppResult<bool> {
    let n = tx.count(
        "SELECT COUNT(*) FROM idc.instances WHERE id = ?1",
        &[instance.into()],
    )?;
    Ok(n > 0)
}

/// Everything in Proxmox VE that is not an instance of the panel.
pub async fn found(state: &AppState, cluster_id: i64) -> AppResult<FoundView> {
    able(state, cluster_id)?;
    let (machines, backups) = tokio::join!(
        machines(state, cluster_id),
        console::ask_cluster(&state.idc, cluster_id, Question::Backups)
    );
    let Reply::Backups { backups, unseen } = backups? else {
        return Err(AppError::internal("the agent answered something else"));
    };
    let machines = machines?;
    state.idc.tx(|tx| {
        let mut list = Vec::new();
        for machine in machines {
            if let Some(instance) = &machine.instance
                && is_known(tx, instance)?
            {
                continue;
            }
            let addresses = machine.addresses.iter().map(|address| {
                let address = address.to_string();
                let ip: Option<Ip> = tx.one(
                    "WHERE address = ?1
                       AND pool_id IN (SELECT id FROM idc.ip_pools WHERE cluster_id = ?2)",
                    &[address.as_str().into(), cluster_id.into()],
                )?;
                Ok(FoundAddress {
                    free: ip.as_ref().is_some_and(|ip| ip.instance_id.is_none()),
                    id: ip.map(|ip| ip.id),
                    address,
                })
            });
            list.push(FoundMachineView {
                known_addresses: addresses.collect::<AppResult<_>>()?,
                machine,
            });
        }
        Ok(FoundView {
            machines: list,
            backups: left_backups(tx, backups)?,
            unseen,
        })
    })
}

fn left_backups(tx: &Tx<'_>, backups: Vec<FoundBackup>) -> AppResult<Vec<LeftBackups>> {
    let mut left: BTreeMap<String, LeftBackups> = BTreeMap::new();
    for found in backups {
        let entry = left
            .entry(found.instance.clone())
            .or_insert_with(|| LeftBackups {
                instance: found.instance,
                vmid: found.vmid,
                count: 0,
                bytes: 0,
                latest: 0,
            });
        entry.count += 1;
        entry.bytes += found.backup.bytes;
        entry.latest = entry.latest.max(found.backup.created_at);
    }
    let mut gone = Vec::new();
    for entry in left.into_values() {
        if !is_known(tx, &entry.instance)? {
            gone.push(entry);
        }
    }
    Ok(gone)
}

/// The machine with this id, as it is now and not as the page showed it.
async fn stranger(state: &AppState, cluster_id: i64, vmid: u32) -> AppResult<FoundMachine> {
    able(state, cluster_id)?;
    let machines = machines(state, cluster_id).await?;
    let machine = machines
        .into_iter()
        .find(|m| m.vmid == vmid)
        .ok_or_else(|| AppError::not_found("PVE 里找不到这台机器"))?;
    if let Some(instance) = &machine.instance
        && state.idc.tx(|tx| is_known(tx, instance))?
    {
        return Err(AppError::conflict("这台机器已经是面板里的云主机"));
    }
    Ok(machine)
}

/// Makes an instance of a machine. It goes on running; the panel then sets its network, its
/// limits and its firewall.
pub async fn adopt(
    state: &AppState,
    cluster_id: i64,
    req: AdoptReq,
    actor: &str,
) -> AppResult<String> {
    let machine = stranger(state, cluster_id, req.vmid).await?;
    if machine.unfinished {
        return Err(AppError::conflict("这台机器没有装完，不能接管"));
    }
    if machine.obstacle.is_some() {
        return Err(AppError::conflict("这台机器的配置不能接管"));
    }
    let user = state
        .iam
        .get_user_by_username(req.username.trim())?
        .ok_or_else(|| AppError::bad_request("没有这个用户"))?;
    let name = match req.name.trim() {
        "" => instances::instance_name(&machine.name)?,
        name => instances::instance_name(name)?,
    };
    if req.expires_at.is_some_and(|at| at <= now()) {
        return Err(AppError::bad_request("到期时间需晚于现在"));
    }
    let id = state.idc.tx(|tx| {
        let mut product = require_product(tx, req.product_id)?;
        if product.cluster_id != cluster_id {
            return Err(AppError::bad_request("产品不属于这个集群"));
        }
        if product.container != machine.container {
            return Err(AppError::bad_request("虚拟机和容器要用各自的产品"));
        }
        let taken = tx.count(
            "SELECT COUNT(*) FROM idc.instances WHERE cluster_id = ?1 AND vmid = ?2",
            &[cluster_id.into(), req.vmid.into()],
        )?;
        if taken > 0 {
            return Err(AppError::conflict("面板里已有使用这个 VMID 的云主机"));
        }
        // It stays as big as it is; an administrator may change that afterwards.
        product.size.cores = machine.cores.into();
        product.size.memory_mb = machine.memory_mb.into();
        product.size.disk_gb = machine.disk_gb.into();
        product.size = product.size.checked()?;
        let image = match req.image_id {
            Some(id) => {
                let image = require_image(tx, id)?;
                if image.container != machine.container {
                    return Err(AppError::bad_request("这个系统不能用在这台机器上"));
                }
                image
            }
            // Without one it can be used, but not be installed anew.
            None => Image {
                id: 0,
                name: "原有系统".into(),
                template: String::new(),
                login: if req.windows { "Administrator" } else { "root" }.into(),
                min_disk_gb: 0,
                enabled: false,
                container: machine.container,
                windows: req.windows,
            },
        };
        let id = instances::insert(
            tx,
            &NewInstance {
                user_id: user.id,
                username: &user.username,
                product: &product,
                image: &image,
                name: &name,
                ssh_keys: &[],
                expires_at: req.expires_at,
                hourly_cents: None,
            },
        )?;
        addresses::give(tx, cluster_id, &id, &req.address_ids)?;
        tx.run(
            "UPDATE idc.instances SET status = 'creating', vmid = ?2, node = ?3, storage = ?4
             WHERE id = ?1",
            &[
                id.as_str().into(),
                req.vmid.into(),
                machine.node.as_str().into(),
                machine.storage.clone().into(),
            ],
        )?;
        let action = Action::Adopt {
            from: machine.instance.clone(),
            username: Some(image.login),
        };
        jobs::queue(tx, &require_instance(tx, &id)?, &action, actor)?;
        Ok(id)
    })?;
    state.idc.push(&id)?;
    state.idc.changed(Some(user.id));
    Ok(id)
}

/// Deletes a machine that has the mark of an instance the panel does not know.
pub async fn destroy(state: &AppState, cluster_id: i64, vmid: u32, actor: &str) -> AppResult<()> {
    let machine = stranger(state, cluster_id, vmid).await?;
    let Some(instance) = machine.instance else {
        return Err(AppError::conflict("这台机器不是面板开的，请到 PVE 里删除"));
    };
    let title = format!("{}（{vmid}）", machine.name);
    clear(
        state,
        cluster_id,
        vmid,
        &instance,
        &title,
        &Action::Destroy,
        actor,
    )
}

/// Deletes the backups of an instance the panel does not know.
pub fn clear_backups(
    state: &AppState,
    cluster_id: i64,
    instance: &str,
    vmid: u32,
    actor: &str,
) -> AppResult<()> {
    able(state, cluster_id)?;
    let fine = (1..=64).contains(&instance.len())
        && instance
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !fine || vmid < 100 {
        return Err(AppError::bad_request("没有这样的备份"));
    }
    let title = format!(
        "VMID {vmid} 的备份（{}）",
        instance.get(..8).unwrap_or(instance)
    );
    let action = Action::ClearBackups;
    clear(state, cluster_id, vmid, instance, &title, &action, actor)
}

fn clear(
    state: &AppState,
    cluster_id: i64,
    vmid: u32,
    instance: &str,
    title: &str,
    action: &Action,
    actor: &str,
) -> AppResult<()> {
    state.idc.tx(|tx| {
        if is_known(tx, instance)? {
            return Err(AppError::conflict("这台云主机还在面板里"));
        }
        let chore = NewChore {
            cluster_id,
            vmid: vmid.into(),
            instance,
            title,
            action,
            actor,
        };
        chores::queue(tx, &chore)
    })?;
    state.idc.push_chores(cluster_id)?;
    state.idc.changed(None);
    Ok(())
}
