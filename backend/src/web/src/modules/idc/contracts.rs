use super::entities::{Size, Status};
use crate::modules::subscriptions::terms::PlanBilling;
use serde::{Deserialize, Serialize};
use thorn_idc_protocol::{Inventory, NodeUsage, Point, Snapshot, StorageUsage};

fn yes() -> bool {
    true
}

// ---- Clusters ----

#[derive(Debug, Deserialize)]
pub struct SaveClusterReq {
    pub name: String,
    #[serde(default)]
    pub region: String,
    pub memory_percent: i64,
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
    pub total: i64,
    pub used: i64,
}

#[derive(Debug, Serialize)]
pub struct AddressView {
    pub id: i64,
    pub address: String,
    pub instance_id: Option<String>,
    pub instance_name: Option<String>,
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
}

#[derive(Debug, Serialize)]
pub struct ImageView {
    pub id: i64,
    pub name: String,
    pub template: String,
    pub login: String,
    pub min_disk_gb: i64,
    pub enabled: bool,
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
    pub instances: i64,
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
    pub snapshots: Vec<Snapshot>,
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
}

#[derive(Debug, Deserialize)]
pub struct RenewReq {
    pub months: i64,
    pub payment_provider: String,
    #[serde(default)]
    pub coupon_code: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpgradeReq {
    pub product_id: i64,
    pub payment_provider: String,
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

/// Asks what buying a product or renewing an instance costs with a coupon.
#[derive(Debug, Deserialize)]
pub struct QuoteReq {
    pub code: String,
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
    /// `new`, `renew` or `upgrade`.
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
    /// What the coupon took off.
    pub discount_cents: i64,
}

// ---- Settings ----

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IdcSettings {
    /// Delete an instance so many days after it ended; 0 keeps it for ever.
    pub delete_after_days: i64,
    /// Speed once the traffic of the month is used up.
    pub throttle_mbps: i64,
}

impl Default for IdcSettings {
    fn default() -> Self {
        Self {
            delete_after_days: 0,
            throttle_mbps: 1,
        }
    }
}
