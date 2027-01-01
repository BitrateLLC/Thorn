//! Finds a place for an instance: a node, an id, addresses, and how its owner gets in.

use super::capacity::{Room, Want};
use super::catalog::load_settings;
use super::entities::*;
use super::{addresses, jobs, now, private};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_random_password;
use crate::shared::tx::Tx;
use thorn_idc_protocol::{
    self as protocol, Action, Address, Cidr, CreateSpec, Firewall, Limits, Login, Network, Secret,
};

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
    if cluster.usage.nodes.is_empty() {
        return Ok(Err("集群的 Orris 还没有上报节点".into()));
    }
    if instance.container && !cluster.can(protocol::CONTAINERS) {
        return Ok(Err("集群的 Orris 版本太旧，开不了容器，请先升级".into()));
    }
    if !in_stock(&image, &cluster) {
        return Ok(Err(format!("集群里没有模板 {}", image.template)));
    }
    let room = Room::of(tx, &cluster, &instance.id)?;
    let here = instance.node.as_deref();
    let mut want = Want::of(tx, &product, Some(&image))?;
    let private = cluster.private.as_ref();
    let private = private.filter(|_| instance.private_ip.is_some());
    want.bridges.extend(private.map(|p| p.bridge.clone()));
    // It may have grown since it was bought.
    want.memory_mb = instance.size.memory_mb;
    want.disk_gb = instance.size.disk_gb + instance.data_gb();
    want.growth_gb = want.disk_gb;
    let has_data = instance.disks.iter().any(|d| d.applied_gb > 0);
    let picked = match here.filter(|_| instance.applied.is_some()) {
        // Its data cannot go anywhere else, and the old system only goes once the new one is
        // there.
        Some(node) if has_data => {
            want.growth_gb = instance.size.disk_gb;
            room.fits_on(&want, node).map(|()| node.to_string())
        }
        // Its old disk makes room for the new one.
        Some(node) => {
            want.growth_gb = 0;
            match room.fits_on(&want, node) {
                Ok(()) => Ok(node.to_string()),
                Err(_) => {
                    want.growth_gb = want.disk_gb;
                    room.pick(&want, None)
                }
            }
        }
        None => room.pick(&want, here),
    };
    let node = match picked {
        Ok(node) => node,
        Err(why) => return Ok(Err(why.into())),
    };
    let storage = room.storage_on(&want, &node);
    let has = addresses_of(tx, &instance.id)?;
    let mut missing = Vec::new();
    for pool_id in [product.ipv4_pool_id, product.ipv6_pool_id]
        .into_iter()
        .flatten()
    {
        let pool = require_pool(tx, pool_id)?;
        let mut held = false;
        for ip in &has {
            held |= require_pool(tx, ip.pool_id)?.family == pool.family;
        }
        if held {
            continue;
        }
        if addresses::count_free(tx, pool.id)? == 0 {
            return Ok(Err(format!("IP 池「{}」没有空闲地址", pool.name)));
        }
        missing.push(pool);
    }
    for pool in missing {
        addresses::take(tx, &pool, &instance.id, None)?;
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
        None => new_password(),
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
            ssh_keys: if instance.windows {
                Vec::new()
            } else {
                instance.ssh_keys.clone()
            },
        },
        limits: if cluster.can(protocol::LIMITS) {
            limits_of(tx, instance)?
        } else {
            Default::default()
        },
        firewall: if cluster.can(protocol::FIREWALL) {
            firewall_of(tx, instance)?
        } else {
            Firewall::default()
        },
        container: instance.container,
    };
    let action = if instance.applied.is_some() {
        Action::Reinstall(spec)
    } else {
        Action::Create(spec)
    };
    tx.run(
        "UPDATE idc.instances SET status = 'creating', note = '', vmid = ?2, node = ?3,
             password = ?4, retry_at = NULL, updated_at = ?5, storage = ?6 WHERE id = ?1",
        &[
            instance.id.as_str().into(),
            vmid.into(),
            node.into(),
            password.into(),
            now().into(),
            storage.into(),
        ],
    )?;
    jobs::queue(tx, instance, &action, actor)?;
    Ok(Ok(()))
}

/// Whether the cluster has what the image is made from.
pub(super) fn in_stock(image: &Image, cluster: &Cluster) -> bool {
    let offered = &cluster.inventory;
    if image.container {
        let mut files = offered.container_templates.iter();
        return files.any(|f| f.id == image.template);
    }
    offered.templates.iter().any(|t| t.name == image.template)
}

/// Windows insists on three kinds of characters.
pub(super) fn mixed(password: &str) -> bool {
    let has = |f: fn(&u8) -> bool| password.bytes().any(|b| f(&b));
    has(u8::is_ascii_uppercase) && has(u8::is_ascii_lowercase) && has(u8::is_ascii_digit)
}

fn new_password() -> String {
    loop {
        let password = generate_random_password(PASSWORD_LEN);
        if mixed(&password) {
            return password;
        }
    }
}

/// Whether the node an instance is on can hold it at the size of this product.
pub fn has_room(tx: &Tx<'_>, instance: &Instance, product: &Product) -> AppResult<bool> {
    let cluster = require_cluster(tx, instance.cluster_id)?;
    let Some(node) = &instance.node else {
        return Ok(false);
    };
    let room = Room::of(tx, &cluster, &instance.id)?;
    let want = Want {
        disk_gb: product.size.disk_gb + instance.data_gb(),
        growth_gb: product.size.disk_gb - instance.size.disk_gb,
        storage: instance.storage.as_deref(),
        bridges: Vec::new(),
        ..Want::of(tx, product, None)?
    };
    Ok(room.fits_on(&want, node).is_ok())
}

/// What its machine should let in and out.
pub fn firewall_of(tx: &Tx<'_>, instance: &Instance) -> AppResult<Firewall> {
    Ok(Firewall {
        block_smtp: load_settings(tx)?.block_smtp && !instance.allow_smtp,
        closed: instance.firewall.closed,
        rules: instance.firewall.rules.clone(),
    })
}

/// What its machine may take of the node, less if it was too busy.
pub fn limits_of(tx: &Tx<'_>, instance: &Instance) -> AppResult<Limits> {
    let mut limits = instance.size.limits();
    let busy = instance.abuse.as_ref();
    if busy.is_some_and(|a| a.slowed && a.cpu) {
        let percent = load_settings(tx)?.abuse_slow_cpu_percent;
        let slow = (instance.size.cores * percent) as f64 / 100.0;
        limits.cpu = Some(limits.cpu.map_or(slow, |cpu| cpu.min(slow)));
    }
    Ok(limits)
}

/// The network an instance should have now, slowed down if its traffic is used up or too much.
pub fn network_of(tx: &Tx<'_>, instance: &Instance) -> AppResult<Network> {
    let ips = addresses_of(tx, &instance.id)?;
    let mut net = Network {
        bridge: String::new(),
        vlan: None,
        rate_mbps: instance.size.rate_mbps.map(|r| r as u32),
        ipv4: None,
        ipv6: None,
        extra_ips: Vec::new(),
        nameservers: Vec::new(),
        private: private::card_of(tx, instance)?,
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
    let busy = instance.abuse.as_ref();
    if instance.out_of_traffic() || busy.is_some_and(|a| a.slowed && a.traffic) {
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
