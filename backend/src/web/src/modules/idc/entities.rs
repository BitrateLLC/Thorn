//! The rows of the `idc` schema.

use crate::modules::subscriptions::terms::PlanBilling;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::{Cols, Entity, Tx};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thorn_idc_protocol::{
    Backup, Difference, Filesystem, Firewall, Inventory, Limits, Network, Report, Rule, Snapshot,
};

/// Not listed for so long, a machine counts as gone.
pub const MISSING_AFTER_SECS: i64 = 300;

#[derive(Debug, Clone)]
pub struct Cluster {
    pub id: i64,
    pub agent_id: String,
    pub token: String,
    pub name: String,
    pub region: String,
    pub next_vmid: i64,
    pub memory_percent: i64,
    pub disk_percent: i64,
    pub agent_version: Option<String>,
    pub pve_version: Option<String>,
    pub firewall_enabled: Option<bool>,
    pub inventory: Inventory,
    /// Without the instances; those have rows of their own.
    pub usage: Report,
    pub last_seen_at: Option<i64>,
    /// What its agent can do beyond the first release.
    pub features: Vec<String>,
    pub backup_storage: Option<String>,
    /// Disc image that machines in trouble start from.
    pub rescue_iso: Option<String>,
    /// Nodes that take no new machines, by name.
    pub resting: BTreeMap<String, Rest>,
    /// Discs customers may start from.
    pub isos: Vec<IsoChoice>,
    pub private: Option<PrivateRange>,
}

/// A node under maintenance.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rest {
    /// Its machines move to other nodes, one after the other.
    pub emptying: bool,
    /// Instances that could not move, and why.
    pub stuck: BTreeMap<String, String>,
}

/// A disc image, and what customers read instead of its file name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsoChoice {
    pub id: String,
    pub name: String,
}

/// Each customer's private network has a VLAN of its own out of these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateRange {
    pub bridge: String,
    pub first_vlan: i64,
    pub last_vlan: i64,
}

impl Cluster {
    pub fn can(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }

    /// Whether the agent lists this storage as one that all nodes share.
    pub fn is_shared(&self, storage: &str) -> bool {
        let mut storages = self.inventory.storages.iter();
        storages.any(|s| s.name == storage && s.shared)
    }
}

impl Entity for Cluster {
    const SELECT: &'static str = "id, agent_id, token, name, region, next_vmid, memory_percent,
        disk_percent, agent_version, pve_version, firewall_enabled, inventory_json, usage_json,
        last_seen_at, features_json, backup_storage, rescue_iso, resting_json, isos_json,
        private_json
        FROM idc.clusters";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            agent_id: c.text()?,
            token: c.text()?,
            name: c.text()?,
            region: c.text()?,
            next_vmid: c.int()?,
            memory_percent: c.int()?,
            disk_percent: c.int()?,
            agent_version: c.opt_text()?,
            pve_version: c.opt_text()?,
            firewall_enabled: c.opt_int()?.map(|v| v != 0),
            inventory: loose(c)?,
            usage: loose(c)?,
            last_seen_at: c.opt_int()?,
            features: loose(c)?,
            backup_storage: c.opt_text()?,
            rescue_iso: c.opt_text()?,
            resting: c.json()?,
            isos: c.json()?,
            private: c.json()?,
        })
    }
}

/// What an agent said: before its first word it is `{}`, and an older agent may have said it
/// differently. The next message replaces it.
fn loose<T: serde::de::DeserializeOwned + Default>(c: &mut Cols<'_>) -> Result<T, String> {
    Ok(serde_json::from_str(&c.text()?).unwrap_or_default())
}

#[derive(Debug, Clone)]
pub struct Pool {
    pub id: i64,
    pub cluster_id: i64,
    pub name: String,
    pub family: i64,
    pub bridge: String,
    pub vlan: Option<i64>,
    pub prefix: i64,
    pub gateway: Option<String>,
    pub nameservers: Vec<String>,
    pub nat: Option<Nat>,
}

/// Machines behind one public address: each gets a block of its ports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nat {
    pub ip: String,
    pub first_port: i64,
    /// For each machine.
    pub ports: i64,
}

impl Entity for Pool {
    const SELECT: &'static str = "id, cluster_id, name, family, bridge, vlan, prefix, gateway,
        nameservers_json, nat_ip, nat_first_port, nat_ports FROM idc.ip_pools";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            cluster_id: c.int()?,
            name: c.text()?,
            family: c.int()?,
            bridge: c.text()?,
            vlan: c.opt_int()?,
            prefix: c.int()?,
            gateway: c.opt_text()?,
            nameservers: c.json()?,
            nat: match (c.opt_text()?, c.opt_int()?, c.opt_int()?) {
                (Some(ip), Some(first_port), Some(ports)) => Some(Nat {
                    ip,
                    first_port,
                    ports,
                }),
                _ => None,
            },
        })
    }
}

#[derive(Debug, Clone)]
pub struct Ip {
    pub id: i64,
    pub pool_id: i64,
    pub address: String,
    pub instance_id: Option<String>,
    /// Beyond the one a machine has as its own.
    pub extra: bool,
    pub rdns: Option<String>,
    /// First of its ports on the public address of the pool.
    pub nat_port: Option<i64>,
    /// A month, if it was bought on top.
    pub price_cents: i64,
}

impl Entity for Ip {
    const SELECT: &'static str = "id, pool_id, address, instance_id, extra, rdns, nat_port,
        price_cents FROM idc.ips";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            pool_id: c.int()?,
            address: c.text()?,
            instance_id: c.opt_text()?,
            extra: c.flag()?,
            rdns: c.opt_text()?,
            nat_port: c.opt_int()?,
            price_cents: c.int()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Image {
    pub id: i64,
    pub name: String,
    pub template: String,
    pub login: String,
    pub min_disk_gb: i64,
    pub enabled: bool,
    /// For containers; `template` is then the id of a file.
    pub container: bool,
    pub windows: bool,
}

impl Entity for Image {
    const SELECT: &'static str = "id, name, template, login, min_disk_gb, enabled, container,
        windows FROM idc.images";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            name: c.text()?,
            template: c.text()?,
            login: c.text()?,
            min_disk_gb: c.int()?,
            enabled: c.flag()?,
            container: c.flag()?,
            windows: c.flag()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Product {
    pub id: i64,
    pub cluster_id: i64,
    pub name: String,
    pub description: String,
    pub nodes: Vec<String>,
    pub storage: Option<String>,
    pub ipv4_pool_id: Option<i64>,
    pub ipv6_pool_id: Option<i64>,
    pub size: Size,
    pub price_cents: i64,
    pub currency: String,
    pub billing: PlanBilling,
    pub stock: Option<i64>,
    pub enabled: bool,
    pub container: bool,
    pub packs: Vec<Pack>,
    /// Data disks that go with it, if they are on sale.
    pub disks: Option<DiskOffer>,
    pub addresses: Option<AddressOffer>,
    /// Price of an hour, if it can be had without a term.
    pub hourly_cents: Option<i64>,
    /// Its machines are started on another node if their own one fails.
    pub ha: bool,
}

/// More traffic for the rest of a month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub gb: i64,
    pub price_cents: i64,
}

/// Data disks are sold in steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskOffer {
    pub step_gb: i64,
    /// A month, for each step.
    pub price_cents: i64,
    /// For one disk.
    pub max_gb: i64,
    pub max_disks: i64,
    /// Backups hold them as well.
    #[serde(default)]
    pub in_backups: bool,
}

/// What customers can do about their IPv4 addresses. Not for those that share one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressOffer {
    /// A month for each further one; none are on sale if absent.
    pub price_cents: Option<i64>,
    /// Further ones for one machine.
    pub max: i64,
    /// For another address instead of one they have; not possible if absent.
    pub replace_cents: Option<i64>,
}

/// A data disk of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceDisk {
    /// The machine shows it as part of the serial number.
    pub id: String,
    pub gb: i64,
    /// A month.
    pub price_cents: i64,
    /// How big it is in the machine; 0 as long as it is not there.
    #[serde(default)]
    pub applied_gb: i64,
    #[serde(default)]
    pub deleting: bool,
    /// It was there, but the machine has it no more.
    #[serde(default)]
    pub lost: bool,
}

impl InstanceDisk {
    pub fn new(id: &str, gb: i64, price_cents: i64) -> Self {
        Self {
            id: id.to_string(),
            gb,
            price_cents,
            applied_gb: 0,
            deleting: false,
            lost: false,
        }
    }
}

impl Entity for Product {
    const SELECT: &'static str = "id, cluster_id, name, description, nodes_json, storage,
        ipv4_pool_id, ipv6_pool_id, cores, memory_mb, disk_gb, rate_mbps, traffic_gb,
        snapshot_limit, cpu_percent, disk_iops, disk_mbps, backup_limit, price_cents, currency,
        billing_json, stock, enabled, container, packs_json, disks_json,
        addresses_json, hourly_cents, ha FROM idc.products";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            cluster_id: c.int()?,
            name: c.text()?,
            description: c.text()?,
            nodes: c.json()?,
            storage: c.opt_text()?,
            ipv4_pool_id: c.opt_int()?,
            ipv6_pool_id: c.opt_int()?,
            size: Size::read(c)?,
            price_cents: c.int()?,
            currency: c.text()?,
            billing: c.json()?,
            stock: c.opt_int()?,
            enabled: c.flag()?,
            container: c.flag()?,
            packs: c.json()?,
            disks: c.json()?,
            addresses: c.json()?,
            hourly_cents: c.opt_int()?,
            ha: c.flag()?,
        })
    }
}

/// What a customer pays for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub cores: i64,
    pub memory_mb: i64,
    pub disk_gb: i64,
    pub rate_mbps: Option<i64>,
    /// A month, both directions together.
    pub traffic_gb: Option<i64>,
    pub snapshot_limit: i64,
    /// Share of its cores it may use for long; all if absent.
    #[serde(default)]
    pub cpu_percent: Option<i64>,
    #[serde(default)]
    pub disk_iops: Option<i64>,
    /// MB a second, each way.
    #[serde(default)]
    pub disk_mbps: Option<i64>,
    #[serde(default)]
    pub backup_limit: i64,
}

impl Size {
    pub fn limits(&self) -> Limits {
        Limits {
            cpu: self
                .cpu_percent
                .map(|percent| (self.cores * percent) as f64 / 100.0),
            disk_iops: self.disk_iops.map(|v| v as u32),
            disk_mbps: self.disk_mbps.map(|v| v as u32),
        }
    }

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            cores: c.int()?,
            memory_mb: c.int()?,
            disk_gb: c.int()?,
            rate_mbps: c.opt_int()?,
            traffic_gb: c.opt_int()?,
            snapshot_limit: c.int()?,
            cpu_percent: c.opt_int()?,
            disk_iops: c.opt_int()?,
            disk_mbps: c.opt_int()?,
            backup_limit: c.int()?,
        })
    }

    pub fn checked(self) -> AppResult<Self> {
        let within = |v: i64, max: i64, what: &str| {
            if (1..=max).contains(&v) {
                Ok(())
            } else {
                Err(AppError::bad_request(format!("{what}需在 1~{max} 之间")))
            }
        };
        within(self.cores, 512, "CPU 核数")?;
        within(self.memory_mb, 4 << 20, "内存（MB）")?;
        within(self.disk_gb, 1 << 20, "硬盘（GB）")?;
        if let Some(rate) = self.rate_mbps {
            within(rate, 1_000_000, "带宽（Mbps）")?;
        }
        if let Some(traffic) = self.traffic_gb {
            within(traffic, 10_000_000, "每月流量（GB）")?;
        }
        if self.memory_mb < 128 {
            return Err(AppError::bad_request("内存至少 128 MB"));
        }
        if !(0..=50).contains(&self.snapshot_limit) {
            return Err(AppError::bad_request("快照数量需在 0~50 之间"));
        }
        if !(0..=50).contains(&self.backup_limit) {
            return Err(AppError::bad_request("备份数量需在 0~50 之间"));
        }
        if let Some(percent) = self.cpu_percent {
            within(percent, 100, "CPU 限制（%）")?;
        }
        if let Some(iops) = self.disk_iops {
            within(iops, 1_000_000, "硬盘 IOPS")?;
        }
        if let Some(speed) = self.disk_mbps {
            within(speed, 100_000, "硬盘读写（MB/s）")?;
        }
        Ok(self)
    }
}

/// What a machine was last given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Applied {
    pub cores: i64,
    pub memory_mb: i64,
    pub disk_gb: i64,
    pub network: Network,
    #[serde(default)]
    pub limits: Limits,
    #[serde(default)]
    pub firewall: Firewall,
    #[serde(default)]
    pub ha: bool,
}

/// What an owner lets in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FirewallChoice {
    /// Nothing but what a rule accepts.
    pub closed: bool,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Paid for, no machine yet.
    Waiting,
    Creating,
    Active,
    /// Creating or reinstalling it did not work out.
    Failed,
    Deleting,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Creating => "creating",
            Self::Active => "active",
            Self::Failed => "failed",
            Self::Deleting => "deleting",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Instance {
    pub id: String,
    pub user_id: i64,
    pub username: String,
    pub cluster_id: i64,
    pub product_id: i64,
    pub image_id: Option<i64>,
    pub image_name: String,
    pub name: String,
    pub status: Status,
    pub note: String,
    pub vmid: Option<i64>,
    pub node: Option<String>,
    pub size: Size,
    pub price_cents: i64,
    pub currency: String,
    pub billing: PlanBilling,
    pub expires_at: Option<i64>,
    pub held: bool,
    pub login: String,
    pub password: Option<String>,
    pub ssh_keys: Vec<String>,
    pub applied: Option<Applied>,
    pub retry_at: Option<i64>,
    pub running: bool,
    pub suspended: bool,
    pub reboot_required: bool,
    pub cpu: Option<f64>,
    pub memory_used: Option<i64>,
    pub uptime_secs: Option<i64>,
    pub seen_at: Option<i64>,
    pub snapshots: Vec<Snapshot>,
    pub traffic_used: i64,
    pub traffic_reset_at: Option<i64>,
    pub rx_seen: i64,
    pub tx_seen: i64,
    pub created_at: i64,
    pub container: bool,
    pub windows: bool,
    pub backups: Vec<Backup>,
    /// Between automatic backups; 0 for none.
    pub backup_days: i64,
    pub backup_at: Option<i64>,
    /// Where its disk is, as far as that is known.
    pub storage: Option<String>,
    pub firewall: FirewallChoice,
    /// May send mail to other servers, whatever the settings say.
    pub allow_smtp: bool,
    pub rescue: bool,
    /// Traffic bought on top for this month.
    pub bonus_gb: i64,
    /// By the hour: whether to go on charging.
    pub auto_renew: bool,
    pub renew_failed_for: Option<i64>,
    /// Since when Proxmox VE does not list it any more.
    pub missing_since: Option<i64>,
    /// When its owner was told that it is about to be deleted.
    pub warned_at: Option<i64>,
    pub disks: Vec<InstanceDisk>,
    /// A month for its further addresses together.
    pub addresses_cents: i64,
    /// Without a term: an hour costs this, and `expires_at` is how far it is paid.
    pub hourly_cents: Option<i64>,
    /// When the balance was last charged for it, by the hour.
    pub charged_at: Option<i64>,
    /// The time until then was paid by an order that was refunded.
    pub free_until: Option<i64>,
    /// What the months of its traffic count from, if not its creation.
    pub traffic_anchor: Option<i64>,
    pub address_changed_at: Option<i64>,
    /// Its address in the private network of its owner.
    pub private_ip: Option<String>,
    pub abuse: Option<Abuse>,
    /// May be as busy as it likes.
    pub abuse_exempt: bool,
    /// To be started on another node if its own one fails.
    pub ha: bool,
    /// What was different in Proxmox VE the last time it was compared.
    pub drift: Vec<Difference>,
    pub checked_at: Option<i64>,
    pub filesystems: Vec<Filesystem>,
}

/// What a machine is too busy with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abuse {
    pub cpu: bool,
    /// What it sends.
    pub traffic: bool,
    pub since: i64,
    /// Held back until an administrator ends it.
    pub slowed: bool,
}

impl Entity for Instance {
    const SELECT: &'static str = "i.id, i.user_id, COALESCE(u.username, i.username),
        i.cluster_id, i.product_id, i.image_id, i.image_name, i.name, i.status, i.note, i.vmid,
        i.node, i.cores, i.memory_mb, i.disk_gb, i.rate_mbps, i.traffic_gb, i.snapshot_limit,
        i.cpu_percent, i.disk_iops, i.disk_mbps, i.backup_limit,
        i.price_cents, i.currency, i.billing_json, i.expires_at, i.held, i.login, i.password,
        i.ssh_keys_json, i.applied_json, i.retry_at, i.running, i.suspended, i.reboot_required,
        i.cpu, i.memory_used, i.uptime_secs, i.seen_at, i.snapshots_json, i.traffic_used,
        i.traffic_reset_at, i.rx_seen, i.tx_seen, i.created_at, i.container, i.windows,
        i.backups_json, i.backup_days, i.backup_at, i.storage, i.firewall_json, i.allow_smtp,
        i.rescue, i.bonus_gb, i.auto_renew, i.renew_failed_for, i.missing_since, i.warned_at,
        i.disks_json,
        (SELECT CAST(COALESCE(SUM(a.price_cents), 0) AS BIGINT) FROM idc.ips a
         WHERE a.instance_id = i.id),
        i.hourly_cents, i.address_changed_at, i.private_ip, i.abuse_json, i.abuse_exempt,
        i.ha, i.drift_json, i.checked_at, i.filesystems_json, i.charged_at, i.free_until,
        i.traffic_anchor
        FROM idc.instances i LEFT JOIN users u ON u.id = i.user_id";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.text()?,
            user_id: c.int()?,
            username: c.text()?,
            cluster_id: c.int()?,
            product_id: c.int()?,
            image_id: c.opt_int()?,
            image_name: c.text()?,
            name: c.text()?,
            status: match c.text()?.as_str() {
                "waiting" => Status::Waiting,
                "creating" => Status::Creating,
                "active" => Status::Active,
                "failed" => Status::Failed,
                "deleting" => Status::Deleting,
                other => return Err(format!("unknown status '{other}'")),
            },
            note: c.text()?,
            vmid: c.opt_int()?,
            node: c.opt_text()?,
            size: Size::read(c)?,
            price_cents: c.int()?,
            currency: c.text()?,
            billing: c.json()?,
            expires_at: c.opt_int()?,
            held: c.flag()?,
            login: c.text()?,
            password: c.opt_text()?,
            ssh_keys: c.json()?,
            applied: c.json()?,
            retry_at: c.opt_int()?,
            running: c.flag()?,
            suspended: c.flag()?,
            reboot_required: c.flag()?,
            cpu: c.opt_float()?,
            memory_used: c.opt_int()?,
            uptime_secs: c.opt_int()?,
            seen_at: c.opt_int()?,
            snapshots: c.json()?,
            traffic_used: c.int()?,
            traffic_reset_at: c.opt_int()?,
            rx_seen: c.int()?,
            tx_seen: c.int()?,
            created_at: c.int()?,
            container: c.flag()?,
            windows: c.flag()?,
            backups: c.json()?,
            backup_days: c.int()?,
            backup_at: c.opt_int()?,
            storage: c.opt_text()?,
            firewall: c.json()?,
            allow_smtp: c.flag()?,
            rescue: c.flag()?,
            bonus_gb: c.int()?,
            auto_renew: c.flag()?,
            renew_failed_for: c.opt_int()?,
            missing_since: c.opt_int()?,
            warned_at: c.opt_int()?,
            disks: c.json()?,
            addresses_cents: c.int()?,
            hourly_cents: c.opt_int()?,
            address_changed_at: c.opt_int()?,
            private_ip: c.opt_text()?,
            abuse: c.json()?,
            abuse_exempt: c.flag()?,
            ha: c.flag()?,
            drift: loose(c)?,
            checked_at: c.opt_int()?,
            filesystems: loose(c)?,
            charged_at: c.opt_int()?,
            free_until: c.opt_int()?,
            traffic_anchor: c.opt_int()?,
        })
    }
}

impl Instance {
    /// What it costs a month with its data disks and addresses, before discounts.
    pub fn monthly(&self) -> i64 {
        self.price_cents + self.extras()
    }

    /// What was bought on top, a month.
    fn extras(&self) -> i64 {
        let disks = self.disks.iter().filter(|d| !d.deleting);
        self.addresses_cents + disks.map(|d| d.price_cents).sum::<i64>()
    }

    /// What an hour costs with all of that, if it is paid by the hour.
    pub fn hour(&self) -> Option<i64> {
        const HOURS: i64 = 30 * 24;
        let extras = (self.extras() + HOURS - 1) / HOURS;
        self.hourly_cents.map(|cents| cents + extras)
    }

    pub fn is_slowed(&self) -> bool {
        self.abuse.as_ref().is_some_and(|a| a.slowed)
    }

    /// The space its data disks take.
    pub fn data_gb(&self) -> i64 {
        self.disks.iter().map(|d| d.gb).sum()
    }

    pub fn expired(&self, now: i64) -> bool {
        self.expires_at.is_some_and(|at| at <= now)
    }

    pub fn traffic_anchor(&self) -> i64 {
        self.traffic_anchor.unwrap_or(self.created_at)
    }

    /// Whether it is over the traffic of this month.
    pub fn out_of_traffic(&self) -> bool {
        self.size
            .traffic_gb
            .is_some_and(|gb| self.traffic_used >= (gb + self.bonus_gb).saturating_mul(1 << 30))
    }

    /// Whether Proxmox VE has not listed it for so long that it must be gone.
    pub fn missing(&self, now: i64) -> bool {
        self.missing_since
            .is_some_and(|at| at + MISSING_AFTER_SECS <= now)
    }
}

#[derive(Debug, Clone)]
pub struct JobRow {
    pub id: i64,
    pub uid: String,
    pub instance_id: String,
    pub kind: String,
    pub action: Option<String>,
    pub state: String,
    pub step: String,
    pub percent: Option<i64>,
    pub error: String,
    pub actor: String,
    pub created_at: i64,
    pub finished_at: Option<i64>,
}

impl Entity for JobRow {
    const SELECT: &'static str =
        "id, uid, instance_id, kind, action_json, state, step, percent, error,
        actor, created_at, finished_at FROM idc.jobs";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            uid: c.text()?,
            instance_id: c.text()?,
            kind: c.text()?,
            action: c.opt_text()?,
            state: c.text()?,
            step: c.text()?,
            percent: c.opt_int()?,
            error: c.text()?,
            actor: c.text()?,
            created_at: c.int()?,
            finished_at: c.opt_int()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Order {
    pub id: i64,
    pub order_no: String,
    pub user_id: i64,
    pub username: String,
    pub kind: String,
    pub product_id: Option<i64>,
    pub instance_id: Option<String>,
    pub title: String,
    pub months: i64,
    pub amount_cents: i64,
    pub currency: String,
    pub provider: String,
    pub provider_trade_no: Option<String>,
    pub status: String,
    pub config: OrderConfig,
    pub checkout_url: Option<String>,
    pub instructions: Option<String>,
    pub created_at: i64,
    pub paid_at: Option<i64>,
    pub coupon_code: Option<String>,
    pub discount_cents: i64,
    /// Why it was paid but not carried out.
    pub problem: String,
    pub refunded_at: Option<i64>,
    pub refunded_to_balance: bool,
}

/// What the buyer chose for a new instance, or what an existing one was like.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OrderConfig {
    pub image_id: i64,
    pub name: String,
    pub ssh_keys: Vec<String>,
    /// Traffic that was bought.
    pub gb: i64,
    /// What the amount of a renewal or an upgrade was worked out from.
    pub basis: Option<Basis>,
    pub disk: Option<DiskOrder>,
    /// An address that was bought.
    pub address: Option<AddressOrder>,
    /// Row of the address that is to be another one.
    pub replace: Option<i64>,
    /// Price of an hour, if it is for an instance without a term.
    pub hourly_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressOrder {
    pub pool_id: i64,
    /// A month.
    pub price_cents: i64,
}

/// A data disk that was bought, or what one becomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskOrder {
    pub id: String,
    /// 0 for a new one.
    pub had_gb: i64,
    pub gb: i64,
    /// A month from now on.
    pub price_cents: i64,
}

/// An instance when it was ordered for. It may have changed by the time the money arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Basis {
    /// A month with its data disks, in cents.
    pub price_cents: i64,
    pub expires_at: i64,
}

impl Entity for Order {
    const SELECT: &'static str = "o.id, o.order_no, o.user_id, COALESCE(u.username, o.username),
        o.kind, o.product_id, o.instance_id, o.title, o.months, o.amount_cents, o.currency,
        o.provider, o.provider_trade_no, o.status, o.config_json, o.checkout_url,
        o.instructions, o.created_at, o.paid_at, o.coupon_code, o.discount_cents, o.problem,
        o.refunded_at, o.refunded_to_balance
        FROM idc.orders o LEFT JOIN users u ON u.id = o.user_id";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            order_no: c.text()?,
            user_id: c.int()?,
            username: c.text()?,
            kind: c.text()?,
            product_id: c.opt_int()?,
            instance_id: c.opt_text()?,
            title: c.text()?,
            months: c.int()?,
            amount_cents: c.int()?,
            currency: c.text()?,
            provider: c.text()?,
            provider_trade_no: c.opt_text()?,
            status: c.text()?,
            config: c.json()?,
            checkout_url: c.opt_text()?,
            instructions: c.opt_text()?,
            created_at: c.int()?,
            paid_at: c.opt_int()?,
            coupon_code: c.opt_text()?,
            discount_cents: c.int()?,
            problem: c.text()?,
            refunded_at: c.opt_int()?,
            refunded_to_balance: c.flag()?,
        })
    }
}

macro_rules! require {
    ($name:ident, $entity:ty, $what:literal) => {
        pub fn $name(tx: &Tx<'_>, id: i64) -> AppResult<$entity> {
            tx.one("WHERE id = ?1", &[id.into()])?
                .ok_or_else(|| AppError::not_found(concat!($what, "不存在")))
        }
    };
}

require!(require_cluster, Cluster, "集群");
require!(require_pool, Pool, "IP 池");
require!(require_image, Image, "镜像");
require!(require_product, Product, "产品");

pub fn require_instance(tx: &Tx<'_>, id: &str) -> AppResult<Instance> {
    tx.one("WHERE i.id = ?1", &[id.into()])?
        .ok_or_else(|| AppError::not_found("云主机不存在"))
}

/// The addresses of an instance: first its own, then those on top.
pub fn addresses_of(tx: &Tx<'_>, instance_id: &str) -> AppResult<Vec<Ip>> {
    tx.list(
        "WHERE instance_id = ?1 ORDER BY extra, id",
        &[instance_id.into()],
    )
}

pub fn open_job(tx: &Tx<'_>, instance_id: &str) -> AppResult<Option<JobRow>> {
    tx.one(
        "WHERE instance_id = ?1 AND state = 'open'",
        &[instance_id.into()],
    )
}
