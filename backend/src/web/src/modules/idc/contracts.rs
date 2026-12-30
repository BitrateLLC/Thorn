use super::entities::{FirewallChoice, Nat, Pack, Size, Status};
use crate::modules::subscriptions::terms::PlanBilling;
use serde::{Deserialize, Serialize};
use thorn_idc_protocol::{Backup, Inventory, NodeUsage, Point, Snapshot, StorageUsage};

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

/// An agent that is being replaced by a newer one.
#[derive(Debug, Clone, Serialize)]
pub struct UpgradeState {
    pub version: String,
    /// It should have been back long ago.
    pub stuck: bool,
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
    pub sold_out: bool,
    /// Those that run on its cluster and fit on its disk.
    pub image_ids: Vec<i64>,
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
}

/// What an owner settles about an instance.
#[derive(Debug, Deserialize)]
pub struct InstanceOptionsReq {
    /// Pays the next term from the balance.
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
    StartRescue,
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
    /// Which of `firewall`, `backups`, `rescue` and `rdns` there are for it.
    pub can: Vec<&'static str>,
    #[serde(flatten)]
    pub size: Size,
    pub price_cents: i64,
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
    /// Proxmox VE does not have it any more.
    pub missing: bool,
}

#[derive(Debug, Serialize)]
pub struct InstanceAddress {
    pub id: i64,
    pub address: String,
    pub extra: bool,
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
    pub months: i64,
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
    /// `new`, `renew`, `upgrade` or `traffic`.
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
        }
    }
}
