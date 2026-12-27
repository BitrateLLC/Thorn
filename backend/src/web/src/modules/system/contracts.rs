use serde::{Deserialize, Serialize};
use thorn_data::entities::SyncLogEntity;

#[derive(Debug, Clone, Serialize)]
pub struct OverviewResponse {
    pub machines_total: usize,
    pub machines_online: usize,
    pub nodes_total: usize,
    pub nodes_enabled: usize,
    pub nodes_running: usize,
    pub nodes_error: usize,
    pub active_conns: u64,
    pub total_up: u64,
    pub total_down: u64,
    /// Engine and version, e.g. `SQLite 3.46.1` or `PostgreSQL 17.2`.
    pub database: String,
    pub migrations_applied: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncLogView {
    pub id: i64,
    pub machine_id: String,
    pub event_type: String,
    pub revision: Option<u64>,
    pub detail: String,
    pub created_at: i64,
}

impl From<SyncLogEntity> for SyncLogView {
    fn from(e: SyncLogEntity) -> Self {
        Self {
            id: e.id,
            machine_id: e.machine_id,
            event_type: e.event_type,
            revision: e.revision,
            detail: e.detail,
            created_at: e.created_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct LogListQuery {
    pub machine_id: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DashboardQuery {
    /// First day of the revenue range (YYYY-MM-DD, panel-local); defaults to 30 days before `end`.
    pub start: Option<String>,
    /// Last day of the revenue range; defaults to today.
    pub end: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DailyRevenuePoint {
    pub date: String,
    pub cents: i64,
    pub orders: u64,
}

/// Admin dashboard. `total_revenue_cents`, `revenue_orders`, `avg_order_cents` and
/// `daily_revenue` cover the requested range; the other figures are for today / this month.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DashboardView {
    pub today_revenue_cents: i64,
    pub today_revenue_delta_pct: f64,
    pub month_revenue_cents: i64,
    pub month_revenue_delta_pct: f64,
    /// Not tracked by Thorn yet.
    pub pending_tickets: u64,
    /// Not tracked by Thorn yet.
    pub pending_commission_cents: i64,
    pub month_new_users: u64,
    pub month_new_users_delta_pct: f64,
    /// Customer accounts (outside admin groups).
    pub total_users: u64,
    /// Subscriptions that are active and unexpired.
    pub active_users: u64,
    pub month_upload_bytes: u64,
    pub month_download_bytes: u64,
    pub today_upload_bytes: u64,
    pub today_download_bytes: u64,
    pub total_revenue_cents: i64,
    pub revenue_orders: u64,
    pub avg_order_cents: i64,
    /// Not tracked by Thorn yet.
    pub total_commission_cents: i64,
    /// Not tracked by Thorn yet.
    pub commission_orders: u64,
    /// Not tracked by Thorn yet.
    pub commission_ratio: f64,
    pub daily_revenue: Vec<DailyRevenuePoint>,
}

/// Site-wide settings, stored as one JSON row in `system_settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteSettings {
    /// Shown in the browser title, next to the logo and as the default mail sender.
    pub site_name: String,
    /// Base URL subscription links are built with; empty means the address the page is on.
    pub sub_base: String,
    /// How long a new login stays valid.
    pub session_days: u32,
    /// Refuse logins for a while after too many wrong passwords.
    pub login_lock: bool,
    /// Whether anyone may register. `None` until saved once: `THORN_ALLOW_REGISTER` decides.
    pub register_open: Option<bool>,
    /// Email domains new accounts may use, lower case; empty allows any, or no email.
    pub register_email_domains: Vec<String>,
}

impl Default for SiteSettings {
    fn default() -> Self {
        Self {
            site_name: "Thorn".to_string(),
            sub_base: String::new(),
            session_days: 7,
            login_lock: true,
            register_open: None,
            register_email_domains: Vec::new(),
        }
    }
}

/// [`SiteSettings`] as the settings page reads and writes them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteSettingsView {
    pub site_name: String,
    pub sub_base: String,
    pub session_days: u32,
    pub login_lock: bool,
    pub register_open: bool,
    #[serde(default)]
    pub register_email_domains: Vec<String>,
}
