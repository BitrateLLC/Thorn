//! Nodes under maintenance: no new machines go there, and those on it can be moved to other
//! nodes, one after the other.

use super::capacity::{Room, Want};
use super::contracts::RestReq;
use super::entities::*;
use super::{Idc, jobs, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::{Tx, json};
use std::collections::BTreeMap;
use thorn_idc_protocol::{self as protocol, Action};

fn save(tx: &Tx<'_>, cluster_id: i64, resting: &BTreeMap<String, Rest>) -> AppResult<()> {
    tx.run(
        "UPDATE idc.clusters SET resting_json = ?2, updated_at = ?3 WHERE id = ?1",
        &[cluster_id.into(), json(resting), now().into()],
    )?;
    Ok(())
}

/// Puts a node to rest, empties it, or takes it back. Asked to empty it again, those that
/// could not move get another try.
pub fn set(state: &AppState, cluster_id: i64, node: &str, req: &RestReq) -> AppResult<()> {
    state.idc.tx(|tx| {
        let mut cluster = require_cluster(tx, cluster_id)?;
        if !req.resting {
            cluster.resting.remove(node);
            return save(tx, cluster_id, &cluster.resting);
        }
        if !cluster.usage.nodes.iter().any(|n| n.name == node) {
            return Err(AppError::not_found("集群里没有这个节点"));
        }
        if req.emptying && !cluster.can(protocol::MIGRATE) {
            return Err(AppError::conflict("机房的 Orris 版本太旧，不能迁移"));
        }
        let rest = Rest {
            emptying: req.emptying,
            stuck: BTreeMap::new(),
        };
        cluster.resting.insert(node.to_string(), rest);
        save(tx, cluster_id, &cluster.resting)
    })?;
    state.idc.changed(None);
    go_on(state, cluster_id)
}

/// What a machine needs on the node it moves to.
pub(super) fn moving<'a>(
    tx: &Tx<'_>,
    cluster: &Cluster,
    instance: &'a Instance,
) -> AppResult<Want<'a>> {
    let mut bridges = Vec::new();
    for ip in addresses_of(tx, &instance.id)? {
        bridges.push(require_pool(tx, ip.pool_id)?.bridge);
    }
    let private = cluster.private.as_ref();
    let private = private.filter(|_| instance.private_ip.is_some());
    bridges.extend(private.map(|p| p.bridge.clone()));
    let storage = instance.storage.as_deref();
    let shared = storage.is_some_and(|s| cluster.is_shared(s));
    let disk_gb = instance.size.disk_gb + instance.data_gb();
    Ok(Want {
        memory_mb: instance.size.memory_mb,
        disk_gb,
        growth_gb: if shared { 0 } else { disk_gb },
        storage,
        nodes: &[],
        bridges,
        image: None,
    })
}

/// Starts the next move in a cluster, unless one is under way.
pub(super) fn go_on(state: &AppState, cluster_id: i64) -> AppResult<()> {
    if !state.idc.hub.is_online(cluster_id) {
        return Ok(());
    }
    let started = state.idc.tx(|tx| next_move(tx, cluster_id))?;
    if let Some(instance) = started {
        state.idc.push(&instance.id)?;
        state.idc.changed(Some(instance.user_id));
    }
    Ok(())
}

fn next_move(tx: &Tx<'_>, cluster_id: i64) -> AppResult<Option<Instance>> {
    let mut cluster = require_cluster(tx, cluster_id)?;
    if !cluster.resting.values().any(|r| r.emptying) {
        return Ok(None);
    }
    let moving_now = tx.count(
        "SELECT COUNT(*) FROM idc.jobs WHERE cluster_id = ?1 AND state = 'open'
           AND kind = 'migrate'",
        &[cluster_id.into()],
    )?;
    if moving_now > 0 {
        return Ok(None);
    }
    let up = |name: &str| {
        let mut nodes = cluster.usage.nodes.iter();
        nodes.any(|n| n.online && n.name == name)
    };
    let mut resting = cluster.resting.clone();
    let mut found = None;
    'nodes: for (node, rest) in &mut resting {
        if !rest.emptying || !up(node) {
            continue;
        }
        let there: Vec<Instance> = tx.list(
            "WHERE i.cluster_id = ?1 AND i.node = ?2 AND i.status = 'active'
             ORDER BY i.created_at, i.id",
            &[cluster_id.into(), node.as_str().into()],
        )?;
        rest.stuck.retain(|id, _| there.iter().any(|i| i.id == *id));
        for instance in there {
            let waits = instance.missing(now()) || open_job(tx, &instance.id)?.is_some();
            if waits || rest.stuck.contains_key(&instance.id) {
                continue;
            }
            if instance.rescue {
                let why = "在救援模式，退出后请点重试";
                rest.stuck.insert(instance.id, why.to_string());
                continue;
            }
            let room = Room::of(tx, &cluster, &instance.id)?;
            let want = moving(tx, &cluster, &instance)?;
            match room.pick(&want, None) {
                Ok(to) => {
                    jobs::queue(tx, &instance, &Action::Migrate { node: to }, "")?;
                    found = Some(instance);
                    break 'nodes;
                }
                Err(why) => {
                    rest.stuck.insert(instance.id, why.to_string());
                }
            }
        }
    }
    if resting != cluster.resting {
        cluster.resting = resting;
        save(tx, cluster_id, &cluster.resting)?;
    }
    Ok(found)
}

/// A move the panel started did not work out. It is not tried again by itself: copying all
/// disks over and over would help nobody.
pub(super) fn could_not_move(tx: &Tx<'_>, instance: &Instance, why: &str) -> AppResult<()> {
    let mut cluster = require_cluster(tx, instance.cluster_id)?;
    let node = instance.node.as_deref().unwrap_or_default();
    if let Some(rest) = cluster.resting.get_mut(node) {
        rest.stuck.insert(instance.id.clone(), why.to_string());
        save(tx, cluster.id, &cluster.resting)?;
    }
    Ok(())
}

impl Idc {
    /// Clusters with a node that is being emptied.
    pub(super) fn emptying(&self) -> AppResult<Vec<i64>> {
        self.tx(|tx| {
            let clusters: Vec<Cluster> = tx.list("", &[])?;
            let busy = |c: &Cluster| c.resting.values().any(|r| r.emptying);
            Ok(clusters.iter().filter(|c| busy(c)).map(|c| c.id).collect())
        })
    }
}
