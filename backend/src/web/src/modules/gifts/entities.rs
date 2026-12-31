use super::codes;
use super::contracts::{CardView, Effect, GiftView, RedemptionView, Shop, UseView};
use crate::shared::errors::AppResult;
use crate::shared::tx::{Cols, Entity, Tx};
use chrono::Utc;

/// A batch as the database has it is what administrators see.
pub type Batch = GiftView;

impl Entity for Batch {
    const SELECT: &'static str = "b.id, b.name, b.effect_json, b.code, b.max_uses,
        b.per_user_limit, b.starts_at, b.expires_at, b.enabled,
        (SELECT COUNT(*) FROM gift_cards c WHERE c.batch_id = b.id AND c.voided = 0),
        (SELECT COUNT(*) FROM sub_orders o
            WHERE o.coupon_id = b.id AND o.status IN ('pending', 'paid'))
        + (SELECT COUNT(*) FROM idc.orders o
            WHERE o.coupon_id = b.id AND o.status IN ('pending', 'paid'))
        + (SELECT COUNT(*) FROM gift_redemptions r WHERE r.batch_id = b.id),
        b.created_at, b.updated_at
        FROM gift_batches b";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            name: c.text()?,
            effect: effect(&c.text()?)?,
            code: c.opt_text()?,
            max_uses: c.opt_int()?,
            per_user_limit: c.opt_int()?,
            starts_at: c.opt_int()?,
            expires_at: c.opt_int()?,
            enabled: c.flag()?,
            issued: c.int()?,
            used: c.int()?,
            created_at: c.int()?,
            updated_at: c.int()?,
        })
    }
}

fn effect(json: &str) -> Result<Effect, String> {
    serde_json::from_str(json).map_err(|e| format!("effect of a gift card: {e}"))
}

impl Batch {
    /// Whether its cards may be used now.
    pub fn is_open(&self) -> bool {
        let now = Utc::now().timestamp();
        self.enabled
            && self.starts_at.is_none_or(|t| now >= t)
            && self.expires_at.is_none_or(|t| now < t)
    }
}

/// A card with a code of its own.
#[derive(Debug, Clone)]
pub struct Card {
    pub id: i64,
    pub batch_id: i64,
    pub tail: String,
}

impl Entity for Card {
    const SELECT: &'static str = "c.id, c.batch_id, c.tail FROM gift_cards c";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            batch_id: c.int()?,
            tail: c.text()?,
        })
    }
}

impl Entity for CardView {
    // One use, even if a cancelled order that was paid late makes it two.
    const SELECT: &'static str = "id, tail, state, username, used_at, created_at FROM (
        SELECT c.id, c.batch_id, c.tail, c.created_at,
            CASE WHEN r.id IS NOT NULL OR p.id IS NOT NULL OR s.id IS NOT NULL THEN 'used'
                WHEN c.voided = 1 THEN 'void'
                WHEN h.id IS NOT NULL THEN 'held'
                ELSE 'unused' END AS state,
            COALESCE(r.username, pu.username, NULLIF(p.username, ''), s.username, hu.username)
                AS username,
            COALESCE(r.created_at, p.created_at, s.created_at) AS used_at
        FROM gift_cards c
        LEFT JOIN gift_redemptions r ON r.card_id = c.id
        LEFT JOIN sub_orders p ON p.id = (SELECT MIN(id) FROM sub_orders
            WHERE gift_card_id = c.id AND status IN ('pending', 'paid'))
        LEFT JOIN users pu ON pu.id = p.user_id
        LEFT JOIN idc.orders s ON s.id = (SELECT MIN(id) FROM idc.orders
            WHERE gift_card_id = c.id AND status IN ('pending', 'paid'))
        LEFT JOIN gift_holdings h ON h.card_id = c.id
        LEFT JOIN users hu ON hu.id = h.user_id
    ) cards";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            tail: c.text()?,
            state: c.text()?,
            username: c.opt_text()?,
            used_at: c.opt_int()?,
            created_at: c.int()?,
        })
    }
}

impl Entity for UseView {
    const SELECT: &'static str = "username, used_at, order_no, discount_cents, currency,
        target FROM (
        SELECT r.batch_id, r.username, r.created_at AS used_at, NULL AS order_no,
            0 AS discount_cents, '' AS currency, r.target
        FROM gift_redemptions r
        UNION ALL
        SELECT o.coupon_id, COALESCE(u.username, o.username), o.created_at, o.order_no,
            o.discount_cents, o.currency, ''
        FROM sub_orders o LEFT JOIN users u ON u.id = o.user_id
        WHERE o.coupon_id IS NOT NULL AND o.status IN ('pending', 'paid')
        UNION ALL
        SELECT o.coupon_id, o.username, o.created_at, o.order_no, o.discount_cents,
            o.currency, ''
        FROM idc.orders o
        WHERE o.coupon_id IS NOT NULL AND o.status IN ('pending', 'paid')
    ) uses";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            username: c.text()?,
            used_at: c.int()?,
            order_no: c.opt_text()?,
            discount_cents: c.int()?,
            currency: c.text()?,
            target: c.text()?,
        })
    }
}

impl Entity for RedemptionView {
    const SELECT: &'static str = "id, effect_json, target, created_at FROM gift_redemptions";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            effect: effect(&c.text()?)?,
            target: c.text()?,
            created_at: c.int()?,
        })
    }
}

/// A discount in someone's account.
pub struct Holding {
    pub id: i64,
    pub batch_id: i64,
    pub card_id: Option<i64>,
}

impl Entity for Holding {
    const SELECT: &'static str = "h.id, h.batch_id, h.card_id FROM gift_holdings h";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            batch_id: c.int()?,
            card_id: c.opt_int()?,
        })
    }
}

/// How a user names a card.
#[derive(Debug, Clone, Copy)]
pub enum Choice<'a> {
    Code(&'a str),
    /// One in their account.
    Held(i64),
}

impl<'a> Choice<'a> {
    /// `None` if there is neither.
    pub fn of(code: Option<&'a str>, card_id: Option<i64>) -> Option<Self> {
        let code = code.map(str::trim).filter(|c| !c.is_empty());
        card_id.map(Self::Held).or(code.map(Self::Code))
    }
}

pub struct Found {
    pub batch: Batch,
    /// `None` for a shared code.
    pub card: Option<Card>,
}

impl Found {
    /// How orders and pages name it.
    pub fn label(&self) -> String {
        match (&self.card, &self.batch.code) {
            (Some(card), _) => codes::label(&card.tail),
            (None, code) => code.clone().unwrap_or_default(),
        }
    }

    pub fn limits(&self) -> Limits {
        Limits {
            batch_id: self.batch.id,
            card_id: self.card.as_ref().map(|c| c.id),
            max_uses: self.batch.max_uses,
            per_user_limit: self.batch.per_user_limit,
        }
    }
}

/// The card a user means, if they may use it now as far as its dates go. One that is in
/// somebody else's account is not theirs to use.
pub fn find(tx: &Tx<'_>, user_id: i64, choice: Choice<'_>) -> AppResult<Option<Found>> {
    let found = match choice {
        Choice::Code(raw) => by_code(tx, raw)?,
        Choice::Held(id) => {
            let mine = "WHERE h.id = ?1 AND h.user_id = ?2";
            match tx.one::<Holding>(mine, &[id.into(), user_id.into()])? {
                Some(held) => of_holding(tx, &held)?,
                None => None,
            }
        }
    };
    let Some(found) = found.filter(|f| f.batch.is_open()) else {
        return Ok(None);
    };
    if let Some(card) = &found.card {
        let others = tx.count(
            "SELECT COUNT(*) FROM gift_holdings WHERE card_id = ?1 AND user_id <> ?2",
            &[card.id.into(), user_id.into()],
        )?;
        if others > 0 {
            return Ok(None);
        }
    }
    Ok(Some(found))
}

pub fn by_code(tx: &Tx<'_>, raw: &str) -> AppResult<Option<Found>> {
    let shared = codes::normalize_shared(raw);
    if let Some(batch) = tx.one::<Batch>("WHERE b.code = ?1", &[shared.into()])? {
        return Ok(Some(Found { batch, card: None }));
    }
    let own = "WHERE c.code_hash = ?1 AND c.voided = 0";
    match tx.one::<Card>(own, &[codes::hash(raw).into()])? {
        Some(card) => with_batch(tx, card),
        None => Ok(None),
    }
}

pub fn of_holding(tx: &Tx<'_>, held: &Holding) -> AppResult<Option<Found>> {
    let Some(card_id) = held.card_id else {
        let batch = tx.one::<Batch>("WHERE b.id = ?1", &[held.batch_id.into()])?;
        return Ok(batch.map(|batch| Found { batch, card: None }));
    };
    match tx.one::<Card>("WHERE c.id = ?1 AND c.voided = 0", &[card_id.into()])? {
        Some(card) => with_batch(tx, card),
        None => Ok(None),
    }
}

fn with_batch(tx: &Tx<'_>, card: Card) -> AppResult<Option<Found>> {
    let batch = tx.one::<Batch>("WHERE b.id = ?1", &[card.batch_id.into()])?;
    Ok(batch.map(|batch| Found {
        batch,
        card: Some(card),
    }))
}

/// Whether an order that was cancelled can no longer have its discount. Cancelling gives the
/// card back, so it may have been used up since. Ask in the transaction that opens the order
/// again.
pub fn is_discount_lost(tx: &Tx<'_>, shop: Shop, order_no: &str, user_id: i64) -> AppResult<bool> {
    let orders = match shop {
        Shop::Plans => "sub_orders",
        Shop::Servers => "idc.orders",
    };
    let of_order = |column: &str| {
        let sql = format!("SELECT COALESCE({column}, 0) FROM {orders} WHERE order_no = ?1");
        tx.count(&sql, &[order_no.into()])
    };
    if of_order("discount_cents")? == 0 {
        return Ok(false);
    }
    let batch = tx.one::<Batch>("WHERE b.id = ?1", &[of_order("coupon_id")?.into()])?;
    let Some(batch) = batch else {
        return Ok(true);
    };
    let card_id = of_order("gift_card_id")?;
    let limits = Limits {
        batch_id: batch.id,
        card_id: (card_id != 0).then_some(card_id),
        max_uses: batch.max_uses,
        per_user_limit: batch.per_user_limit,
    };
    Ok(limits.refusal(tx, user_id)?.is_some())
}

/// How often a card may be used.
#[derive(Debug, Clone)]
pub struct Limits {
    pub batch_id: i64,
    pub card_id: Option<i64>,
    pub max_uses: Option<i64>,
    pub per_user_limit: Option<i64>,
}

// Both shops count, so that a limit holds even for a batch that moved from one to the other.
const USES: &str = "SELECT
    (SELECT COUNT(*) FROM sub_orders WHERE coupon_id = ?1 AND status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM idc.orders WHERE coupon_id = ?1 AND status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM gift_redemptions WHERE batch_id = ?1)";
const USES_BY_USER: &str = "SELECT
    (SELECT COUNT(*) FROM sub_orders
     WHERE coupon_id = ?1 AND user_id = ?2 AND status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM idc.orders
       WHERE coupon_id = ?1 AND user_id = ?2 AND status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM gift_redemptions WHERE batch_id = ?1 AND user_id = ?2)";
const USES_OF_CARD: &str = "SELECT
    (SELECT COUNT(*) FROM sub_orders WHERE gift_card_id = ?1 AND status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM idc.orders WHERE gift_card_id = ?1 AND status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM gift_redemptions WHERE card_id = ?1)";

impl Limits {
    /// Why this user may not use the card any more. Ask inside the transaction that writes
    /// down the use, or two at once both get the last one.
    pub fn refusal(&self, tx: &Tx<'_>, user_id: i64) -> AppResult<Option<&'static str>> {
        if let Some(card_id) = self.card_id
            && tx.count(USES_OF_CARD, &[card_id.into()])? > 0
        {
            return Ok(Some("这张礼品卡已经用过了"));
        }
        if let Some(max) = self.max_uses
            && tx.count(USES, &[self.batch_id.into()])? >= max
        {
            return Ok(Some("礼品卡已被用完"));
        }
        if let Some(max) = self.per_user_limit
            && self.uses_by(tx, user_id)? >= max
        {
            return Ok(Some("你已用过这种礼品卡"));
        }
        Ok(None)
    }

    pub fn uses_by(&self, tx: &Tx<'_>, user_id: i64) -> AppResult<i64> {
        tx.count(USES_BY_USER, &[self.batch_id.into(), user_id.into()])
    }
}
