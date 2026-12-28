use crate::modules::subscriptions::terms::{PlanBilling, TrafficReset};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct EndpointHopView {
    pub node_id: i64,
    pub machine_id: String,
    pub machine_name: String,
    pub machine_region: Option<String>,
    pub node_name: String,
    pub protocol: String,
    pub port: u16,
    pub enabled: bool,
    pub online: bool,
}

/// The panel-managed listener on the entry machine of a `forward` route.
#[derive(Debug, Clone, Serialize)]
pub struct EndpointRelayView {
    pub node_id: i64,
    pub machine_id: String,
    pub machine_name: String,
    pub machine_region: Option<String>,
    pub port: u16,
    /// Where it forwards to (`landing-host:port`).
    pub target: String,
    pub udp: bool,
    /// Whether clients' addresses actually reach the landing (asked for and possible).
    pub proxy_protocol: bool,
    pub enabled: bool,
    pub online: bool,
    pub runtime_status: String,
    pub runtime_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubEndpointView {
    pub id: i64,
    pub name: String,
    pub mode: String,
    pub node_id: Option<i64>,
    pub chain_node_ids: Vec<i64>,
    pub hops: Vec<EndpointHopView>,
    pub relay: Option<EndpointRelayView>,
    pub relay_proxy_protocol: bool,
    /// Entered through a forwarder the panel does not run (address in the host/port override).
    pub relay_external: bool,
    pub relay_trusted_ips: Vec<String>,
    pub host_override: Option<String>,
    pub port_override: Option<u16>,
    pub sni_override: Option<String>,
    pub fingerprint: Option<String>,
    pub skip_cert_verify: bool,
    pub rate_multiplier: f64,
    pub sort_order: i64,
    pub enabled: bool,
    pub client_overrides: Value,
    pub remark: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct UpsertEndpointReq {
    pub name: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub node_id: Option<i64>,
    #[serde(default)]
    pub chain_node_ids: Vec<i64>,
    /// `forward` routes: the entry machine that forwards to the landing node.
    #[serde(default)]
    pub relay_machine_id: Option<String>,
    /// `forward` routes: the entry port; chosen automatically when empty.
    #[serde(default)]
    pub relay_port: Option<u16>,
    /// `forward` routes: pass client addresses to the landing (PROXY protocol v2).
    #[serde(default = "default_true")]
    pub relay_proxy_protocol: bool,
    /// `forward` routes: entered through a forwarder the panel does not run, such as a
    /// third-party relay; `host_override` / `port_override` are its address.
    #[serde(default)]
    pub relay_external: bool,
    /// External entries: the forwarder's source addresses, trusted to send PROXY headers.
    #[serde(default)]
    pub relay_trusted_ips: Vec<String>,
    /// Plans that should offer this route. `None` leaves plan membership untouched; `Some`
    /// makes it exactly this set (needs `plans:update`).
    #[serde(default)]
    pub plan_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub host_override: Option<String>,
    #[serde(default)]
    pub port_override: Option<u16>,
    #[serde(default)]
    pub sni_override: Option<String>,
    #[serde(default)]
    pub fingerprint: Option<String>,
    #[serde(default)]
    pub skip_cert_verify: bool,
    #[serde(default = "default_rate")]
    pub rate_multiplier: f64,
    /// Left out: a new route goes last, an existing one keeps its place.
    #[serde(default)]
    pub sort_order: Option<i64>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_obj")]
    pub client_overrides: Value,
    #[serde(default)]
    pub remark: String,
}

#[derive(Debug, Deserialize)]
pub struct ReorderEndpointsReq {
    /// Every route's id, in the new order
    pub ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubPlanView {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub price_cents: i64,
    pub currency: String,
    pub duration_days: i64,
    pub traffic_limit_bytes: Option<u64>,
    pub speed_limit_bps: Option<u64>,
    pub device_limit: Option<u32>,
    pub endpoint_ids: Vec<i64>,
    pub endpoint_count: usize,
    pub visible: bool,
    pub enabled: bool,
    pub sort_order: i64,
    pub billing: PlanBilling,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A plan as the public home page shows it: what a visitor needs to choose, no internals.
#[derive(Debug, Clone, Serialize)]
pub struct PublicPlanView {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub price_cents: i64,
    pub currency: String,
    pub duration_days: i64,
    pub traffic_limit_bytes: Option<u64>,
    pub speed_limit_bps: Option<u64>,
    pub device_limit: Option<u32>,
    pub endpoint_count: usize,
    pub billing: PlanBilling,
}

/// A region the lines on sale exit from.
#[derive(Debug, Clone, Serialize)]
pub struct PublicRegionView {
    pub code: String,
    pub line_count: usize,
}

impl From<SubPlanView> for PublicPlanView {
    fn from(p: SubPlanView) -> Self {
        Self {
            id: p.id,
            name: p.name,
            description: p.description,
            price_cents: p.price_cents,
            currency: p.currency,
            duration_days: p.duration_days,
            traffic_limit_bytes: p.traffic_limit_bytes,
            speed_limit_bps: p.speed_limit_bps,
            device_limit: p.device_limit,
            endpoint_count: p.endpoint_count,
            billing: p.billing,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct UpsertPlanReq {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub price_cents: i64,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default = "default_duration")]
    pub duration_days: i64,
    #[serde(default)]
    pub traffic_limit_bytes: Option<u64>,
    #[serde(default)]
    pub speed_limit_bps: Option<u64>,
    #[serde(default)]
    pub device_limit: Option<u32>,
    #[serde(default)]
    pub endpoint_ids: Vec<i64>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub billing: PlanBilling,
}

#[derive(Debug, Clone, Serialize)]
pub struct UserSubscriptionView {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub plan_id: Option<i64>,
    pub plan_name: Option<String>,
    pub status: String,
    pub effective_active: bool,
    pub sub_token: String,
    pub proxy_uuid: String,
    pub traffic_limit_bytes: Option<u64>,
    pub used_up: u64,
    pub used_down: u64,
    /// What applies: the user's own limit or else the plan's; `None` = no limit.
    pub speed_limit_bps: Option<u64>,
    pub device_limit: Option<u32>,
    /// Set for this user alone: `None` follows the plan, 0 = no limit.
    pub own_speed_limit_bps: Option<u64>,
    pub own_device_limit: Option<u32>,
    pub started_at: i64,
    pub expires_at: Option<i64>,
    pub reset: TrafficReset,
    pub next_reset_at: Option<i64>,
    pub endpoint_count: usize,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct GrantSubscriptionReq {
    pub user_id: i64,
    pub plan_id: i64,
    /// Optional custom duration in days, instead of the plan's own.
    #[serde(default)]
    pub duration_days: Option<i64>,
    /// Months to grant of a plan sold by the month; defaults to 1.
    #[serde(default)]
    pub months: Option<i64>,
    /// Optional traffic override in bytes; defaults to plan.traffic_limit_bytes.
    #[serde(default)]
    pub traffic_limit_bytes: Option<u64>,
    /// Reset used_up/used_down to 0 when granting/renewing.
    #[serde(default)]
    pub reset_usage: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSubscriptionReq {
    #[serde(default)]
    pub plan_id: Option<i64>,
    pub status: String,
    #[serde(default)]
    pub traffic_limit_bytes: Option<u64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub reset_usage: bool,
}

#[derive(Debug, Deserialize)]
pub struct ExtendSubscriptionsReq {
    pub user_ids: Vec<i64>,
    pub days: i64,
}

#[derive(Debug, Deserialize)]
pub struct ResetTrafficReq {
    pub user_ids: Vec<i64>,
}

/// A limit that is left out stays as it is, null follows the plan again, 0 is no limit.
#[derive(Debug, Deserialize)]
pub struct SetLimitsReq {
    pub user_ids: Vec<i64>,
    #[serde(default, deserialize_with = "given")]
    pub speed_limit_bps: Option<Option<u64>>,
    #[serde(default, deserialize_with = "given")]
    pub device_limit: Option<Option<u32>>,
}

/// Tells null (`Some(None)`) from a field that is not there (`None`).
fn given<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Serialize)]
pub struct SubOrderView {
    pub id: i64,
    pub order_no: String,
    /// `None` when the account was deleted.
    pub user_id: Option<i64>,
    pub username: String,
    pub plan_id: i64,
    pub plan_name: String,
    pub amount_cents: i64,
    pub currency: String,
    pub payment_provider: String,
    pub provider_trade_no: Option<String>,
    pub status: String,
    pub paid_at: Option<i64>,
    pub payment_instructions: Option<String>,
    pub checkout_url: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    /// Coupon used for this order, and how much it took off `amount_cents`'s list price.
    pub coupon_code: Option<String>,
    pub discount_cents: i64,
    /// Months bought; 0 for a plan sold for a fixed term.
    pub months: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateOrderReq {
    pub plan_id: i64,
    /// Months to buy of a plan sold by the month.
    #[serde(default)]
    pub months: Option<i64>,
    #[serde(default = "default_provider")]
    pub payment_provider: String,
    #[serde(default)]
    pub coupon_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CouponView {
    pub id: i64,
    pub code: String,
    pub name: String,
    /// `percent` (value = percentage off) or `amount` (value = cents off)
    pub kind: String,
    pub value: i64,
    /// An `amount` coupon takes `value` off every month instead of once per order.
    pub per_month: bool,
    /// Only the first this many months of an order are discounted; `None` means all.
    pub max_months: Option<i64>,
    /// `plans` or `servers`: which of the two shops takes it.
    pub scope: String,
    /// Empty means every plan.
    pub plan_ids: Vec<i64>,
    /// Products of virtual machines; empty means every one.
    pub product_ids: Vec<i64>,
    pub max_uses: Option<i64>,
    pub per_user_limit: Option<i64>,
    pub starts_at: Option<i64>,
    pub expires_at: Option<i64>,
    /// May be combined with a plan's discount for longer terms.
    pub stackable: bool,
    pub enabled: bool,
    /// Pending and paid orders that used it.
    pub used: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct SaveCouponReq {
    pub code: String,
    #[serde(default)]
    pub name: String,
    pub kind: String,
    pub value: i64,
    #[serde(default)]
    pub per_month: bool,
    #[serde(default)]
    pub max_months: Option<i64>,
    #[serde(default = "default_scope")]
    pub scope: String,
    #[serde(default)]
    pub plan_ids: Vec<i64>,
    #[serde(default)]
    pub product_ids: Vec<i64>,
    #[serde(default)]
    pub max_uses: Option<i64>,
    #[serde(default)]
    pub per_user_limit: Option<i64>,
    #[serde(default)]
    pub starts_at: Option<i64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub stackable: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_scope() -> String {
    "plans".into()
}

#[derive(Debug, Deserialize)]
pub struct QuoteCouponReq {
    pub code: String,
    pub plan_id: i64,
    #[serde(default)]
    pub months: Option<i64>,
}

/// What an order costs with a coupon.
#[derive(Debug, Clone, Serialize)]
pub struct CouponQuoteView {
    pub code: String,
    pub original_cents: i64,
    pub discount_cents: i64,
    pub amount_cents: i64,
    /// Set when only the first this many months of the order are discounted.
    pub only_months: Option<i64>,
    /// The chosen term already has a discount this coupon does not combine with, so it
    /// takes nothing off and an order cannot use it.
    pub blocked_by_term: bool,
}

#[derive(Debug, Deserialize)]
pub struct ConfirmOrderReq {
    #[serde(default)]
    pub provider_trade_no: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaymentProviderInfo {
    pub code: String,
    /// The gateway behind the channel, such as `stripe`; picks the icon.
    pub kind: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub requires_redirect: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubTemplateView {
    pub client_type: String,
    pub name: String,
    pub content: String,
    pub is_custom: bool,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTemplateReq {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalEndpointSummary {
    pub id: i64,
    pub name: String,
    pub mode: String,
    pub hop_count: usize,
    pub exit_protocol: Option<String>,
    pub exit_region: Option<String>,
    pub rate_multiplier: f64,
    pub online: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalSubscriptionView {
    pub subscription: Option<UserSubscriptionView>,
    pub endpoints: Vec<PortalEndpointSummary>,
    pub sub_path: Option<String>,
    pub clients: Vec<ClientTargetInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientTargetInfo {
    pub target: String,
    pub label: String,
    pub supports_chain: bool,
    pub path: String,
    pub provider_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubscriptionPreviewResponse {
    pub target: String,
    pub content_type: String,
    pub userinfo_header: String,
    pub body: String,
    pub node_count: usize,
    pub issues: Vec<String>,
}

fn default_mode() -> String {
    "direct".to_string()
}

fn default_rate() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_obj() -> Value {
    Value::Object(Default::default())
}

fn default_currency() -> String {
    "CNY".to_string()
}

fn default_duration() -> i64 {
    30
}

fn default_provider() -> String {
    "manual".to_string()
}
