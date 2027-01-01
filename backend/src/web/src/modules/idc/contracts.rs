use super::entities::{
    Abuse, AddressOffer, DiskOffer, FirewallChoice, InstanceDisk, IsoChoice, Nat, Pack,
    PrivateRange, Size, Status,
};
use crate::modules::subscriptions::terms::PlanBilling;
use serde::{Deserialize, Serialize};
use thorn_idc_protocol::{
    Backup, Filesystem, FoundMachine, Inventory, NodeUsage, Part, Point, Snapshot, StorageUsage,
};

fn yes() -> bool {
    true
}

fn hundred() -> i64 {
    100
}

// ---- Clusters ----

#[derive(Debug, Deserialize)]
pub struct SaveClusterReq {
    pub name: String,
    #[serde(default)]
    pub region: String,
    pub memory_percent: i64,
    /// How much of a storage may be promised to instances.
    #[serde(default = "hundred")]
    pub disk_percent: i64,
    pub backup_storage: Option<String>,
    pub rescue_iso: Option<String>,
    #[serde(default)]
    pub isos: Vec<IsoChoice>,
    /// None are offered if absent.
    pub private: Option<PrivateRange>,
    /// First id for new machines; may only go up.
    pub next_vmid: i64,
}

#[derive(Debug, Serialize)]
pub struct ClusterView {
    pub id: i64,
    pub agent_id: String,
    /// Only for those who may change clusters.
    pub token: Option<String>,
    pub name: String,
    pub region: String,
    pub next_vmid: i64,
    pub memory_percent: i64,
    pub disk_percent: i64,
    pub backup_storage: Option<String>,
    pub rescue_iso: Option<String>,
    pub isos: Vec<IsoChoice>,
    pub private: Option<PrivateRange>,
    pub resting: Vec<RestView>,
    pub features: Vec<String>,
    /// The newest release of the agent, if this one is older.
    pub update: Option<String>,
    pub upgrade: Option<UpgradeState>,
    pub online: bool,
    pub agent_version: Option<String>,
    pub pve_version: Option<String>,
    pub firewall_enabled: Option<bool>,
    pub last_seen_at: Option<i64>,
    pub nodes: Vec<NodeUsage>,
    pub storages: Vec<StorageUsage>,
    pub inventory: Inventory,
    pub instances: i64,
}

/// Whether a node takes new machines, and whether those on it are to leave.
#[derive(Debug, Deserialize)]
pub struct RestReq {
    pub resting: bool,
    #[serde(default)]
    pub emptying: bool,
}

/// A node under maintenance.
#[derive(Debug, Serialize)]
pub struct RestView {
    pub node: String,
    pub emptying: bool,
    /// Instances still on it.
    pub left: i64,
    pub stuck: Vec<StuckView>,
}

/// An instance that could not move to another node.
#[derive(Debug, Serialize)]
pub struct StuckView {
    pub id: String,
    pub name: String,
    pub why: String,
}

/// An agent that is being replaced by a newer one.
#[derive(Debug, Clone, Serialize)]
pub struct UpgradeState {
    pub version: String,
    /// It should have been back long ago.
    pub stuck: bool,
}

/// Work for a cluster that belongs to no instance.
#[derive(Debug, Serialize)]
pub struct ChoreView {
    pub id: i64,
    pub kind: String,
    /// What it is about.
    pub title: String,
    /// `open`, `succeeded` or `failed`.
    pub state: String,
    pub step: String,
    pub percent: Option<i64>,
    /// Why it failed, or what needs a look.
    pub error: String,
    pub actor: String,
    pub created_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct BuildTemplateReq {
    /// One of those the agent can make.
    pub system: String,
    pub storage: String,
}

/// What is in Proxmox VE and not in the panel.
#[derive(Debug, Serialize)]
pub struct FoundView {
    pub machines: Vec<FoundMachineView>,
    pub backups: Vec<LeftBackups>,
    /// Storages that did not answer.
    pub unseen: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct FoundMachineView {
    #[serde(flatten)]
    pub machine: FoundMachine,
    /// Its addresses, as the pools of the cluster know them.
    pub known_addresses: Vec<FoundAddress>,
}

#[derive(Debug, Serialize)]
pub struct FoundAddress {
    pub address: String,
    /// Absent if it is in no pool.
    pub id: Option<i64>,
    pub free: bool,
}

/// Backups of an instance that is gone.
#[derive(Debug, Serialize)]
pub struct LeftBackups {
    pub instance: String,
    pub vmid: u32,
    pub count: i64,
    pub bytes: u64,
    pub latest: i64,
}

/// A machine that becomes an instance. It stays as big as it is.
#[derive(Debug, Deserialize)]
pub struct AdoptReq {
    pub vmid: u32,
    pub username: String,
    /// What it costs, and all else the machine does not tell.
    pub product_id: i64,
    /// For when it is installed anew.
    pub image_id: Option<i64>,
    /// Only counts without an image.
    #[serde(default)]
    pub windows: bool,
    /// As in Proxmox VE if empty.
    #[serde(default)]
    pub name: String,
    /// The first of each family becomes its own, the others are on top.
    pub address_ids: Vec<i64>,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ClearBackupsReq {
    pub instance: String,
    pub vmid: u32,
}

/// Something about a machine that is not as the panel set it up.
#[derive(Debug, Serialize)]
pub struct DriftView {
    pub part: Part,
    pub wanted: String,
    pub found: String,
    /// Whether the panel can change it back.
    pub repairable: bool,
}

// ---- Addresses ----

#[derive(Debug, Deserialize)]
pub struct SavePoolReq {
    pub cluster_id: i64,
    pub name: String,
    pub bridge: String,
    pub vlan: Option<i64>,
    /// The network with its size, such as `192.0.2.0/24`.
    pub network: String,
    #[serde(default)]
    pub gateway: String,
    #[serde(default)]
    pub nameservers: Vec<String>,
    pub nat: Option<Nat>,
    /// For a new pool: the addresses to hand out, as [`AddAddressesReq`] takes them.
    #[serde(default)]
    pub addresses: String,
}

#[derive(Debug, Deserialize)]
pub struct AddAddressesReq {
    /// Single addresses and ranges (`192.0.2.10-192.0.2.50`), separated by lines, spaces or
    /// commas.
    pub addresses: String,
}

#[derive(Debug, Serialize)]
pub struct PoolView {
    pub id: i64,
    pub cluster_id: i64,
    pub name: String,
    pub family: i64,
    pub bridge: String,
    pub vlan: Option<i64>,
    /// As far as the gateway or an address tells it.
    pub network: Option<String>,
    pub gateway: Option<String>,
    pub nameservers: Vec<String>,
    pub nat: Option<Nat>,
    pub total: i64,
    pub used: i64,
}

#[derive(Debug, Serialize)]
pub struct AddressView {
    pub id: i64,
    pub address: String,
    pub instance_id: Option<String>,
    pub instance_name: Option<String>,
    pub nat_port: Option<i64>,
    /// Free, but not handed out again before this.
    pub rests_until: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct NatScriptView {
    pub script: String,
}

#[derive(Debug, Deserialize)]
pub struct AddInstanceAddressReq {
    pub pool_id: i64,
    /// The next free one if absent.
    pub address_id: Option<i64>,
    /// A month, from the next renewal on.
    #[serde(default)]
    pub price_cents: i64,
}

#[derive(Debug, Deserialize)]
pub struct ReplaceAddressReq {
    pub address_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct RdnsReq {
    /// Empty takes the name away.
    #[serde(default)]
    pub name: String,
}

// ---- Images ----

#[derive(Debug, Deserialize)]
pub struct SaveImageReq {
    pub name: String,
    pub template: String,
    pub login: String,
    #[serde(default)]
    pub min_disk_gb: i64,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub container: bool,
    #[serde(default)]
    pub windows: bool,
}

#[derive(Debug, Serialize)]
pub struct ImageView {
    pub id: i64,
    pub name: String,
    pub template: String,
    pub login: String,
    pub min_disk_gb: i64,
    pub enabled: bool,
    pub container: bool,
    pub windows: bool,
}

#[derive(Debug, Deserialize)]
pub struct OrderReq {
    /// All of them, in their new order.
    pub ids: Vec<i64>,
}

// ---- Products ----

#[derive(Debug, Deserialize)]
pub struct SaveProductReq {
    pub cluster_id: i64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub nodes: Vec<String>,
    pub storage: Option<String>,
    pub ipv4_pool_id: Option<i64>,
    pub ipv6_pool_id: Option<i64>,
    #[serde(flatten)]
    pub size: Size,
    pub price_cents: i64,
    pub currency: String,
    pub billing: PlanBilling,
    pub stock: Option<i64>,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub container: bool,
    #[serde(default)]
    pub packs: Vec<Pack>,
    /// None on sale if absent.
    pub disks: Option<DiskOffer>,
    pub addresses: Option<AddressOffer>,
    /// Only by the month if absent.
    pub hourly_cents: Option<i64>,
    #[serde(default)]
    pub ha: bool,
}

#[derive(Debug, Serialize)]
pub struct ProductView {
    pub id: i64,
    pub cluster_id: i64,
    pub name: String,
    pub description: String,
    pub nodes: Vec<String>,
    pub storage: Option<String>,
    pub ipv4_pool_id: Option<i64>,
    pub ipv6_pool_id: Option<i64>,
    #[serde(flatten)]
    pub size: Size,
    pub price_cents: i64,
    pub currency: String,
    pub billing: PlanBilling,
    pub stock: Option<i64>,
    pub enabled: bool,
    pub container: bool,
    pub packs: Vec<Pack>,
    pub disks: Option<DiskOffer>,
    pub addresses: Option<AddressOffer>,
    pub hourly_cents: Option<i64>,
    pub ha: bool,
    pub instances: i64,
    /// On sale, but none can be built right now.
    pub full: bool,
}

/// What buyers see.
#[derive(Debug, Serialize)]
pub struct StoreView {
    pub products: Vec<StoreProduct>,
    pub images: Vec<StoreImage>,
}

#[derive(Debug, Serialize)]
pub struct StoreProduct {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub region: String,
    #[serde(flatten)]
    pub size: Size,
    pub ipv4: bool,
    pub ipv6: bool,
    pub container: bool,
    /// Ports of a shared IPv4 address instead of one of its own.
    pub nat_ports: Option<i64>,
    pub price_cents: i64,
    pub currency: String,
    pub billing: PlanBilling,
    /// Data disks that can be added later.
    pub disks: Option<DiskOffer>,
    /// Addresses that can be added later.
    pub addresses: Option<AddressOffer>,
    /// Also to be had by the hour, paid from the balance.
    pub hourly_cents: Option<i64>,
    /// Started on another node if its own one fails.
    pub ha: bool,
    pub sold_out: bool,
    /// Those that run on its cluster and fit on its disk.
    pub image_ids: Vec<i64>,
}

/// What anybody sees of the store on the home page.
#[derive(Debug, Serialize)]
pub struct PublicStoreView {
    pub products: Vec<PublicProduct>,
    /// Names of the systems there are.
    pub images: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PublicProduct {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub region: String,
    #[serde(flatten)]
    pub size: Size,
    pub ipv4: bool,
    pub ipv6: bool,
    pub container: bool,
    pub nat_ports: Option<i64>,
    pub price_cents: i64,
    pub currency: String,
    pub billing: PlanBilling,
    pub hourly_cents: Option<i64>,
    pub ha: bool,
    pub sold_out: bool,
}

impl From<StoreProduct> for PublicProduct {
    fn from(p: StoreProduct) -> Self {
        Self {
            id: p.id,
            name: p.name,
            description: p.description,
            region: p.region,
            size: p.size,
            ipv4: p.ipv4,
            ipv6: p.ipv6,
            container: p.container,
            nat_ports: p.nat_ports,
            price_cents: p.price_cents,
            currency: p.currency,
            billing: p.billing,
            hourly_cents: p.hourly_cents,
            ha: p.ha,
            sold_out: p.sold_out,
        }
    }
}

impl From<StoreView> for PublicStoreView {
    fn from(store: StoreView) -> Self {
        Self {
            products: store.products.into_iter().map(Into::into).collect(),
            images: store.images.into_iter().map(|i| i.name).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct StoreImage {
    pub id: i64,
    pub name: String,
    pub min_disk_gb: i64,
    pub container: bool,
    pub windows: bool,
}

// ---- Instances ----

/// For an administrator who gives an instance to a user.
#[derive(Debug, Deserialize)]
pub struct CreateInstanceReq {
    pub username: String,
    pub product_id: i64,
    pub image_id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ssh_keys: Vec<String>,
    /// Without an end if absent.
    pub expires_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateInstanceReq {
    #[serde(flatten)]
    pub size: Size,
    pub price_cents: i64,
    pub expires_at: Option<i64>,
    /// Kept off, whatever is paid.
    pub held: bool,
    /// May send mail to other servers.
    #[serde(default)]
    pub allow_smtp: bool,
    /// Nobody minds how busy it is.
    #[serde(default)]
    pub abuse_exempt: bool,
    /// For one that is paid by the hour; as it was if absent. Its end is not set by hand.
    pub hourly_cents: Option<i64>,
    /// As it was if absent.
    pub ha: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct TransferReq {
    pub username: String,
}

#[derive(Debug, Deserialize)]
pub struct SlowReq {
    pub slowed: bool,
}

#[derive(Debug, Deserialize)]
pub struct PrivateReq {
    pub on: bool,
}

/// What an owner settles about an instance.
#[derive(Debug, Deserialize)]
pub struct InstanceOptionsReq {
    /// Pays the next term from the balance, or goes on charging by the hour.
    pub auto_renew: bool,
    /// Between automatic backups: 0 (none), 1 or 7.
    pub backup_days: i64,
}

#[derive(Debug, Deserialize)]
pub struct MigrateReq {
    pub node: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InstanceAction {
    Start,
    Shutdown,
    Stop,
    Reboot,
    Reset,
    Reinstall {
        image_id: i64,
        /// Made up by the panel if empty.
        #[serde(default)]
        password: String,
        #[serde(default)]
        ssh_keys: Vec<String>,
    },
    SetPassword {
        password: String,
    },
    CreateSnapshot {
        name: String,
    },
    RollbackSnapshot {
        name: String,
    },
    DeleteSnapshot {
        name: String,
    },
    CreateBackup,
    RestoreBackup {
        id: String,
    },
    DeleteBackup {
        id: String,
    },
    /// From the disc for that, or one of those customers may choose.
    StartRescue {
        #[serde(default)]
        iso: Option<String>,
    },
    EndRescue,
    Rename {
        name: String,
    },
}

#[derive(Debug, Serialize)]
pub struct InstanceView {
    pub id: String,
    pub name: String,
    pub status: Status,
    pub region: String,
    pub product_name: String,
    pub image_id: Option<i64>,
    pub image_name: String,
    pub ips: Vec<String>,
    pub addresses: Vec<InstanceAddress>,
    pub container: bool,
    pub windows: bool,
    /// Which of `firewall`, `backups`, `rescue`, `private` and `rdns` there are for it.
    pub can: Vec<&'static str>,
    #[serde(flatten)]
    pub size: Size,
    /// A month, without data disks.
    pub price_cents: i64,
    /// A month with them and further addresses: what renewals are worked out from.
    pub monthly_cents: i64,
    /// An hour with all of that, if it is paid by the hour; `expires_at` is then how far.
    pub hourly_cents: Option<i64>,
    pub currency: String,
    pub billing: PlanBilling,
    pub expires_at: Option<i64>,
    /// Off because it ended or an administrator said so.
    pub suspended: bool,
    pub held: bool,
    pub running: bool,
    pub reboot_required: bool,
    pub cpu: Option<f64>,
    pub memory_used: Option<i64>,
    pub uptime_secs: Option<i64>,
    pub traffic_used: i64,
    pub traffic_reset_at: Option<i64>,
    /// Slowed down until then.
    pub throttled: bool,
    /// Bought on top for this month.
    pub bonus_gb: i64,
    pub packs: Vec<Pack>,
    pub disks: Vec<InstanceDisk>,
    /// How full its disks are, if its system says so.
    pub filesystems: Vec<Filesystem>,
    /// What can be added to them, if anything.
    pub disk_offer: Option<DiskOffer>,
    pub address_offer: Option<AddressOffer>,
    /// Discs it can start from.
    pub isos: Vec<IsoChoice>,
    pub private_ip: Option<String>,
    /// Too busy for too long, and held back.
    pub slowed: bool,
    pub snapshots: Vec<Snapshot>,
    pub backups: Vec<Backup>,
    pub backup_days: i64,
    pub backup_at: Option<i64>,
    pub firewall: FirewallChoice,
    pub rescue: bool,
    pub auto_renew: bool,
    pub login: String,
    /// As long as it is the one the panel made up.
    pub password: Option<String>,
    /// The latest work on it.
    pub job: Option<JobView>,
    pub created_at: i64,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub admin: Option<InstanceInternals>,
}

/// What only administrators see.
#[derive(Debug, Serialize)]
pub struct InstanceInternals {
    pub user_id: i64,
    pub username: String,
    pub cluster_id: i64,
    pub cluster_name: String,
    pub cluster_online: bool,
    pub product_id: i64,
    pub vmid: Option<i64>,
    pub node: Option<String>,
    pub note: String,
    pub seen_at: Option<i64>,
    pub allow_smtp: bool,
    pub abuse: Option<Abuse>,
    pub abuse_exempt: bool,
    /// Proxmox VE does not have it any more.
    pub missing: bool,
    /// What is different in Proxmox VE, and when it was last compared.
    pub drift: Vec<DriftView>,
    pub checked_at: Option<i64>,
    pub can_compare: bool,
    pub ha: bool,
    /// Whether it could be started on another node.
    pub can_ha: bool,
}

#[derive(Debug, Serialize)]
pub struct InstanceAddress {
    pub id: i64,
    pub address: String,
    pub extra: bool,
    /// A month.
    pub price_cents: i64,
    pub rdns: Option<String>,
    /// How it is reached from outside, if it shares a public address.
    pub nat: Option<NatPorts>,
}

/// The first port leads to SSH, the second to Remote Desktop, the others to the same port of
/// the machine.
#[derive(Debug, Serialize)]
pub struct NatPorts {
    pub ip: String,
    pub first: i64,
    pub last: i64,
}

#[derive(Debug, Serialize)]
pub struct JobView {
    pub id: i64,
    pub kind: String,
    /// `open`, `succeeded` or `failed`.
    pub state: String,
    pub step: String,
    /// How far it is, if Proxmox VE says so.
    pub percent: Option<i64>,
    /// Whoever asks may call it off now.
    pub can_cancel: bool,
    /// It was called off, which counts as failed.
    pub cancelled: bool,
    /// In the words of Proxmox VE; for administrators.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Empty when the panel did it by itself.
    pub actor: String,
    pub created_at: i64,
    pub finished_at: Option<i64>,
}

/// How busy a machine was, oldest first.
#[derive(Debug, Serialize)]
pub struct MetricsView {
    pub points: Vec<Point>,
}

/// Where to connect to for the screen of a machine; works once and only for a moment.
#[derive(Debug, Serialize)]
pub struct ConsoleView {
    pub path: String,
    /// Of the VNC connection.
    pub password: String,
}

// ---- Orders ----

#[derive(Debug, Deserialize)]
pub struct BuyReq {
    pub product_id: i64,
    pub image_id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ssh_keys: Vec<String>,
    /// Nothing but 0 if `hourly`.
    pub months: i64,
    /// Without a term, paid from the balance as long as it is there.
    #[serde(default)]
    pub hourly: bool,
    pub payment_provider: String,
    #[serde(default)]
    pub coupon_code: Option<String>,
    /// A gift card in the buyer's account, instead of a code.
    #[serde(default)]
    pub card_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct RenewReq {
    pub months: i64,
    pub payment_provider: String,
    #[serde(default)]
    pub coupon_code: Option<String>,
    /// A gift card in the buyer's account, instead of a code.
    #[serde(default)]
    pub card_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpgradeReq {
    pub product_id: i64,
    pub payment_provider: String,
}

#[derive(Debug, Deserialize)]
pub struct BuyTrafficReq {
    pub gb: i64,
    pub payment_provider: String,
}

/// A data disk to buy, or one that is there and how big it should be.
#[derive(Debug, Clone, Deserialize)]
pub struct DiskChoice {
    /// A new one if absent.
    pub disk: Option<String>,
    pub gb: i64,
}

#[derive(Debug, Deserialize)]
pub struct BuyDiskReq {
    #[serde(flatten)]
    pub choice: DiskChoice,
    pub payment_provider: String,
}

/// For a further address.
#[derive(Debug, Deserialize)]
pub struct BuyAddressReq {
    pub payment_provider: String,
}

#[derive(Debug, Serialize)]
pub struct AddOnQuoteView {
    /// Now, for the time that is left.
    pub amount_cents: i64,
    /// The disk or address a month.
    pub price_cents: i64,
    /// The machine with everything a month.
    pub monthly_cents: i64,
}

/// For an administrator; nothing is charged for the time that is paid already.
#[derive(Debug, Deserialize)]
pub struct SetDiskReq {
    /// A new one if absent.
    pub disk: Option<String>,
    pub gb: i64,
    pub price_cents: i64,
}

#[derive(Debug, Deserialize)]
pub struct RefundReq {
    /// Credit it to the buyer; otherwise it was paid back elsewhere.
    pub to_balance: bool,
}

/// A bigger product an instance can become.
#[derive(Debug, Serialize)]
pub struct UpgradeView {
    pub product_id: i64,
    pub name: String,
    #[serde(flatten)]
    pub size: Size,
    /// A month from the next renewal on.
    pub price_cents: i64,
    /// An hour, for one that is paid so.
    pub hourly_cents: Option<i64>,
    /// Now, for the time that is left.
    pub amount_cents: i64,
}

/// Asks what buying a product or renewing an instance costs with a gift card: by
/// its code, or one in the account.
#[derive(Debug, Deserialize)]
pub struct QuoteReq {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub card_id: Option<i64>,
    pub months: i64,
    pub product_id: Option<i64>,
    pub instance_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ConfirmReq {
    pub provider_trade_no: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OrderView {
    pub id: i64,
    pub order_no: String,
    pub user_id: i64,
    pub username: String,
    /// `new`, `renew`, `upgrade`, `traffic`, `disk`, `address` or `replace_address`.
    pub kind: String,
    pub instance_id: Option<String>,
    pub title: String,
    pub months: i64,
    pub amount_cents: i64,
    pub currency: String,
    pub payment_provider: String,
    pub provider_trade_no: Option<String>,
    pub status: String,
    pub checkout_url: Option<String>,
    pub payment_instructions: Option<String>,
    pub created_at: i64,
    pub paid_at: Option<i64>,
    pub coupon_code: Option<String>,
    /// What the gift card took off.
    pub discount_cents: i64,
    /// Why it was paid but not carried out.
    pub problem: String,
    pub refunded_at: Option<i64>,
    pub refunded_to_balance: bool,
}

// ---- Settings ----

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IdcSettings {
    /// Delete an instance so many days after it ended; 0 keeps it for ever.
    pub delete_after_days: i64,
    /// Speed once the traffic of the month is used up.
    pub throttle_mbps: i64,
    /// Cancel an order that is not paid so many hours later; 0 never does.
    pub cancel_after_hours: i64,
    /// How long an address rests before somebody else gets it.
    pub ip_rest_hours: i64,
    /// Machines cannot send mail to other servers, unless one is exempt.
    pub block_smtp: bool,
    /// How long a machine has to be busy on average before it counts as too much.
    pub abuse_minutes: i64,
    /// Share of its cores; 0 does not look at it.
    pub abuse_cpu_percent: i64,
    /// What it sends; 0 does not look at it.
    pub abuse_mbps: i64,
    /// Slow it down right away: to `throttle_mbps`, and to this share of its cores.
    pub abuse_slow: bool,
    pub abuse_slow_cpu_percent: i64,
}

// ---- Keys for programs ----

#[derive(Debug, Deserialize)]
pub struct NewKeyReq {
    pub name: String,
    #[serde(default)]
    pub read_only: bool,
    /// That it is the owner of the account who asks.
    #[serde(default)]
    pub proof: String,
}

#[derive(Debug, Serialize)]
pub struct NewKeyView {
    pub key: String,
}

#[derive(Debug, Serialize)]
pub struct KeyView {
    pub id: i64,
    pub name: String,
    /// How it begins.
    pub hint: String,
    pub read_only: bool,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
    #[serde(skip)]
    pub password_mark: String,
}

/// What a program may do to a machine.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpenAction {
    Start,
    Shutdown,
    Stop,
    Reboot,
    Reset,
}

/// A machine as programs see it. They rely on these names, so they stay.
#[derive(Debug, Serialize)]
pub struct OpenServer {
    pub id: String,
    pub name: String,
    pub status: Status,
    pub running: bool,
    pub suspended: bool,
    /// Something is being done to it; further actions are refused meanwhile.
    pub busy: bool,
    pub region: String,
    pub product: String,
    pub image: String,
    pub cores: i64,
    pub memory_mb: i64,
    pub disk_gb: i64,
    pub ips: Vec<String>,
    pub private_ip: Option<String>,
    pub traffic_used_bytes: i64,
    pub traffic_limit_gb: Option<i64>,
    pub traffic_reset_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub created_at: i64,
}

/// Where the names of addresses are kept; off without an address.
#[derive(Debug, Serialize)]
pub struct RdnsSettingsView {
    pub url: String,
    pub key_set: bool,
}

#[derive(Debug, Deserialize)]
pub struct SaveRdnsReq {
    pub url: String,
    /// The one that is stored if empty.
    #[serde(default)]
    pub key: String,
}

impl Default for IdcSettings {
    fn default() -> Self {
        Self {
            delete_after_days: 0,
            throttle_mbps: 1,
            cancel_after_hours: 24,
            ip_rest_hours: 24,
            block_smtp: true,
            abuse_minutes: 60,
            abuse_cpu_percent: 0,
            abuse_mbps: 0,
            abuse_slow: false,
            abuse_slow_cpu_percent: 20,
        }
    }
}
