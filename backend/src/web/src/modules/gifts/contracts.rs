use serde::{Deserialize, Serialize};

/// What a card does. Kept as JSON, so a new kind needs no change to the tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Effect {
    /// Less to pay for an order.
    Discount(Discount),
    /// Money for the balance.
    Balance { cents: i64, currency: String },
    /// The used traffic of the subscription or of a virtual machine starts over.
    TrafficReset { scope: Shop },
}

impl Effect {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Discount(_) => "discount",
            Self::Balance { .. } => "balance",
            Self::TrafficReset { .. } => "traffic_reset",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shop {
    /// Subscription plans.
    Plans,
    /// Virtual machines.
    Servers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// `value` percent off.
    Percent,
    /// `value` cents off.
    Amount,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discount {
    pub unit: Unit,
    pub value: i64,
    /// An amount is taken off every month instead of once per order.
    #[serde(default)]
    pub per_month: bool,
    /// Only the first this many months of an order are discounted; `None` means all.
    #[serde(default)]
    pub max_months: Option<i64>,
    /// Which of the two shops takes it.
    pub scope: Shop,
    /// Empty means every plan.
    #[serde(default)]
    pub plan_ids: Vec<i64>,
    /// Products of virtual machines; empty means every one.
    #[serde(default)]
    pub product_ids: Vec<i64>,
    /// May be combined with the discount for longer terms.
    #[serde(default)]
    pub stackable: bool,
}

// ---- Admin ----

#[derive(Debug, Clone, Serialize)]
pub struct GiftView {
    pub id: i64,
    pub name: String,
    pub effect: Effect,
    /// The shared code; `None` when every card has its own.
    pub code: Option<String>,
    pub max_uses: Option<i64>,
    pub per_user_limit: Option<i64>,
    pub starts_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub enabled: bool,
    /// Cards with a code of their own, without voided ones.
    pub issued: i64,
    /// Redeemed, or used by pending and paid orders.
    pub used: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct SaveGiftReq {
    #[serde(default)]
    pub name: String,
    pub effect: Effect,
    /// The code that everybody uses; without it every card gets its own.
    #[serde(default)]
    pub code: Option<String>,
    /// How many cards to make; only when the batch is created.
    #[serde(default)]
    pub count: Option<i64>,
    #[serde(default)]
    pub max_uses: Option<i64>,
    #[serde(default)]
    pub per_user_limit: Option<i64>,
    #[serde(default)]
    pub starts_at: Option<i64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// New cards. Their codes are shown this once.
#[derive(Debug, Serialize)]
pub struct IssuedView {
    pub gift: GiftView,
    pub codes: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct IssueReq {
    pub count: i64,
}

#[derive(Debug, Default, Deserialize)]
pub struct CardQuery {
    pub state: Option<String>,
    pub page: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct CardView {
    pub id: i64,
    /// The last characters of the code.
    pub tail: String,
    /// `unused`, `held` (in someone's account), `used` or `void`.
    pub state: String,
    /// Who holds or used it.
    pub username: Option<String>,
    pub used_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Serialize)]
pub struct CardPage {
    pub items: Vec<CardView>,
    pub total: i64,
    pub page_size: i64,
}

/// Someone used a card of a batch.
#[derive(Debug, Serialize)]
pub struct UseView {
    pub username: String,
    pub used_at: i64,
    /// The order it was a discount for.
    pub order_no: Option<String>,
    pub discount_cents: i64,
    pub currency: String,
    /// What it was redeemed on, if there was a choice.
    pub target: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct PageQuery {
    pub page: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct UsePage {
    pub items: Vec<UseView>,
    pub total: i64,
    pub page_size: i64,
}

#[derive(Debug, Deserialize)]
pub struct LookupReq {
    pub code: String,
}

#[derive(Debug, Serialize)]
pub struct LookupView {
    pub gift: GiftView,
    /// `None` for a shared code.
    pub card: Option<CardView>,
}

// ---- Portal ----

#[derive(Debug, Deserialize)]
pub struct PreviewReq {
    pub code: String,
}

/// Something a card can be used on.
#[derive(Debug, Clone, Serialize)]
pub struct Target {
    /// Empty for the subscription, of which there is only one.
    pub id: String,
    pub name: String,
    pub used_bytes: i64,
}

/// What a card would do.
#[derive(Debug, Serialize)]
pub struct PreviewView {
    pub effect: Effect,
    pub expires_at: Option<i64>,
    /// To choose from when traffic starts over; empty for other cards.
    pub targets: Vec<Target>,
    /// Why this user cannot use it now.
    pub problem: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RedeemReq {
    pub code: String,
    /// The id of a [`Target`].
    #[serde(default)]
    pub target: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RedeemedView {
    pub effect: Effect,
    /// The name of what it was used on.
    pub target: String,
}

/// A discount in the user's account that can still be used.
#[derive(Debug, Serialize)]
pub struct HeldView {
    pub id: i64,
    /// The shared code, or the end of its own.
    pub label: String,
    pub effect: Discount,
    pub expires_at: Option<i64>,
}

/// A card this user redeemed.
#[derive(Debug, Serialize)]
pub struct RedemptionView {
    pub id: i64,
    pub effect: Effect,
    pub target: String,
    pub created_at: i64,
}

/// What a user has to do with gift cards.
#[derive(Debug, Serialize)]
pub struct MineView {
    pub held: Vec<HeldView>,
    pub redemptions: Vec<RedemptionView>,
}

/// Asks what an order for a plan costs with a card: by its code, or one in the account.
#[derive(Debug, Deserialize)]
pub struct QuoteReq {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub card_id: Option<i64>,
    pub plan_id: i64,
    #[serde(default)]
    pub months: Option<i64>,
}

/// What an order costs with a card.
#[derive(Debug, Clone, Serialize)]
pub struct QuoteView {
    /// How the order will name the card.
    pub code: String,
    pub original_cents: i64,
    pub discount_cents: i64,
    pub amount_cents: i64,
    /// Set when only the first this many months of the order are discounted.
    pub only_months: Option<i64>,
    /// The chosen term already has a discount this card does not combine with, so it takes
    /// nothing off and an order cannot use it.
    pub blocked_by_term: bool,
}
