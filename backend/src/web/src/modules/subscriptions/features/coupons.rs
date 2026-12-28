//! Coupons (优惠码): admin CRUD, the price a coupon gives for a plan or a virtual machine, and
//! the checks made before an order may use it.
use crate::AppState;
use crate::modules::subscriptions::contracts::{
    CouponQuoteView, CouponView, QuoteCouponReq, SaveCouponReq,
};
use crate::modules::subscriptions::repositories::{CouponEntity, CouponFields};
use crate::modules::subscriptions::terms::PlanBilling;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use thorn_data::entities::SubPlanEntity;

fn to_view(c: CouponEntity) -> CouponView {
    CouponView {
        id: c.id,
        code: c.code,
        name: c.name,
        kind: c.kind,
        value: c.value,
        per_month: c.per_month,
        max_months: c.max_months,
        scope: c.scope,
        plan_ids: c.plan_ids,
        product_ids: c.product_ids,
        max_uses: c.max_uses,
        per_user_limit: c.per_user_limit,
        starts_at: c.starts_at,
        expires_at: c.expires_at,
        stackable: c.stackable,
        enabled: c.enabled,
        used: c.used,
        created_at: c.created_at,
        updated_at: c.updated_at,
    }
}

/// Codes are compared without case and stored in upper case.
pub(super) fn normalize_code(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

fn validate(state: &AppState, req: SaveCouponReq) -> AppResult<CouponFields> {
    let code = normalize_code(&req.code);
    if !(3..=32).contains(&code.len())
        || !code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::bad_request(
            "优惠码需为 3~32 位字母、数字、- 或 _",
        ));
    }
    let name = req.name.trim().to_string();
    if name.chars().count() > 60 {
        return Err(AppError::bad_request("优惠名称最多 60 个字"));
    }
    match req.kind.as_str() {
        "percent" if (1..=100).contains(&req.value) => {}
        "percent" => return Err(AppError::bad_request("折扣比例需在 1% 到 100% 之间")),
        "amount" if req.value > 0 => {}
        "amount" => return Err(AppError::bad_request("减免金额需大于 0")),
        _ => return Err(AppError::bad_request("优惠类型只能是 percent 或 amount")),
    }
    let positive = |v: Option<i64>, what: &str| -> AppResult<Option<i64>> {
        match v {
            Some(n) if n <= 0 => Err(AppError::bad_request(format!(
                "{what}需大于 0，留空表示不限"
            ))),
            other => Ok(other),
        }
    };
    // A discount taken once per order does not depend on its months.
    let per_month = req.kind == "amount" && req.per_month;
    let max_months = if req.kind == "percent" || per_month {
        positive(req.max_months, "优惠月数")?
    } else {
        None
    };
    let max_uses = positive(req.max_uses, "总使用次数")?;
    let per_user_limit = positive(req.per_user_limit, "每人使用次数")?;
    let starts_at = req.starts_at.filter(|&t| t > 0);
    let expires_at = req.expires_at.filter(|&t| t > 0);
    if let (Some(s), Some(e)) = (starts_at, expires_at)
        && e <= s
    {
        return Err(AppError::bad_request("结束时间需晚于开始时间"));
    }
    // Only the list of its own shop is kept.
    let (mut plan_ids, mut product_ids) = match req.scope.as_str() {
        "plans" => (req.plan_ids, Vec::new()),
        "servers" => (Vec::new(), req.product_ids),
        _ => return Err(AppError::bad_request("适用范围只能是 plans 或 servers")),
    };
    for ids in [&mut plan_ids, &mut product_ids] {
        ids.sort_unstable();
        ids.dedup();
    }
    for &id in &plan_ids {
        state.subscriptions.require_plan(id)?;
    }
    state.idc.require_products(&product_ids)?;
    Ok(CouponFields {
        code,
        name,
        kind: req.kind,
        value: req.value,
        per_month,
        max_months,
        scope: req.scope,
        plan_ids,
        product_ids,
        max_uses,
        per_user_limit,
        starts_at,
        expires_at,
        stackable: req.stackable,
        enabled: req.enabled,
    })
}

fn ensure_code_free(state: &AppState, code: &str, except: Option<i64>) -> AppResult<()> {
    match state.subscriptions.get_coupon_by_code(code)? {
        Some(c) if Some(c.id) != except => Err(AppError::conflict(format!("优惠码 {code} 已存在"))),
        _ => Ok(()),
    }
}

pub fn list_coupons(state: &AppState) -> AppResult<Vec<CouponView>> {
    Ok(state
        .subscriptions
        .list_coupons()?
        .into_iter()
        .map(to_view)
        .collect())
}

pub fn create_coupon(state: &AppState, req: SaveCouponReq) -> AppResult<CouponView> {
    let fields = validate(state, req)?;
    ensure_code_free(state, &fields.code, None)?;
    let coupon = state.subscriptions.insert_coupon(&fields)?;
    tracing::info!(event = "coupon.created", code = %coupon.code, "coupon created");
    Ok(to_view(coupon))
}

pub fn update_coupon(state: &AppState, id: i64, req: SaveCouponReq) -> AppResult<CouponView> {
    let fields = validate(state, req)?;
    ensure_code_free(state, &fields.code, Some(id))?;
    let coupon = state.subscriptions.update_coupon(id, &fields)?;
    tracing::info!(event = "coupon.updated", code = %coupon.code, "coupon updated");
    Ok(to_view(coupon))
}

pub fn delete_coupon(state: &AppState, id: i64) -> AppResult<()> {
    if !state.subscriptions.delete_coupon(id)? {
        return Err(AppError::not_found(format!("coupon {id} not found")));
    }
    tracing::info!(event = "coupon.deleted", id, "coupon deleted");
    Ok(())
}

/// How many of an order's months a coupon discounts. A plan sold once counts as one month.
fn covered_months(coupon: &CouponEntity, months: i64) -> i64 {
    let months = months.max(1);
    coupon.max_months.map_or(months, |max| max.clamp(1, months))
}

/// How much a coupon takes off an order of `months` months that costs `price_cents`.
fn discount_for(coupon: &CouponEntity, price_cents: i64, months: i64) -> i64 {
    let covered = covered_months(coupon, months);
    let covered_price = price_cents * covered / months.max(1);
    let off = match coupon.kind.as_str() {
        "percent" => covered_price * coupon.value.clamp(0, 100) / 100,
        _ if coupon.per_month => coupon.value.saturating_mul(covered),
        _ => coupon.value,
    };
    off.clamp(0, covered_price)
}

/// Whether the chosen term already has a discount this coupon does not combine with. A
/// coupon that makes the whole order free has nothing to combine with.
fn blocked_by_term(coupon: &CouponEntity, billing: &PlanBilling, months: i64) -> bool {
    let free = coupon.kind == "percent"
        && coupon.value >= 100
        && covered_months(coupon, months) == months.max(1);
    !coupon.stackable && !free && billing.percent_off(months) > 0
}

/// What a coupon is to be used on.
pub struct Item<'a> {
    pub kind: ItemKind,
    pub id: i64,
    /// For one month, or for the whole of a plan sold once.
    pub price_cents: i64,
    pub billing: &'a PlanBilling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Plan,
    Server,
}

impl ItemKind {
    fn scope(self) -> &'static str {
        match self {
            Self::Plan => "plans",
            Self::Server => "servers",
        }
    }
}

/// Looks up a code and checks that this user may use it on this item now. Returns the coupon
/// and what it takes off an order of `months` months. The usage limits are checked again when
/// the order is inserted, inside its transaction.
///
/// Wrong codes count against the user. Past the limit right ones are refused too, or the
/// answers would still tell them apart; a right one does not clear the count either.
fn resolve_coupon(
    state: &AppState,
    user_id: i64,
    item: &Item<'_>,
    months: i64,
    raw_code: &str,
) -> AppResult<(CouponEntity, i64)> {
    let attempts = user_id.to_string();
    if !state.coupon_limiter.attempt(&attempts) {
        return Err(AppError::too_many_requests(
            "优惠码输错次数过多，请一小时后再试",
        ));
    }
    let code = normalize_code(raw_code);
    let invalid = || AppError::bad_request("优惠码无效或已过期");
    let coupon = state
        .subscriptions
        .get_coupon_by_code(&code)?
        .ok_or_else(invalid)?;
    let now = Utc::now().timestamp();
    if !coupon.enabled
        || coupon.starts_at.is_some_and(|t| now < t)
        || coupon.expires_at.is_some_and(|t| now >= t)
    {
        return Err(invalid());
    }
    state.coupon_limiter.forgive(&attempts);
    let (free, wrong, only_for) = match item.kind {
        ItemKind::Plan => (
            "免费套餐不需要优惠码",
            "这个优惠码不适用于该套餐",
            &coupon.plan_ids,
        ),
        ItemKind::Server => (
            "免费产品不需要优惠码",
            "这个优惠码不适用于该产品",
            &coupon.product_ids,
        ),
    };
    if item.price_cents <= 0 {
        return Err(AppError::bad_request(free));
    }
    if coupon.scope != item.kind.scope() || !only_for.is_empty() && !only_for.contains(&item.id) {
        return Err(AppError::bad_request(wrong));
    }
    if coupon.max_uses.is_some_and(|max| coupon.used >= max) {
        return Err(AppError::conflict("优惠码已被用完"));
    }
    if let Some(max) = coupon.per_user_limit
        && state.subscriptions.coupon_uses_by(coupon.id, user_id)? >= max
    {
        return Err(AppError::conflict("你已用过这个优惠码"));
    }
    let price = item.billing.price(item.price_cents, months);
    let discount = discount_for(&coupon, price, months);
    Ok((coupon, discount))
}

/// The coupon for an order and what it takes off, if the buyer gave a code.
pub fn apply_coupon(
    state: &AppState,
    user_id: i64,
    item: &Item<'_>,
    months: i64,
    raw_code: Option<&str>,
) -> AppResult<Option<(CouponEntity, i64)>> {
    let Some(code) = raw_code.map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok(None);
    };
    let (coupon, discount) = resolve_coupon(state, user_id, item, months, code)?;
    if blocked_by_term(&coupon, item.billing, months) {
        return Err(AppError::conflict("这个优惠码不能和长期折扣一起用"));
    }
    Ok(Some((coupon, discount)))
}

/// What an order would cost with a coupon.
pub fn quote_item(
    state: &AppState,
    user_id: i64,
    item: &Item<'_>,
    months: i64,
    raw_code: &str,
) -> AppResult<CouponQuoteView> {
    let price = item.billing.price(item.price_cents, months);
    let (coupon, discount) = resolve_coupon(state, user_id, item, months, raw_code)?;
    let blocked = blocked_by_term(&coupon, item.billing, months);
    let discount = if blocked { 0 } else { discount };
    let covered = covered_months(&coupon, months);
    Ok(CouponQuoteView {
        code: coupon.code,
        original_cents: price,
        discount_cents: discount,
        amount_cents: price - discount,
        only_months: (covered < months).then_some(covered),
        blocked_by_term: blocked,
    })
}

pub fn quote_coupon(
    state: &AppState,
    user_id: i64,
    req: QuoteCouponReq,
) -> AppResult<CouponQuoteView> {
    let plan = state.subscriptions.require_plan(req.plan_id)?;
    if !plan.enabled || !plan.visible {
        return Err(AppError::bad_request("该套餐当前不可购买"));
    }
    let billing = PlanBilling::of(&plan);
    let months = billing.check_months(req.months)?;
    quote_item(
        state,
        user_id,
        &plan_item(&plan, &billing),
        months,
        &req.code,
    )
}

pub(super) fn plan_item<'a>(plan: &SubPlanEntity, billing: &'a PlanBilling) -> Item<'a> {
    Item {
        kind: ItemKind::Plan,
        id: plan.id,
        price_cents: plan.price_cents,
        billing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coupon(kind: &str, value: i64) -> CouponEntity {
        CouponEntity {
            id: 1,
            code: "X".into(),
            name: String::new(),
            kind: kind.into(),
            value,
            per_month: false,
            max_months: None,
            scope: "plans".into(),
            plan_ids: vec![],
            product_ids: vec![],
            max_uses: None,
            per_user_limit: None,
            starts_at: None,
            expires_at: None,
            stackable: false,
            enabled: true,
            used: 0,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn discounts_never_exceed_the_price() {
        assert_eq!(discount_for(&coupon("percent", 20), 9900, 0), 1980);
        assert_eq!(discount_for(&coupon("percent", 100), 9900, 0), 9900);
        assert_eq!(discount_for(&coupon("percent", 33), 1, 0), 0);
        assert_eq!(discount_for(&coupon("amount", 500), 9900, 0), 500);
        assert_eq!(discount_for(&coupon("amount", 50_000), 9900, 0), 9900);
    }

    #[test]
    fn discounts_follow_the_months_bought() {
        let year = 14_000 * 12;
        assert_eq!(discount_for(&coupon("amount", 14_000), year, 12), 14_000);
        let mut monthly = coupon("amount", 14_000);
        monthly.per_month = true;
        assert_eq!(discount_for(&monthly, year, 12), year);
        assert_eq!(discount_for(&monthly, 14_000, 0), 14_000);
        // Already 20% off: the coupon cannot take off more than what is left.
        assert_eq!(discount_for(&monthly, year * 8 / 10, 12), year * 8 / 10);
        monthly.max_months = Some(3);
        assert_eq!(discount_for(&monthly, year, 12), 14_000 * 3);

        let mut free = coupon("percent", 100);
        free.max_months = Some(1);
        assert_eq!(discount_for(&free, 14_000, 1), 14_000);
        assert_eq!(discount_for(&free, year, 12), 14_000);
        free.max_months = Some(24);
        assert_eq!(discount_for(&free, year, 12), year);
    }

    #[test]
    fn only_a_free_order_ignores_the_term_discount() {
        let billing: PlanBilling = serde_json::from_value(serde_json::json!({
            "mode": "monthly", "month_options": [1, 12],
            "discounts": [{ "months": 12, "percent_off": 20 }]
        }))
        .unwrap();
        let mut free = coupon("percent", 100);
        assert!(!blocked_by_term(&free, &billing, 12));
        free.max_months = Some(1);
        assert!(!blocked_by_term(&free, &billing, 1));
        assert!(blocked_by_term(&free, &billing, 12));
        assert!(blocked_by_term(&coupon("percent", 50), &billing, 12));
    }
}
