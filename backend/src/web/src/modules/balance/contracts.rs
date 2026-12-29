use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct Balance {
    pub currency: String,
    pub cents: i64,
}

/// One change of a balance.
#[derive(Debug, Serialize)]
pub struct EntryView {
    pub id: i64,
    pub currency: String,
    /// Negative when something was paid.
    pub cents: i64,
    /// What was left afterwards.
    pub balance: i64,
    /// `topup`, `payment`, `refund` or `adjust`.
    pub kind: String,
    pub order_no: Option<String>,
    pub note: String,
    /// The administrator, if one did it; only administrators see it.
    pub actor: String,
    pub created_at: i64,
}

#[derive(Debug, Serialize)]
pub struct BalanceView {
    pub balances: Vec<Balance>,
    /// What things are sold in.
    pub currencies: Vec<String>,
    /// The latest, newest first.
    pub entries: Vec<EntryView>,
}

#[derive(Debug, Deserialize)]
pub struct AdjustReq {
    pub currency: String,
    /// Negative takes money away.
    pub cents: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
pub struct TopupReq {
    pub currency: String,
    pub amount_cents: i64,
    pub payment_provider: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct ConfirmTopupReq {
    pub provider_trade_no: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopupView {
    pub order_no: String,
    pub user_id: Option<i64>,
    pub username: String,
    pub amount_cents: i64,
    pub currency: String,
    pub payment_provider: String,
    pub provider_trade_no: Option<String>,
    /// `pending`, `paid` or `cancelled`.
    pub status: String,
    pub checkout_url: Option<String>,
    pub payment_instructions: Option<String>,
    pub created_at: i64,
    pub paid_at: Option<i64>,
}
