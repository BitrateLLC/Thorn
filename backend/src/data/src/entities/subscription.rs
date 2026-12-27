#[derive(Debug, Clone)]
pub struct SubEndpointEntity {
    pub id: i64,
    pub name: String,
    pub mode: String,
    pub node_id: Option<i64>,
    pub chain_node_ids_json: String,
    /// `forward` routes: the Dokodemo-door node the panel keeps on the entry machine.
    pub relay_node_id: Option<i64>,
    /// `forward` routes: pass the client address to the landing with PROXY protocol v2.
    pub relay_proxy_protocol: bool,
    /// `forward` routes entered through a forwarder the panel does not run: clients dial the
    /// host/port override and no relay listener is kept.
    pub relay_external: bool,
    /// External entries: source addresses the landing trusts to send PROXY protocol headers.
    pub relay_trusted_ips_json: String,
    pub host_override: Option<String>,
    pub port_override: Option<u16>,
    pub sni_override: Option<String>,
    pub fingerprint: Option<String>,
    pub skip_cert_verify: bool,
    pub rate_multiplier: f64,
    pub sort_order: i64,
    pub enabled: bool,
    pub client_overrides_json: String,
    pub remark: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct SubPlanEntity {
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
    pub endpoint_ids_json: String,
    pub visible: bool,
    pub enabled: bool,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    /// How it is sold and when its traffic resets; `{}` = sold once, never reset.
    pub billing_json: String,
}

#[derive(Debug, Clone)]
pub struct UserSubscriptionEntity {
    pub id: i64,
    pub user_id: i64,
    pub plan_id: Option<i64>,
    pub status: String,
    pub sub_token: String,
    pub proxy_uuid: String,
    pub proxy_password: String,
    pub ss2022_key_16: String,
    pub ss2022_key_32: String,
    pub traffic_limit_bytes: Option<u64>,
    pub used_up: u64,
    pub used_down: u64,
    /// Set for this user by an administrator: `None` follows the plan, 0 means no limit.
    pub speed_limit_bps: Option<u64>,
    /// As `speed_limit_bps`.
    pub device_limit: Option<u32>,
    pub started_at: i64,
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    /// Traffic reset rule copied from the plan: `none`, `month_day` or `days`.
    pub reset_kind: String,
    pub reset_value: i64,
    pub next_reset_at: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct SubOrderEntity {
    pub id: i64,
    pub order_no: String,
    /// `None` when the account was deleted; `deleted_username` is its name then.
    pub user_id: Option<i64>,
    pub deleted_username: String,
    pub plan_id: i64,
    pub amount_cents: i64,
    pub currency: String,
    pub payment_provider: String,
    pub provider_trade_no: Option<String>,
    pub status: String,
    pub paid_at: Option<i64>,
    pub metadata_json: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// Code of the coupon used (kept when the coupon is deleted) and how much it took off.
    pub coupon_code: Option<String>,
    pub discount_cents: i64,
    /// Months bought; 0 for a plan sold for a fixed term.
    pub months: i64,
}

#[derive(Debug, Clone)]
pub struct SubTemplateEntity {
    pub id: i64,
    pub client_type: String,
    pub name: String,
    pub content: String,
    pub updated_at: i64,
}
