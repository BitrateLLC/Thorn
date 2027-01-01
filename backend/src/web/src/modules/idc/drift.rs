//! Whether machines still are as the panel set them up. Somebody may have changed one in
//! Proxmox VE; that is told, and only changed back if an administrator says so.

use super::contracts::DriftView;
use super::entities::*;
use super::{console, jobs, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::json;
use futures_util::{StreamExt, stream};
use thorn_idc_protocol::{self as protocol, DataDisk, Difference, Part, Question, Reply, Wanted};

const EVERY_SECS: i64 = 6 * 3600;
/// One that could not be looked at, perhaps because its node is off.
const AGAIN_SECS: i64 = 1800;
/// For each cluster in a round, and at once.
const IN_A_ROUND: i64 = 20;
const AT_ONCE: usize = 3;

/// What a machine was last given; nothing if that is not settled.
fn wanted(instance: &Instance) -> Option<Wanted> {
    let applied = instance.applied.clone()?;
    let ready = instance.status == Status::Active && !instance.rescue && !instance.missing(now());
    let disks = instance.disks.iter();
    let disks = disks.filter(|d| d.applied_gb > 0 && !d.deleting && !d.lost);
    (ready && !applied.network.bridge.is_empty()).then(|| Wanted {
        cores: applied.cores as u32,
        memory_mb: applied.memory_mb as u32,
        disk_gb: applied.disk_gb as u32,
        network: applied.network,
        limits: applied.limits,
        firewall: applied.firewall,
        disks: disks
            .map(|d| DataDisk {
                id: d.id.clone(),
                gb: d.applied_gb as u32,
            })
            .collect(),
    })
}

fn name(part: Part) -> &'static str {
    match part {
        Part::Cores => "CPU",
        Part::Memory => "内存",
        Part::Disk => "硬盘",
        Part::Network => "网络",
        Part::Addresses => "允许的 IP",
        Part::Private => "私有网络",
        Part::Limits => "性能限制",
        Part::Firewall => "防火墙",
        Part::DataDisks => "数据盘",
    }
}

/// Whether doing it over brings the machine back to what it should be.
fn can_repair(d: &Difference) -> bool {
    match d.part {
        Part::Disk => d
            .found
            .parse::<u32>()
            .ok()
            .zip(d.wanted.parse().ok())
            .is_some_and(|(found, wanted)| found < wanted),
        // A card the panel did not add is not for it to take away.
        Part::Private => !d.wanted.is_empty(),
        Part::DataDisks => false,
        _ => true,
    }
}

pub(super) fn view(drift: &[Difference]) -> Vec<DriftView> {
    let view = |d: &Difference| DriftView {
        repairable: can_repair(d),
        part: d.part,
        wanted: d.wanted.clone(),
        found: d.found.clone(),
    };
    drift.iter().map(view).collect()
}

/// Asks the agent about one machine and writes down what it says.
async fn look(state: &AppState, instance: &Instance) -> AppResult<()> {
    let idc = &state.idc;
    let Some(wanted) = wanted(instance) else {
        return Err(AppError::conflict("云主机还没有就绪"));
    };
    let question = Question::Compare(Box::new(wanted));
    let reply = console::ask(idc, instance, question).await?;
    let Reply::Differences { differences } = reply else {
        return Err(AppError::internal("the agent answered something else"));
    };
    let told = idc.tx(|tx| {
        let Some(after) = tx.one::<Instance>("WHERE i.id = ?1", &[instance.id.as_str().into()])?
        else {
            return Ok(None);
        };
        // Changed by the panel while the agent looked.
        if open_job(tx, &instance.id)?.is_some()
            || after.applied != instance.applied
            || after.disks != instance.disks
        {
            return Ok(None);
        }
        tx.run(
            "UPDATE idc.instances SET drift_json = ?2, checked_at = ?3, check_at = ?4
             WHERE id = ?1",
            &[
                instance.id.as_str().into(),
                json(&differences),
                now().into(),
                (now() + EVERY_SECS).into(),
            ],
        )?;
        let news = differences
            .iter()
            .any(|d| !after.drift.iter().any(|known| known.part == d.part));
        Ok(news.then_some(after))
    })?;
    if let Some(instance) = told {
        let mut parts: Vec<&str> = differences.iter().map(|d| name(d.part)).collect();
        parts.dedup();
        let text = format!("PVE 里的配置和面板不一致：{}", parts.join("、"));
        tracing::warn!(event = "idc.drift", instance = %instance.id, "{text}");
        state
            .notify
            .idc_problem(&instance.name, &instance.username, &text);
    }
    idc.changed(None);
    Ok(())
}

/// Looks at the machines whose time has come.
pub async fn round(state: &AppState) -> AppResult<()> {
    let due: Vec<Instance> = state.idc.tx(|tx| {
        let mut due = Vec::new();
        for cluster in tx.list::<Cluster>("", &[])? {
            if !cluster.can(protocol::COMPARE) || !state.idc.hub.is_online(cluster.id) {
                continue;
            }
            due.extend(tx.list::<Instance>(
                "WHERE i.cluster_id = ?1 AND i.status = 'active' AND i.rescue = 0
                   AND i.missing_since IS NULL AND (i.check_at IS NULL OR i.check_at <= ?2)
                   AND NOT EXISTS (SELECT 1 FROM idc.jobs j
                                   WHERE j.instance_id = i.id AND j.state = 'open')
                 ORDER BY COALESCE(i.check_at, 0), i.id LIMIT ?3",
                &[cluster.id.into(), now().into(), IN_A_ROUND.into()],
            )?);
        }
        Ok(due)
    })?;
    stream::iter(due)
        .for_each_concurrent(AT_ONCE, async |instance| {
            if let Err(e) = look(state, &instance).await {
                tracing::debug!(instance = %instance.id, error = %e, "could not compare a machine");
                let later = state.idc.tx(|tx| {
                    tx.run(
                        "UPDATE idc.instances SET check_at = ?2 WHERE id = ?1",
                        &[instance.id.as_str().into(), (now() + AGAIN_SECS).into()],
                    )
                });
                if let Err(e) = later {
                    tracing::warn!(error = %e, "could not put off comparing a machine");
                }
            }
        })
        .await;
    Ok(())
}

/// An administrator does not want to wait for the next round.
pub async fn check(state: &AppState, id: &str) -> AppResult<Vec<DriftView>> {
    let instance = state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        if !require_cluster(tx, instance.cluster_id)?.can(protocol::COMPARE) {
            return Err(AppError::conflict("机房的 Orris 版本太旧，不能核对配置"));
        }
        if open_job(tx, id)?.is_some() {
            return Err(AppError::conflict("上一个操作还没有完成"));
        }
        Ok(instance)
    })?;
    look(state, &instance).await?;
    let after = state.idc.tx(|tx| require_instance(tx, id))?;
    Ok(view(&after.drift))
}

/// Has the machine set up anew where it is different: what was applied is written down as
/// something else, and [`jobs::reconcile`] does the rest.
pub fn repair(state: &AppState, id: &str) -> AppResult<()> {
    state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        if instance.status != Status::Active || instance.missing(now()) {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        if open_job(tx, id)?.is_some() {
            return Err(AppError::conflict("上一个操作还没有完成"));
        }
        let Some(mut applied) = instance.applied.clone() else {
            return Err(AppError::conflict("云主机还没有就绪"));
        };
        let mut found = false;
        for d in instance.drift.iter().filter(|d| can_repair(d)) {
            found = true;
            match d.part {
                Part::Cores => applied.cores = 0,
                Part::Memory => applied.memory_mb = 0,
                Part::Disk => applied.disk_gb = 0,
                Part::Network | Part::Addresses | Part::Private => applied.network.bridge.clear(),
                Part::Limits => applied.limits = unlike_any(),
                Part::Firewall => applied.firewall.closed = !instance.firewall.closed,
                Part::DataDisks => {}
            }
        }
        if !found {
            return Err(AppError::conflict("没有面板能改回来的差异"));
        }
        tx.run(
            "UPDATE idc.instances SET applied_json = ?2, retry_at = NULL, updated_at = ?3
             WHERE id = ?1",
            &[id.into(), json(&Some(applied)), now().into()],
        )?;
        state.idc.changed(Some(instance.user_id));
        Ok(())
    })?;
    jobs::reconcile(state, id)
}

/// Limits no instance can have, so that the next comparison finds a difference.
pub(super) fn unlike_any() -> protocol::Limits {
    protocol::Limits {
        cpu: Some(-1.0),
        ..protocol::Limits::default()
    }
}
