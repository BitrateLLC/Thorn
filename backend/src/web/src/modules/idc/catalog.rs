//! What there is to sell: clusters, addresses, images and products.

use super::capacity::Market;
use super::contracts::*;
use super::entities::*;
use super::{Idc, addresses, disks, now, private, provision};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{generate_machine_token, generate_uuid_v4};
use crate::shared::text::{optional_text, required_text};
use crate::shared::tx::{Cols, Entity, Tx, json};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use thorn_data::SqlValue;
use thorn_idc_protocol::{self as protocol, Cidr};

const NAME_MAX: usize = 60;
/// Most addresses added at once.
const MOST_ADDRESSES: usize = 4096;
/// Pending orders hold their place this long.
pub(super) const HOLD_SECS: i64 = 3600;

/// Rows of an id and a number.
fn tally(tx: &Tx<'_>, sql: &str) -> AppResult<HashMap<i64, i64>> {
    let rows = tx.0.query(sql, &[]).map_err(AppError::from_db)?;
    rows.iter()
        .map(|r| Ok((r.get_i64(0)?, r.get_i64(1)?)))
        .collect::<Result<_, String>>()
        .map_err(AppError::internal)
}

fn refuse_if(n: i64, message: impl FnOnce(i64) -> String) -> AppResult<()> {
    if n > 0 {
        return Err(AppError::conflict(message(n)));
    }
    Ok(())
}

impl Idc {
    // ---- Settings ----

    pub fn settings(&self) -> AppResult<IdcSettings> {
        self.tx(load_settings)
    }

    pub fn save_settings(&self, settings: IdcSettings) -> AppResult<IdcSettings> {
        if !(0..=3650).contains(&settings.delete_after_days) {
            return Err(AppError::bad_request("天数需在 0~3650 之间"));
        }
        if !(1..=100_000).contains(&settings.throttle_mbps) {
            return Err(AppError::bad_request("限速需在 1~100000 Mbps 之间"));
        }
        let hours = 0..=24 * 365;
        if !hours.contains(&settings.cancel_after_hours) || !hours.contains(&settings.ip_rest_hours)
        {
            return Err(AppError::bad_request("小时数需在 0~8760 之间"));
        }
        let share = 0..=100;
        if !share.contains(&settings.abuse_cpu_percent)
            || !(1..=100).contains(&settings.abuse_slow_cpu_percent)
        {
            return Err(AppError::bad_request("CPU 占比需在 1~100 之间"));
        }
        if !(0..=1_000_000).contains(&settings.abuse_mbps) {
            return Err(AppError::bad_request("上行带宽需在 0~1000000 Mbps 之间"));
        }
        if !(5..=1440).contains(&settings.abuse_minutes) {
            return Err(AppError::bad_request("滥用检测的时长需在 5~1440 分钟之间"));
        }
        self.tx(|tx| {
            tx.run(
                "INSERT INTO system_settings (key, value, updated_at) VALUES ('idc', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                &[json(&settings), now().into()],
            )
        })?;
        Ok(settings)
    }

    // ---- Clusters ----

    pub fn clusters(&self, with_token: bool) -> AppResult<Vec<ClusterView>> {
        self.tx(|tx| {
            let used = tally(
                tx,
                "SELECT cluster_id, COUNT(*) FROM idc.instances GROUP BY cluster_id",
            )?;
            let clusters: Vec<Cluster> = tx.list("ORDER BY id", &[])?;
            clusters
                .into_iter()
                .map(|c| {
                    Ok(ClusterView {
                        resting: resting(tx, &c)?,
                        update: self.update_for(&c),
                        upgrade: self.upgrade_state(c.id),
                        online: self.hub.is_online(c.id),
                        instances: used.get(&c.id).copied().unwrap_or(0),
                        id: c.id,
                        agent_id: c.agent_id,
                        token: with_token.then_some(c.token),
                        name: c.name,
                        region: c.region,
                        next_vmid: c.next_vmid,
                        memory_percent: c.memory_percent,
                        disk_percent: c.disk_percent,
                        isos: c.isos,
                        private: c.private,
                        backup_storage: c.backup_storage,
                        rescue_iso: c.rescue_iso,
                        features: c.features,
                        agent_version: c.agent_version,
                        pve_version: c.pve_version,
                        firewall_enabled: c.firewall_enabled,
                        last_seen_at: c.last_seen_at,
                        nodes: c.usage.nodes,
                        storages: c.usage.storages,
                        inventory: c.inventory,
                    })
                })
                .collect()
        })
    }

    /// Creates a cluster, or changes the one with this id. Returns its id.
    pub fn save_cluster(&self, id: Option<i64>, req: SaveClusterReq) -> AppResult<i64> {
        let name = required_text(&req.name, "名称", NAME_MAX)?;
        let region = optional_text(&req.region, "地区", NAME_MAX)?;
        if !(100..=999_000_000).contains(&req.next_vmid) {
            return Err(AppError::bad_request("起始 VMID 需在 100~999000000 之间"));
        }
        if !(10..=1000).contains(&req.memory_percent) {
            return Err(AppError::bad_request("内存可分配比例需在 10%~1000% 之间"));
        }
        if !(10..=1000).contains(&req.disk_percent) {
            return Err(AppError::bad_request("硬盘可分配比例需在 10%~1000% 之间"));
        }
        let chosen = |v: Option<String>| v.filter(|v| !v.trim().is_empty());
        let (backup_storage, rescue_iso) = (chosen(req.backup_storage), chosen(req.rescue_iso));
        let isos = checked_isos(req.isos)?;
        let id = self.tx(|tx| {
            let private = private::checked_range(tx, id, req.private)?;
            let Some(id) = id else {
                return tx.insert(
                    "INSERT INTO idc.clusters (agent_id, token, name, region, next_vmid,
                         memory_percent, created_at, updated_at, disk_percent, backup_storage,
                         rescue_iso, isos_json, private_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9, ?10, ?11, ?12)",
                    &[
                        generate_uuid_v4().into(),
                        generate_machine_token().into(),
                        name.into(),
                        region.into(),
                        req.next_vmid.into(),
                        req.memory_percent.into(),
                        now().into(),
                        req.disk_percent.into(),
                        backup_storage.into(),
                        rescue_iso.into(),
                        json(&isos),
                        json(&private),
                    ],
                );
            };
            if req.next_vmid < require_cluster(tx, id)?.next_vmid {
                return Err(AppError::bad_request("起始 VMID 只能调大，用过的不会再用"));
            }
            tx.run(
                "UPDATE idc.clusters SET name = ?2, region = ?3, next_vmid = ?4,
                     memory_percent = ?5, updated_at = ?6, disk_percent = ?7,
                     backup_storage = ?8, rescue_iso = ?9, isos_json = ?10, private_json = ?11
                 WHERE id = ?1",
                &[
                    id.into(),
                    name.into(),
                    region.into(),
                    req.next_vmid.into(),
                    req.memory_percent.into(),
                    now().into(),
                    req.disk_percent.into(),
                    backup_storage.into(),
                    rescue_iso.into(),
                    json(&isos),
                    json(&private),
                ],
            )?;
            Ok(id)
        })?;
        self.changed(None);
        Ok(id)
    }

    /// A new token; the agent has to be told.
    pub fn rotate_cluster_token(&self, id: i64) -> AppResult<()> {
        self.tx(|tx| {
            require_cluster(tx, id)?;
            tx.run(
                "UPDATE idc.clusters SET token = ?2, updated_at = ?3 WHERE id = ?1",
                &[id.into(), generate_machine_token().into(), now().into()],
            )
        })?;
        self.hub.disconnect(id);
        self.changed(None);
        Ok(())
    }

    pub fn delete_cluster(&self, id: i64) -> AppResult<()> {
        self.tx(|tx| {
            require_cluster(tx, id)?;
            let count = |table: &str| {
                tx.count(
                    &format!("SELECT COUNT(*) FROM idc.{table} WHERE cluster_id = ?1"),
                    &[id.into()],
                )
            };
            refuse_if(count("instances")?, |n| format!("集群里还有 {n} 台云主机"))?;
            refuse_if(count("products")?, |n| {
                format!("还有 {n} 个产品在用这个集群")
            })?;
            refuse_if(count("ip_pools")?, |n| format!("集群里还有 {n} 个 IP 池"))?;
            tx.run("DELETE FROM idc.clusters WHERE id = ?1", &[id.into()])
        })?;
        self.hub.disconnect(id);
        self.changed(None);
        Ok(())
    }

    // ---- Addresses ----

    pub fn pools(&self) -> AppResult<Vec<PoolView>> {
        self.tx(|tx| {
            let total = tally(tx, "SELECT pool_id, COUNT(*) FROM idc.ips GROUP BY pool_id")?;
            let used = tally(
                tx,
                "SELECT pool_id, COUNT(instance_id) FROM idc.ips GROUP BY pool_id",
            )?;
            let of = |counts: &HashMap<i64, i64>, id| counts.get(&id).copied().unwrap_or(0);
            let pools: Vec<Pool> = tx.list("ORDER BY cluster_id, id", &[])?;
            pools
                .into_iter()
                .map(|p| {
                    let network = network_of_pool(tx, &p)?;
                    Ok(PoolView {
                        total: of(&total, p.id),
                        used: of(&used, p.id),
                        id: p.id,
                        cluster_id: p.cluster_id,
                        name: p.name,
                        family: p.family,
                        bridge: p.bridge,
                        vlan: p.vlan,
                        network: network.map(|n| n.to_string()),
                        gateway: p.gateway,
                        nameservers: p.nameservers,
                        nat: p.nat,
                    })
                })
                .collect()
        })
    }

    pub fn save_pool(&self, id: Option<i64>, req: SavePoolReq) -> AppResult<i64> {
        let name = required_text(&req.name, "名称", NAME_MAX)?;
        let bridge = checked_bridge(&req.bridge)?;
        if req.vlan.is_some_and(|v| !(1..=4094).contains(&v)) {
            return Err(AppError::bad_request("VLAN 需在 1~4094 之间"));
        }
        let network: Cidr = req
            .network
            .trim()
            .parse()
            .ok()
            .filter(|n: &Cidr| !n.is_host())
            .ok_or_else(|| AppError::bad_request("网段格式如 192.0.2.0/24"))?;
        let family = if network.addr.is_ipv4() { 4 } else { 6 };
        let same_family = |a: &IpAddr| a.is_ipv4() == network.addr.is_ipv4();
        let gateway = match req.gateway.trim() {
            "" => None,
            text => Some(
                text.parse::<IpAddr>()
                    .ok()
                    .filter(same_family)
                    .ok_or_else(|| AppError::bad_request("网关地址不正确"))?
                    .to_string(),
            ),
        };
        let nameservers = req
            .nameservers
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.parse::<IpAddr>()
                    .map(|a| a.to_string())
                    .map_err(|_| AppError::bad_request(format!("DNS 地址 {s} 不正确")))
            })
            .collect::<AppResult<Vec<_>>>()?;
        let nat = addresses::checked_nat(req.nat, family)?;
        let (nat_ip, nat_first, nat_ports) = match nat.clone() {
            Some(nat) => (Some(nat.ip), Some(nat.first_port), Some(nat.ports)),
            None => (None, None, None),
        };
        let id = self.tx(|tx| {
            let cluster = require_cluster(tx, req.cluster_id)?;
            let vlan = req.vlan;
            let taken = |range| private::is_inside(range, &bridge, vlan);
            if cluster.private.as_ref().is_some_and(taken) {
                return Err(AppError::bad_request(
                    "这个 VLAN 在私有网络的范围里，请换一个",
                ));
            }
            let Some(id) = id else {
                let id = tx.insert(
                    "INSERT INTO idc.ip_pools (cluster_id, name, family, bridge, vlan, prefix,
                         gateway, nameservers_json, created_at, updated_at, nat_ip,
                         nat_first_port, nat_ports)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10, ?11, ?12)",
                    &[
                        req.cluster_id.into(),
                        name.into(),
                        family.into(),
                        bridge.as_str().into(),
                        vlan.into(),
                        i64::from(network.prefix).into(),
                        gateway.clone().into(),
                        json(&nameservers),
                        now().into(),
                        nat_ip.into(),
                        nat_first.into(),
                        nat_ports.into(),
                    ],
                )?;
                add_addresses(tx, &require_pool(tx, id)?, network, &req.addresses)?;
                addresses::allot_ports(tx, id)?;
                return Ok(id);
            };
            let old = require_pool(tx, id)?;
            if (old.cluster_id, old.family) != (req.cluster_id, family) {
                return Err(AppError::bad_request("已有 IP 池不能换集群或 IP 版本"));
            }
            if old.nat != nat {
                let used = tx.count(
                    "SELECT COUNT(instance_id) FROM idc.ips WHERE pool_id = ?1",
                    &[id.into()],
                )?;
                refuse_if(used, |n| {
                    format!("还有 {n} 台云主机在用，不能改公网 IP 和端口")
                })?;
                tx.run(
                    "UPDATE idc.ips SET nat_port = NULL WHERE pool_id = ?1",
                    &[id.into()],
                )?;
            }
            let outside: Vec<Ip> = tx.list("WHERE pool_id = ?1", &[id.into()])?;
            if let Some(ip) = outside.iter().find(|ip| !contains(network, &ip.address)) {
                return Err(AppError::bad_request(format!(
                    "池里的 {} 不在这个网段",
                    ip.address
                )));
            }
            tx.run(
                "UPDATE idc.ip_pools SET name = ?2, bridge = ?3, vlan = ?4, prefix = ?5,
                     gateway = ?6, nameservers_json = ?7, updated_at = ?8, nat_ip = ?9,
                     nat_first_port = ?10, nat_ports = ?11 WHERE id = ?1",
                &[
                    id.into(),
                    name.into(),
                    bridge.as_str().into(),
                    vlan.into(),
                    i64::from(network.prefix).into(),
                    gateway.clone().into(),
                    json(&nameservers),
                    now().into(),
                    nat_ip.into(),
                    nat_first.into(),
                    nat_ports.into(),
                ],
            )?;
            addresses::allot_ports(tx, id)?;
            let products: Vec<Product> =
                tx.list("WHERE ipv4_pool_id = ?1 OR ipv6_pool_id = ?1", &[id.into()])?;
            for p in products {
                check_pools(tx, p.cluster_id, p.ipv4_pool_id, p.ipv6_pool_id)?;
            }
            Ok(id)
        })?;
        self.changed(None);
        Ok(id)
    }

    pub fn delete_pool(&self, id: i64) -> AppResult<()> {
        self.tx(|tx| {
            require_pool(tx, id)?;
            refuse_if(
                tx.count(
                    "SELECT COUNT(instance_id) FROM idc.ips WHERE pool_id = ?1",
                    &[id.into()],
                )?,
                |n| format!("还有 {n} 个地址在使用"),
            )?;
            refuse_if(
                tx.count(
                    "SELECT COUNT(*) FROM idc.products WHERE ipv4_pool_id = ?1 OR ipv6_pool_id = ?1",
                    &[id.into()],
                )?,
                |n| format!("还有 {n} 个产品在用这个 IP 池"),
            )?;
            tx.run("DELETE FROM idc.ip_pools WHERE id = ?1", &[id.into()])
        })?;
        self.changed(None);
        Ok(())
    }

    pub fn addresses(&self, pool_id: i64) -> AppResult<Vec<AddressView>> {
        self.tx(|tx| {
            require_pool(tx, pool_id)?;
            let rest = load_settings(tx)?.ip_rest_hours * 3600;
            let mut list =
                tx.list::<AddressView>("WHERE a.pool_id = ?1 ORDER BY a.id", &[pool_id.into()])?;
            for ip in &mut list {
                ip.rests_until = ip.rests_until.map(|at| at + rest).filter(|&at| at > now());
            }
            Ok(list)
        })
    }

    /// Returns how many were new.
    pub fn add_addresses(&self, pool_id: i64, req: AddAddressesReq) -> AppResult<usize> {
        let added = self.tx(|tx| {
            let pool = require_pool(tx, pool_id)?;
            let network = match network_of_pool(tx, &pool)? {
                Some(network) => network,
                None => Cidr {
                    addr: parse_addresses(&req.addresses)?[0],
                    prefix: pool.prefix as u8,
                },
            };
            let added = add_addresses(tx, &pool, network, &req.addresses)?;
            addresses::allot_ports(tx, pool_id)?;
            Ok(added)
        })?;
        self.changed(None);
        Ok(added)
    }

    pub fn delete_address(&self, id: i64) -> AppResult<()> {
        self.tx(|tx| {
            let ip: Ip = tx
                .one("WHERE id = ?1", &[id.into()])?
                .ok_or_else(|| AppError::not_found("地址不存在"))?;
            if ip.instance_id.is_some() {
                return Err(AppError::conflict(format!("{} 正在使用", ip.address)));
            }
            tx.run("DELETE FROM idc.ips WHERE id = ?1", &[id.into()])
        })?;
        self.changed(None);
        Ok(())
    }

    // ---- Images ----

    pub fn images(&self) -> AppResult<Vec<ImageView>> {
        self.tx(|tx| {
            let images: Vec<Image> = tx.list("ORDER BY sort_order, id", &[])?;
            Ok(images
                .into_iter()
                .map(|i| ImageView {
                    id: i.id,
                    name: i.name,
                    template: i.template,
                    login: i.login,
                    min_disk_gb: i.min_disk_gb,
                    enabled: i.enabled,
                    container: i.container,
                    windows: i.windows,
                })
                .collect())
        })
    }

    pub fn save_image(&self, id: Option<i64>, req: SaveImageReq) -> AppResult<i64> {
        let name = required_text(&req.name, "名称", NAME_MAX)?;
        let template = required_text(&req.template, "模板", 255)?;
        if req.container && req.windows {
            return Err(AppError::bad_request("容器不能装 Windows"));
        }
        let login = required_text(&req.login, "登录用户", 32)?;
        if !login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        {
            return Err(AppError::bad_request("登录用户只能用字母、数字、- _ ."));
        }
        if !(0..=1 << 20).contains(&req.min_disk_gb) {
            return Err(AppError::bad_request("最小硬盘不正确"));
        }
        let mut params: Vec<SqlValue> = vec![
            name.into(),
            template.into(),
            login.into(),
            req.min_disk_gb.into(),
            req.enabled.into(),
            now().into(),
            req.container.into(),
            req.windows.into(),
        ];
        let id = self.tx(|tx| match id {
            None => tx.insert(
                "INSERT INTO idc.images (name, template, login, min_disk_gb, enabled,
                     created_at, updated_at, container, windows, sort_order)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7, ?8,
                         (SELECT COALESCE(MAX(sort_order), 0) + 1 FROM idc.images))",
                &params,
            ),
            Some(id) => {
                require_image(tx, id)?;
                params.push(id.into());
                tx.run(
                    "UPDATE idc.images SET name = ?1, template = ?2, login = ?3,
                         min_disk_gb = ?4, enabled = ?5, updated_at = ?6, container = ?7,
                         windows = ?8 WHERE id = ?9",
                    &params,
                )?;
                Ok(id)
            }
        })?;
        self.changed(None);
        Ok(id)
    }

    pub fn delete_image(&self, id: i64) -> AppResult<()> {
        self.tx(|tx| {
            require_image(tx, id)?;
            refuse_if(
                tx.count(
                    "SELECT COUNT(*) FROM idc.instances
                     WHERE image_id = ?1 AND status IN ('waiting', 'creating', 'failed')",
                    &[id.into()],
                )?,
                |n| format!("还有 {n} 台云主机等着用这个镜像开通"),
            )?;
            tx.run("DELETE FROM idc.images WHERE id = ?1", &[id.into()])
        })?;
        self.changed(None);
        Ok(())
    }

    pub fn reorder_images(&self, req: OrderReq) -> AppResult<()> {
        self.tx(|tx| reorder(tx, "images", &req.ids))
    }

    // ---- Products ----

    pub fn products(&self) -> AppResult<Vec<ProductView>> {
        self.tx(|tx| {
            let used = instances_by_product(tx)?;
            let products: Vec<Product> = tx.list("ORDER BY sort_order, id", &[])?;
            let clusters: Vec<Cluster> = tx.list("", &[])?;
            let full = full_ones(tx, &clusters, &products)?;
            Ok(products
                .into_iter()
                .map(|p| ProductView {
                    instances: used.get(&p.id).copied().unwrap_or(0),
                    full: full.contains(&p.id),
                    container: p.container,
                    packs: p.packs,
                    disks: p.disks,
                    addresses: p.addresses,
                    hourly_cents: p.hourly_cents,
                    ha: p.ha,
                    id: p.id,
                    cluster_id: p.cluster_id,
                    name: p.name,
                    description: p.description,
                    nodes: p.nodes,
                    storage: p.storage,
                    ipv4_pool_id: p.ipv4_pool_id,
                    ipv6_pool_id: p.ipv6_pool_id,
                    size: p.size,
                    price_cents: p.price_cents,
                    currency: p.currency,
                    billing: p.billing,
                    stock: p.stock,
                    enabled: p.enabled,
                })
                .collect())
        })
    }

    pub fn save_product(&self, id: Option<i64>, req: SaveProductReq) -> AppResult<i64> {
        let name = required_text(&req.name, "名称", NAME_MAX)?;
        let description = optional_text(&req.description, "说明", 500)?;
        let size = req.size.checked()?;
        if req.price_cents > 10_000_000_000 {
            return Err(AppError::bad_request("价格超出允许范围"));
        }
        let currency = required_text(&req.currency, "货币", 8)?.to_ascii_uppercase();
        let mut billing = req.billing;
        billing.mode = crate::modules::subscriptions::terms::BillingMode::Monthly;
        let billing = billing.validated(req.price_cents, None)?;
        if req.stock.is_some_and(|s| s < 0) {
            return Err(AppError::bad_request("库存不能小于 0"));
        }
        let storage = req.storage.filter(|s| !s.trim().is_empty());
        if req.container && storage.is_none() {
            return Err(AppError::bad_request("容器产品需要选择存储"));
        }
        let disk_on = storage.clone();
        let packs = checked_packs(req.packs)?;
        let disks = disks::checked_offer(req.disks, req.container)?;
        let addresses = addresses::checked_offer(req.addresses)?;
        if req
            .hourly_cents
            .is_some_and(|c| !(1..=100_000_000).contains(&c))
        {
            return Err(AppError::bad_request("每小时的价格超出允许范围"));
        }
        let mut params: Vec<SqlValue> = vec![
            req.cluster_id.into(),
            name.into(),
            description.into(),
            json(&req.nodes),
            storage.into(),
            req.ipv4_pool_id.into(),
            req.ipv6_pool_id.into(),
            size.cores.into(),
            size.memory_mb.into(),
            size.disk_gb.into(),
            size.rate_mbps.into(),
            size.traffic_gb.into(),
            size.snapshot_limit.into(),
            req.price_cents.into(),
            currency.into(),
            json(&billing),
            req.stock.into(),
            req.enabled.into(),
            now().into(),
            size.cpu_percent.into(),
            size.disk_iops.into(),
            size.disk_mbps.into(),
            size.backup_limit.into(),
            req.container.into(),
            json(&packs),
            json(&disks),
            json(&addresses),
            req.hourly_cents.into(),
            req.ha.into(),
        ];
        let id = self.tx(|tx| {
            let cluster = require_cluster(tx, req.cluster_id)?;
            check_pools(tx, req.cluster_id, req.ipv4_pool_id, req.ipv6_pool_id)?;
            if req.ha && !may_move(&cluster, disk_on.as_deref()) {
                return Err(AppError::bad_request(
                    "故障自动恢复要求选共享存储，并且 Orris 装的时候开了 --ha",
                ));
            }
            let Some(id) = id else {
                return tx.insert(
                    "INSERT INTO idc.products (cluster_id, name, description, nodes_json, storage,
                         ipv4_pool_id, ipv6_pool_id, cores, memory_mb, disk_gb, rate_mbps,
                         traffic_gb, snapshot_limit, price_cents, currency, billing_json, stock,
                         enabled, created_at, updated_at, cpu_percent, disk_iops, disk_mbps,
                         backup_limit, container, packs_json, disks_json, addresses_json,
                         hourly_cents, ha, sort_order)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                             ?16, ?17, ?18, ?19, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26,
                             ?27, ?28, ?29,
                             (SELECT COALESCE(MAX(sort_order), 0) + 1 FROM idc.products))",
                    &params,
                );
            };
            let old = require_product(tx, id)?;
            if old.cluster_id != req.cluster_id {
                refuse_if(count_instances(tx, id)?, |n| {
                    format!("已有 {n} 台云主机，不能换集群")
                })?;
            }
            if old.container != req.container {
                refuse_if(count_instances(tx, id)?, |n| {
                    format!("已有 {n} 台云主机，不能在虚拟机和容器之间切换")
                })?;
            }
            params.push(id.into());
            tx.run(
                "UPDATE idc.products SET cluster_id = ?1, name = ?2, description = ?3,
                     nodes_json = ?4, storage = ?5, ipv4_pool_id = ?6, ipv6_pool_id = ?7,
                     cores = ?8, memory_mb = ?9, disk_gb = ?10, rate_mbps = ?11,
                     traffic_gb = ?12, snapshot_limit = ?13, price_cents = ?14, currency = ?15,
                     billing_json = ?16, stock = ?17, enabled = ?18, updated_at = ?19,
                     cpu_percent = ?20, disk_iops = ?21, disk_mbps = ?22, backup_limit = ?23,
                     container = ?24, packs_json = ?25, disks_json = ?26,
                     addresses_json = ?27, hourly_cents = ?28, ha = ?29
                 WHERE id = ?30",
                &params,
            )?;
            Ok(id)
        })?;
        self.changed(None);
        Ok(id)
    }

    pub fn delete_product(&self, id: i64) -> AppResult<()> {
        self.tx(|tx| {
            require_product(tx, id)?;
            refuse_if(count_instances(tx, id)?, |n| {
                format!("还有 {n} 台云主机属于这个产品，可以先停售")
            })?;
            tx.run("DELETE FROM idc.products WHERE id = ?1", &[id.into()])
        })?;
        self.changed(None);
        Ok(())
    }

    pub fn require_products(&self, ids: &[i64]) -> AppResult<()> {
        self.tx(|tx| {
            ids.iter()
                .try_for_each(|&id| require_product(tx, id).map(drop))
        })
    }

    pub fn reorder_products(&self, req: OrderReq) -> AppResult<()> {
        self.tx(|tx| reorder(tx, "products", &req.ids))
    }

    /// What buyers may choose from.
    pub fn store(&self) -> AppResult<StoreView> {
        self.tx(|tx| {
            let images: Vec<Image> = tx.list("WHERE enabled = 1 ORDER BY sort_order, id", &[])?;
            let clusters: Vec<Cluster> = tx.list("", &[])?;
            let products: Vec<Product> =
                tx.list("WHERE enabled = 1 ORDER BY sort_order, id", &[])?;
            let full = full_ones(tx, &clusters, &products)?;
            let mut shown = Vec::new();
            for p in products {
                let Some(cluster) = clusters.iter().find(|c| c.id == p.cluster_id) else {
                    continue;
                };
                let v4 = p.ipv4_pool_id.map(|id| require_pool(tx, id)).transpose()?;
                let addresses = addresses::offer_for(Some(&p), v4.as_ref());
                shown.push(StoreProduct {
                    addresses,
                    hourly_cents: p.hourly_cents,
                    ha: p.ha && cluster.can(protocol::HA),
                    sold_out: full.contains(&p.id),
                    container: p.container,
                    nat_ports: v4.and_then(|pool| pool.nat).map(|nat| nat.ports),
                    image_ids: images
                        .iter()
                        .filter(|i| goes_with(i, &p, cluster))
                        .map(|i| i.id)
                        .collect(),
                    region: cluster.region.clone(),
                    disks: p.disks.filter(|_| cluster.can(protocol::DISKS)),
                    ipv4: p.ipv4_pool_id.is_some(),
                    ipv6: p.ipv6_pool_id.is_some(),
                    id: p.id,
                    name: p.name,
                    description: p.description,
                    size: p.size,
                    price_cents: p.price_cents,
                    currency: p.currency,
                    billing: p.billing,
                });
            }
            Ok(StoreView {
                products: shown,
                images: images
                    .into_iter()
                    .map(|i| StoreImage {
                        id: i.id,
                        name: i.name,
                        min_disk_gb: i.min_disk_gb,
                        container: i.container,
                        windows: i.windows,
                    })
                    .collect(),
            })
        })
    }
}

impl Entity for AddressView {
    const SELECT: &'static str = "a.id, a.address, a.instance_id, i.name, a.nat_port,
        a.released_at FROM idc.ips a LEFT JOIN idc.instances i ON i.id = a.instance_id";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            address: c.text()?,
            instance_id: c.opt_text()?,
            instance_name: c.opt_text()?,
            nat_port: c.opt_int()?,
            // Until the caller adds how long that takes.
            rests_until: c.opt_int()?,
        })
    }
}

pub(super) fn load_settings(tx: &Tx<'_>) -> AppResult<IdcSettings> {
    let raw = tx.text("SELECT value FROM system_settings WHERE key = 'idc'", &[])?;
    raw.map_or(Ok(IdcSettings::default()), |raw| {
        serde_json::from_str(&raw)
            .map_err(|e| AppError::internal(format!("stored IDC settings are invalid: {e}")))
    })
}

/// How far the nodes under maintenance are.
fn resting(tx: &Tx<'_>, cluster: &Cluster) -> AppResult<Vec<RestView>> {
    let mut list = Vec::new();
    for (node, rest) in &cluster.resting {
        let there: Vec<Instance> = tx.list(
            "WHERE i.cluster_id = ?1 AND i.node = ?2",
            &[cluster.id.into(), node.as_str().into()],
        )?;
        let stuck = there.iter().filter_map(|i| {
            Some(StuckView {
                why: rest.stuck.get(&i.id)?.clone(),
                id: i.id.clone(),
                name: i.name.clone(),
            })
        });
        list.push(RestView {
            node: node.clone(),
            emptying: rest.emptying,
            left: there.len() as i64,
            stuck: stuck.collect(),
        });
    }
    Ok(list)
}

pub(super) fn checked_bridge(raw: &str) -> AppResult<String> {
    let bridge = required_text(raw, "网桥", 32)?;
    let fine = |b: u8| b.is_ascii_alphanumeric() || b"_-.".contains(&b);
    if !bridge.bytes().all(fine) {
        return Err(AppError::bad_request("网桥名称不正确"));
    }
    Ok(bridge)
}

fn checked_isos(isos: Vec<IsoChoice>) -> AppResult<Vec<IsoChoice>> {
    if isos.len() > 50 {
        return Err(AppError::bad_request("光盘最多 50 个"));
    }
    let mut out: Vec<IsoChoice> = Vec::new();
    for iso in isos {
        if !iso.id.contains(":iso/") || out.iter().any(|o| o.id == iso.id) {
            return Err(AppError::bad_request("光盘不正确或重复"));
        }
        let name = required_text(&iso.name, "光盘名称", NAME_MAX)?;
        out.push(IsoChoice { id: iso.id, name });
    }
    Ok(out)
}

fn goes_with(image: &Image, product: &Product, cluster: &Cluster) -> bool {
    image.container == product.container && fits(image, &product.size, cluster)
}

/// Whether the image can run in an instance of this size on this cluster.
pub(super) fn fits(image: &Image, size: &Size, cluster: &Cluster) -> bool {
    let small_enough = |template: &thorn_idc_protocol::Template| {
        template.name == image.template && i64::from(template.disk_gb) <= size.disk_gb
    };
    let mut templates = cluster.inventory.templates.iter();
    image.min_disk_gb <= size.disk_gb
        && if image.container {
            provision::in_stock(image, cluster)
        } else {
            templates.any(small_enough)
        }
}

fn instances_by_product(tx: &Tx<'_>) -> AppResult<HashMap<i64, i64>> {
    tally(
        tx,
        "SELECT product_id, COUNT(*) FROM idc.instances GROUP BY product_id",
    )
}

fn count_instances(tx: &Tx<'_>, product_id: i64) -> AppResult<i64> {
    tx.count(
        "SELECT COUNT(*) FROM idc.instances WHERE product_id = ?1",
        &[product_id.into()],
    )
}

/// The products of which none can be sold right now.
fn full_ones(tx: &Tx<'_>, clusters: &[Cluster], products: &[Product]) -> AppResult<HashSet<i64>> {
    let images: Vec<Image> = tx.list("WHERE enabled = 1", &[])?;
    let mut full = HashSet::new();
    for cluster in clusters {
        let mine: Vec<&Product> = products
            .iter()
            .filter(|p| p.cluster_id == cluster.id)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let market = Market::open(tx, cluster)?;
        for product in mine {
            let mut there = false;
            if places_left(tx, product)?.is_none_or(|left| left > 0) {
                for image in images.iter().filter(|i| goes_with(i, product, cluster)) {
                    there |= market.has(tx, product, image)?;
                }
            }
            if !there {
                full.insert(product.id);
            }
        }
    }
    Ok(full)
}

/// Whether one more can be sold, made from this image.
pub(super) fn is_available(tx: &Tx<'_>, product: &Product, image: &Image) -> AppResult<bool> {
    if places_left(tx, product)?.is_some_and(|left| left <= 0) {
        return Ok(false);
    }
    let cluster = require_cluster(tx, product.cluster_id)?;
    Market::open(tx, &cluster)?.has(tx, product, image)
}

fn checked_packs(mut packs: Vec<Pack>) -> AppResult<Vec<Pack>> {
    let fine =
        |p: &Pack| (1..=1_000_000).contains(&p.gb) && (1..=10_000_000_000).contains(&p.price_cents);
    if packs.len() > 10 || !packs.iter().all(fine) {
        return Err(AppError::bad_request(
            "流量包最多 10 个，流量和价格都要大于 0",
        ));
    }
    packs.sort_by_key(|p| p.gb);
    if packs.windows(2).any(|two| two[0].gb == two[1].gb) {
        return Err(AppError::bad_request("流量包的大小不能重复"));
    }
    Ok(packs)
}

/// How many more may be sold; `None` for any number.
pub(super) fn places_left(tx: &Tx<'_>, product: &Product) -> AppResult<Option<i64>> {
    let Some(stock) = product.stock else {
        return Ok(None);
    };
    let ordered = tx.count(
        "SELECT COUNT(*) FROM idc.orders
         WHERE product_id = ?1 AND kind = 'new' AND status = 'pending' AND created_at > ?2",
        &[product.id.into(), (now() - HOLD_SECS).into()],
    )?;
    Ok(Some(stock - count_instances(tx, product.id)? - ordered))
}

/// An instance has one card, so both pools must be on the same network.
/// Whether machines with their disk there can be started on other nodes.
fn may_move(cluster: &Cluster, storage: Option<&str>) -> bool {
    cluster.can(protocol::HA) && storage.is_none_or(|s| cluster.is_shared(s))
}

fn check_pools(tx: &Tx<'_>, cluster_id: i64, v4: Option<i64>, v6: Option<i64>) -> AppResult<()> {
    let mut wires = Vec::new();
    for (id, family) in [(v4, 4), (v6, 6)] {
        let Some(id) = id else { continue };
        let pool = require_pool(tx, id)?;
        if pool.cluster_id != cluster_id || pool.family != family {
            return Err(AppError::bad_request(format!(
                "IP 池「{}」不属于这个集群，或 IP 版本不对",
                pool.name
            )));
        }
        wires.push((pool.bridge, pool.vlan));
    }
    match wires.as_slice() {
        [] => Err(AppError::bad_request("请至少选择一个 IP 池")),
        [a, b] if a != b => Err(AppError::bad_request("IPv4 和 IPv6 池的网桥与 VLAN 要一样")),
        _ => Ok(()),
    }
}

/// The network of a pool is not kept; its gateway or an address in it tells.
pub(super) fn network_of_pool(tx: &Tx<'_>, pool: &Pool) -> AppResult<Option<Cidr>> {
    let known = match &pool.gateway {
        Some(gateway) => Some(gateway.clone()),
        None => tx.text(
            "SELECT address FROM idc.ips WHERE pool_id = ?1 LIMIT 1",
            &[pool.id.into()],
        )?,
    };
    let Some(known) = known else { return Ok(None) };
    let addr = known
        .parse()
        .map_err(|_| AppError::internal("stored address is invalid"))?;
    let prefix = pool.prefix as u8;
    Ok(Some(Cidr { addr, prefix }.network()))
}

fn reorder(tx: &Tx<'_>, table: &str, ids: &[i64]) -> AppResult<()> {
    let all = tx.count(&format!("SELECT COUNT(*) FROM idc.{table}"), &[])?;
    let mut changed = 0;
    for (at, &id) in ids.iter().enumerate() {
        changed += tx.run(
            &format!("UPDATE idc.{table} SET sort_order = ?2 WHERE id = ?1"),
            &[id.into(), (at as i64 + 1).into()],
        )?;
    }
    if changed as i64 != all || ids.len() as i64 != all {
        return Err(AppError::conflict("列表已变化，请刷新后重试"));
    }
    Ok(())
}

fn contains(network: Cidr, address: &str) -> bool {
    let Ok(addr) = address.parse::<IpAddr>() else {
        return false;
    };
    addr.is_ipv4() == network.addr.is_ipv4()
        && Cidr {
            addr,
            prefix: network.prefix,
        }
        .network()
            == network.network()
}

fn add_addresses(tx: &Tx<'_>, pool: &Pool, network: Cidr, text: &str) -> AppResult<usize> {
    let mut added = 0;
    for addr in parse_addresses(text)? {
        let address = addr.to_string();
        if !contains(network, &address) {
            return Err(AppError::bad_request(format!(
                "{address} 不在网段 {}/{} 里",
                network.network().addr,
                network.prefix
            )));
        }
        if pool.gateway.as_ref() == Some(&address) {
            continue;
        }
        let elsewhere = tx.text(
            "SELECT p.name FROM idc.ips a JOIN idc.ip_pools p ON p.id = a.pool_id
             WHERE a.address = ?1 AND p.cluster_id = ?2 AND p.id <> ?3",
            &[
                address.as_str().into(),
                pool.cluster_id.into(),
                pool.id.into(),
            ],
        )?;
        if let Some(name) = elsewhere {
            return Err(AppError::conflict(format!(
                "{address} 已经在 IP 池「{name}」里"
            )));
        }
        added += tx.run(
            "INSERT INTO idc.ips (pool_id, address) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            &[pool.id.into(), address.into()],
        )?;
    }
    Ok(added)
}

/// Single addresses and ranges, in the order given.
fn parse_addresses(text: &str) -> AppResult<Vec<IpAddr>> {
    let mut out = Vec::new();
    for part in text
        .split(|c: char| c.is_whitespace() || ",，;；".contains(c))
        .filter(|s| !s.is_empty())
    {
        let bad = || {
            AppError::bad_request(format!(
                "看不懂地址「{part}」，格式如 192.0.2.10-192.0.2.50"
            ))
        };
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let first: IpAddr = first.parse().map_err(|_| bad())?;
        let last: IpAddr = last.parse().map_err(|_| bad())?;
        let (from, to): (u128, u128) = match (first, last) {
            (IpAddr::V4(a), IpAddr::V4(b)) => (a.to_bits().into(), b.to_bits().into()),
            (IpAddr::V6(a), IpAddr::V6(b)) => (a.to_bits(), b.to_bits()),
            _ => return Err(bad()),
        };
        if to < from {
            return Err(bad());
        }
        if to - from >= (MOST_ADDRESSES - out.len()) as u128 {
            return Err(AppError::bad_request(format!(
                "一次最多添加 {MOST_ADDRESSES} 个地址"
            )));
        }
        out.extend((from..=to).map(|bits| match first {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::from_bits(bits as u32)),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::from_bits(bits)),
        }));
    }
    if out.is_empty() {
        return Err(AppError::bad_request("请填写要分配的地址"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_come_one_by_one_and_in_ranges() {
        let read = |text: &str| {
            parse_addresses(text).map(|v| v.iter().map(IpAddr::to_string).collect::<Vec<_>>())
        };
        assert_eq!(
            read("192.0.2.9\n192.0.2.254-192.0.3.1, 2001:db8::a-2001:db8::b").unwrap(),
            [
                "192.0.2.9",
                "192.0.2.254",
                "192.0.2.255",
                "192.0.3.0",
                "192.0.3.1",
                "2001:db8::a",
                "2001:db8::b"
            ]
        );
        for bad in ["", "x", "192.0.2.9-192.0.2.1", "192.0.2.1-::1", "::-ffff::"] {
            assert!(read(bad).is_err(), "{bad}");
        }
        let network = "192.0.2.128/25".parse().unwrap();
        assert!(contains(network, "192.0.2.200"));
        assert!(!contains(network, "192.0.2.100"));
        assert!(!contains(network, "::1"));
    }
}
