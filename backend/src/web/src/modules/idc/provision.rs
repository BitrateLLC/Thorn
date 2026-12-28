//! Finds a place for an instance: a node, an id, addresses, and how its owner gets in.

use super::catalog::load_settings;
use super::db::Tx;
use super::entities::*;
use super::{jobs, now};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_random_password;
use std::collections::HashMap;
use thorn_data::SqlValue;
use thorn_idc_protocol::{Action, Address, Cidr, CreateSpec, Login, Network, NodeUsage, Secret};

const PASSWORD_LEN: usize = 16;

/// Queues the job that builds a waiting instance. `Ok(Err(why))` if there is no place now;
/// nothing is taken then.
pub fn place(tx: &Tx<'_>, instance: &Instance, actor: &str) -> AppResult<Result<(), String>> {
    let product = require_product(tx, instance.product_id)?;
    let cluster = require_cluster(tx, instance.cluster_id)?;
    let image: Option<Image> = match instance.image_id {
        Some(id) => tx.one("WHERE id = ?1", &[id.into()])?,
        None => None,
    };
    let Some(image) = image else {
        return Ok(Err(format!("镜像「{}」已不存在", instance.image_name)));
    };
    let node = match pick_node(tx, instance, &product, &cluster, &image)? {
        Ok(node) => node,
        Err(why) => return Ok(Err(why)),
    };
    let mut addresses = Vec::new();
    for pool_id in [product.ipv4_pool_id, product.ipv6_pool_id]
        .into_iter()
        .flatten()
    {
        let pool = require_pool(tx, pool_id)?;
        let held = tx.count(
            "SELECT COUNT(*) FROM idc.ips a JOIN idc.ip_pools p ON p.id = a.pool_id
             WHERE a.instance_id = ?1 AND p.family = ?2",
            &[instance.id.as_str().into(), pool.family.into()],
        )?;
        if held > 0 {
            continue;
        }
        let free: Option<Ip> = tx.one(
            "WHERE pool_id = ?1 AND instance_id IS NULL ORDER BY id LIMIT 1",
            &[pool.id.into()],
        )?;
        match free {
            Some(ip) => addresses.push(ip.id),
            None => return Ok(Err(format!("IP 池「{}」没有空闲地址", pool.name))),
        }
    }

    for id in addresses {
        tx.run(
            "UPDATE idc.ips SET instance_id = ?2 WHERE id = ?1",
            &[id.into(), instance.id.as_str().into()],
        )?;
    }
    let vmid = match instance.vmid {
        Some(vmid) => vmid,
        None => {
            tx.run(
                "UPDATE idc.clusters SET next_vmid = next_vmid + 1 WHERE id = ?1",
                &[cluster.id.into()],
            )?;
            cluster.next_vmid
        }
    };
    let password = match &instance.password {
        Some(password) => password.clone(),
        None => generate_random_password(PASSWORD_LEN),
    };
    let size = &instance.size;
    let spec = CreateSpec {
        node: node.clone(),
        template: image.template,
        storage: product.storage,
        name: host_name(instance),
        cores: size.cores as u32,
        memory_mb: size.memory_mb as u32,
        disk_gb: size.disk_gb as u32,
        network: network_of(tx, instance)?,
        login: Login {
            username: Some(instance.login.clone()),
            password: Some(Secret(password.clone())),
            ssh_keys: instance.ssh_keys.clone(),
        },
    };
    let action = if instance.applied.is_some() {
        Action::Reinstall(spec)
    } else {
        Action::Create(spec)
    };
    tx.run(
        "UPDATE idc.instances SET status = 'creating', note = '', vmid = ?2, node = ?3,
             password = ?4, retry_at = NULL, updated_at = ?5 WHERE id = ?1",
        &[
            instance.id.as_str().into(),
            vmid.into(),
            node.into(),
            password.into(),
            now().into(),
        ],
    )?;
    jobs::queue(tx, instance, &action, actor)?;
    Ok(Ok(()))
}

/// The node with the most free memory among those that can run it; the one it is on already
/// if that will do.
fn pick_node(
    tx: &Tx<'_>,
    instance: &Instance,
    product: &Product,
    cluster: &Cluster,
    image: &Image,
) -> AppResult<Result<String, String>> {
    let offered = &cluster.inventory;
    if cluster.usage.nodes.is_empty() {
        return Ok(Err("集群的 Orris 还没有上报节点".into()));
    }
    if !offered.templates.iter().any(|t| t.name == image.template) {
        return Ok(Err(format!("集群里没有模板 {}", image.template)));
    }
    let storage = product.storage.as_deref();
    let bridges: Vec<String> = [product.ipv4_pool_id, product.ipv6_pool_id]
        .into_iter()
        .flatten()
        .map(|id| require_pool(tx, id).map(|p| p.bridge))
        .collect::<AppResult<_>>()?;
    let can_run = |node: &str| {
        let stored = storage.is_none_or(|s| {
            offered
                .storages
                .iter()
                .any(|o| o.name == s && o.node == node)
        });
        // A template on another node can only be copied over to a shared storage.
        let copied = offered
            .templates
            .iter()
            .any(|t| t.name == image.template && t.node == node)
            || storage.is_some_and(|s| offered.storages.iter().any(|o| o.name == s && o.shared));
        // Networks the agent does not list are left to Proxmox VE to judge.
        let wired = bridges.iter().all(|b| {
            let mut on = offered.bridges.iter().filter(|o| o.name == *b).peekable();
            on.peek().is_none() || on.any(|o| o.node == node)
        });
        let allowed = product.nodes.is_empty() || product.nodes.iter().any(|n| n == node);
        allowed && stored && copied && wired
    };
    let promised = promised_memory(tx, cluster.id, &instance.id)?;
    let mut best: Option<(bool, i64, &str)> = None;
    let mut suitable = false;
    for node in cluster.usage.nodes.iter().filter(|n| n.online) {
        if !can_run(&node.name) {
            continue;
        }
        suitable = true;
        let free =
            assignable_memory(cluster, node) - promised.get(&node.name).copied().unwrap_or(0);
        if free < instance.size.memory_mb {
            continue;
        }
        let here = instance.node.as_deref() == Some(node.name.as_str());
        let candidate = (here, free, node.name.as_str());
        if best.is_none_or(|b| candidate > b) {
            best = Some(candidate);
        }
    }
    Ok(match best {
        Some((_, _, node)) => Ok(node.to_string()),
        None if suitable => Err("节点的可分配内存不够".into()),
        None => Err("没有在线且同时具备模板、存储和网桥的节点".into()),
    })
}

/// Whether the node an instance is on can hold it at the size of this product.
pub fn has_room(tx: &Tx<'_>, instance: &Instance, product: &Product) -> AppResult<bool> {
    let cluster = require_cluster(tx, instance.cluster_id)?;
    let Some(node) = &instance.node else {
        return Ok(false);
    };
    let allowed = product.nodes.is_empty() || product.nodes.contains(node);
    let Some(usage) = cluster.usage.nodes.iter().find(|n| n.name == *node) else {
        return Ok(false);
    };
    let others = promised_memory(tx, cluster.id, &instance.id)?;
    let free = assignable_memory(&cluster, usage) - others.get(node).copied().unwrap_or(0);
    Ok(allowed && free >= product.size.memory_mb)
}

/// MB of a node that may be promised to instances.
fn assignable_memory(cluster: &Cluster, node: &NodeUsage) -> i64 {
    (node.memory_total >> 20) as i64 * cluster.memory_percent / 100
}

/// MB promised to instances other than `except`, by node.
fn promised_memory(tx: &Tx<'_>, cluster_id: i64, except: &str) -> AppResult<HashMap<String, i64>> {
    let params: [SqlValue; 2] = [cluster_id.into(), except.into()];
    let rows =
        tx.0.query(
            "SELECT node, SUM(memory_mb) FROM idc.instances
             WHERE cluster_id = ?1 AND id <> ?2 AND node IS NOT NULL GROUP BY node",
            &params,
        )
        .map_err(AppError::from_db)?;
    rows.iter()
        .map(|r| Ok((r.get_string(0)?, r.get_i64(1)?)))
        .collect::<Result<_, String>>()
        .map_err(AppError::internal)
}

/// The network an instance should have now, slowed down if its traffic is used up.
pub fn network_of(tx: &Tx<'_>, instance: &Instance) -> AppResult<Network> {
    let ips: Vec<Ip> = tx.list(
        "WHERE instance_id = ?1 ORDER BY id",
        &[instance.id.as_str().into()],
    )?;
    let mut net = Network {
        bridge: String::new(),
        vlan: None,
        rate_mbps: instance.size.rate_mbps.map(|r| r as u32),
        ipv4: None,
        ipv6: None,
        extra_ips: Vec::new(),
        nameservers: Vec::new(),
    };
    for ip in ips {
        let pool = require_pool(tx, ip.pool_id)?;
        let addr = ip
            .address
            .parse()
            .map_err(|_| AppError::internal("stored address is invalid"))?;
        net.bridge = pool.bridge;
        net.vlan = pool.vlan.map(|v| v as u16);
        for server in pool.nameservers.iter().filter_map(|s| s.parse().ok()) {
            if !net.nameservers.contains(&server) {
                net.nameservers.push(server);
            }
        }
        let slot = if pool.family == 4 {
            &mut net.ipv4
        } else {
            &mut net.ipv6
        };
        if slot.is_some() {
            net.extra_ips.push(Cidr::host(addr));
            continue;
        }
        *slot = Some(Address {
            address: Cidr {
                addr,
                prefix: pool.prefix as u8,
            },
            gateway: pool.gateway.and_then(|g| g.parse().ok()),
        });
    }
    if instance.out_of_traffic() {
        let slow = load_settings(tx)?.throttle_mbps as u32;
        net.rate_mbps = Some(net.rate_mbps.map_or(slow, |r| r.min(slow)));
    }
    Ok(net)
}

/// The display name if it can be a host name, else one made from the id.
fn host_name(instance: &Instance) -> String {
    let name = instance.name.to_ascii_lowercase();
    let fits = (1..=63).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-');
    if fits {
        name
    } else {
        format!("vm-{}", instance.id.split('-').next().unwrap_or("new"))
    }
}
