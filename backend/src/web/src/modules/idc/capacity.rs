//! What a cluster still has room for: memory of its nodes, space on its storages, addresses.

use super::catalog::HOLD_SECS;
use super::entities::*;
use super::{addresses, now};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::Tx;
use std::collections::HashMap;
use thorn_data::SqlRow;

const NO_PLACE: &str = "没有在线且同时具备模板、存储和网桥的节点";

/// The space of one storage, or of one node's part of it, in GB.
#[derive(Debug, Clone, Copy)]
struct Space {
    /// Not yet written to.
    free: i64,
    /// Not yet promised to an instance.
    open: i64,
}

/// The storage, and the node if it has one of its own.
type Place = (String, Option<String>);

/// What is left of a cluster once everything promised is taken off.
pub(super) struct Room<'a> {
    cluster: &'a Cluster,
    /// MB by node, for those online.
    memory: HashMap<String, i64>,
    disks: HashMap<Place, Space>,
}

/// What a machine needs.
pub(super) struct Want<'a> {
    pub memory_mb: i64,
    pub disk_gb: i64,
    /// Of `disk_gb`, what it does not have where it is now.
    pub growth_gb: i64,
    pub storage: Option<&'a str>,
    /// Any if empty.
    pub nodes: &'a [String],
    pub bridges: Vec<String>,
    /// Any if absent.
    pub image: Option<&'a Image>,
}

impl<'a> Want<'a> {
    /// A new machine of this product.
    pub fn of(tx: &Tx<'_>, product: &'a Product, image: Option<&'a Image>) -> AppResult<Self> {
        let pools = [product.ipv4_pool_id, product.ipv6_pool_id];
        let bridges = pools.into_iter().flatten();
        Ok(Self {
            memory_mb: product.size.memory_mb,
            disk_gb: product.size.disk_gb,
            growth_gb: product.size.disk_gb,
            storage: product.storage.as_deref(),
            nodes: &product.nodes,
            bridges: bridges
                .map(|id| require_pool(tx, id).map(|p| p.bridge))
                .collect::<AppResult<_>>()?,
            image,
        })
    }
}

impl<'a> Room<'a> {
    /// Without what is promised to the instance `except`, if there is one.
    pub fn of(tx: &Tx<'_>, cluster: &'a Cluster, except: &str) -> AppResult<Self> {
        let rows =
            tx.0.query(
                "SELECT node, storage, memory_mb, disk_gb, disks_json FROM idc.instances
                 WHERE cluster_id = ?1 AND id <> ?2 AND node IS NOT NULL",
                &[cluster.id.into(), except.into()],
            )
            .map_err(AppError::from_db)?;
        let read = |r: &SqlRow| -> Result<_, String> {
            let (node, storage) = (r.get_string(0)?, r.get_opt_string(1)?);
            let data: Vec<InstanceDisk> =
                serde_json::from_str(&r.get_string(4)?).map_err(|e| e.to_string())?;
            let disk = r.get_i64(3)? + data.iter().map(|d| d.gb).sum::<i64>();
            Ok((node, storage, r.get_i64(2)?, disk))
        };
        let nodes = cluster.usage.nodes.iter().filter(|n| n.online);
        let mut room = Self {
            cluster,
            memory: nodes
                .map(|n| {
                    let total = (n.memory_total >> 20) as i64;
                    (n.name.clone(), total * cluster.memory_percent / 100)
                })
                .collect(),
            disks: HashMap::new(),
        };
        for s in cluster.usage.storages.iter().filter(|s| s.total > 0) {
            let (used, total) = ((s.used >> 30) as i64, (s.total >> 30) as i64);
            let space = Space {
                free: total - used,
                open: total * cluster.disk_percent / 100,
            };
            room.disks.insert(room.place(&s.name, &s.node), space);
        }
        for row in &rows {
            let (node, storage, memory, disk) = read(row).map_err(AppError::internal)?;
            if let Some(left) = room.memory.get_mut(&node) {
                *left -= memory;
            }
            if let Some(storage) = storage {
                let place = room.place(&storage, &node);
                if let Some(space) = room.disks.get_mut(&place) {
                    space.open -= disk;
                }
            }
        }
        Ok(room)
    }

    fn place(&self, storage: &str, node: &str) -> Place {
        let own = !self.cluster.is_shared(storage);
        (storage.to_string(), own.then(|| node.to_string()))
    }

    /// Where the disk of such a machine goes on this node, as far as the agent says.
    pub fn storage_on(&self, want: &Want<'_>, node: &str) -> Option<String> {
        if let Some(storage) = want.storage {
            return Some(storage.to_string());
        }
        let name = &want.image?.template;
        let templates = self.cluster.inventory.templates.iter();
        let mut same = templates.filter(|t| t.name == *name);
        same.find(|t| t.node == node)?.storage.clone()
    }

    fn holds(&self, want: &Want<'_>, node: &str) -> bool {
        let Some(storage) = self.storage_on(want, node) else {
            return true;
        };
        let space = self.disks.get(&self.place(&storage, node));
        space.is_none_or(|s| s.free >= want.growth_gb && s.open >= want.disk_gb)
    }

    /// Whether the node has all the machine is made of, however full it is.
    fn can_run(&self, want: &Want<'_>, node: &str) -> bool {
        let offered = &self.cluster.inventory;
        let stored = want.storage.is_none_or(|s| {
            let mut storages = offered.storages.iter();
            storages.any(|o| o.name == s && (o.node == node || o.shared))
        });
        let copied = want.image.is_none_or(|image| {
            if image.container {
                let mut files = offered.container_templates.iter();
                return files.any(|f| f.id == image.template && (f.node == node || f.shared));
            }
            // A template on another node can only be copied over to a shared storage.
            let shared = want.storage.is_some_and(|s| self.cluster.is_shared(s));
            let mut templates = offered.templates.iter();
            templates.any(|t| t.name == image.template && (t.node == node || shared))
        });
        // Networks the agent does not list are left to Proxmox VE to judge.
        let wired = want.bridges.iter().all(|b| {
            let mut on = offered.bridges.iter().filter(|o| o.name == *b).peekable();
            on.peek().is_none() || on.any(|o| o.node == node)
        });
        let allowed = want.nodes.is_empty() || want.nodes.iter().any(|n| n == node);
        allowed && stored && copied && wired
    }

    /// The node with the most free memory among those that can take it and do not rest, or `here` if that is
    /// one of them.
    pub fn pick(&self, want: &Want<'_>, here: Option<&str>) -> Result<String, &'static str> {
        let (mut suitable, mut roomy) = (false, false);
        let mut best: Option<(bool, i64, &str)> = None;
        for (node, &free) in &self.memory {
            if self.cluster.resting.contains_key(node) || !self.can_run(want, node) {
                continue;
            }
            suitable = true;
            if free < want.memory_mb {
                continue;
            }
            roomy = true;
            if !self.holds(want, node) {
                continue;
            }
            let candidate = (here == Some(node.as_str()), free, node.as_str());
            if best.is_none_or(|b| candidate > b) {
                best = Some(candidate);
            }
        }
        match best {
            Some((_, _, node)) => Ok(node.to_string()),
            None if roomy => Err("节点的硬盘空间不够"),
            None if suitable => Err("节点的可分配内存不够"),
            None => Err(NO_PLACE),
        }
    }

    /// Whether this very node can take it.
    pub fn fits_on(&self, want: &Want<'_>, node: &str) -> Result<(), &'static str> {
        match self.memory.get(node) {
            Some(_) if !self.can_run(want, node) => Err("这个节点上没有需要的存储或网桥"),
            Some(&free) if free < want.memory_mb => Err("节点的可分配内存不够"),
            Some(_) if !self.holds(want, node) => Err("节点的硬盘空间不够"),
            Some(_) => Ok(()),
            None => Err("节点不在线"),
        }
    }

    fn take(&mut self, want: &Want<'_>, node: &str) {
        if let Some(left) = self.memory.get_mut(node) {
            *left -= want.memory_mb;
        }
        if let Some(storage) = self.storage_on(want, node) {
            let place = self.place(&storage, node);
            if let Some(space) = self.disks.get_mut(&place) {
                space.open -= want.disk_gb;
                space.free -= want.growth_gb;
            }
        }
    }
}

/// Everything sold that has no place yet, by product and image: instances that wait, and
/// orders that may still be paid.
fn queue(tx: &Tx<'_>, cluster_id: i64) -> AppResult<Vec<(i64, Option<i64>)>> {
    let waiting: Vec<Instance> = tx.list(
        "WHERE i.cluster_id = ?1 AND i.status = 'waiting' AND i.node IS NULL",
        &[cluster_id.into()],
    )?;
    let orders: Vec<Order> = tx.list(
        "WHERE o.kind = 'new' AND o.status = 'pending' AND o.created_at > ?2
           AND o.product_id IN (SELECT id FROM idc.products WHERE cluster_id = ?1)",
        &[cluster_id.into(), (now() - HOLD_SECS).into()],
    )?;
    let waiting = waiting.into_iter().map(|i| (i.product_id, i.image_id));
    let orders = orders
        .into_iter()
        .filter_map(|o| Some((o.product_id?, Some(o.config.image_id))));
    Ok(waiting.chain(orders).collect())
}

/// A cluster as buyers find it: with the places of those before them taken.
pub(super) struct Market<'a> {
    room: Room<'a>,
    /// By pool: addresses that are free, less those spoken for.
    addresses: HashMap<i64, i64>,
}

impl<'a> Market<'a> {
    pub fn open(tx: &Tx<'_>, cluster: &'a Cluster) -> AppResult<Self> {
        let mut market = Self {
            room: Room::of(tx, cluster, "")?,
            addresses: HashMap::new(),
        };
        let pools: Vec<Pool> = tx.list("WHERE cluster_id = ?1", &[cluster.id.into()])?;
        for pool in pools {
            let free = addresses::count_free(tx, pool.id)?;
            market.addresses.insert(pool.id, free);
        }
        for (product_id, image_id) in queue(tx, cluster.id)? {
            let product = require_product(tx, product_id)?;
            let image: Option<Image> = match image_id {
                Some(id) => tx.one("WHERE id = ?1", &[id.into()])?,
                None => None,
            };
            let want = Want::of(tx, &product, image.as_ref())?;
            if let Ok(node) = market.room.pick(&want, None) {
                market.room.take(&want, &node);
            }
            for pool in [product.ipv4_pool_id, product.ipv6_pool_id] {
                if let Some(free) = pool.and_then(|id| market.addresses.get_mut(&id)) {
                    *free -= 1;
                }
            }
        }
        Ok(market)
    }

    /// Whether one more of this product can be built from this image right away.
    pub fn has(&self, tx: &Tx<'_>, product: &Product, image: &Image) -> AppResult<bool> {
        let mut pools = [product.ipv4_pool_id, product.ipv6_pool_id]
            .into_iter()
            .flatten();
        let addressed = pools.all(|id| self.addresses.get(&id).is_some_and(|&free| free > 0));
        let want = Want::of(tx, product, Some(image))?;
        Ok(addressed && self.room.pick(&want, None).is_ok())
    }
}
