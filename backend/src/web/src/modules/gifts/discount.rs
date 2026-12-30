//! Cards that take something off an order: for a plan or a virtual machine.
use super::contracts::*;
use super::entities::{Choice, Found, Limits, find};
use super::{count_guess, known};
use crate::AppState;
use crate::modules::subscriptions::terms::PlanBilling;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::transaction;
use thorn_data::entities::SubPlanEntity;

/// How many of an order's months a card discounts. A plan sold once counts as one month.
fn covered_months(card: &Discount, months: i64) -> i64 {
    let months = months.max(1);
    card.max_months.map_or(months, |max| max.clamp(1, months))
}

/// How much a card takes off an order of `months` months that costs `price_cents`.
fn discount_for(card: &Discount, price_cents: i64, months: i64) -> i64 {
    let covered = covered_months(card, months);
    let covered_price = price_cents * covered / months.max(1);
    let off = match card.unit {
        Unit::Percent => covered_price * card.value.clamp(0, 100) / 100,
        Unit::Amount if card.per_month => card.value.saturating_mul(covered),
        Unit::Amount => card.value,
    };
    off.clamp(0, covered_price)
}

/// Whether the chosen term already has a discount this card does not combine with. A
/// card that makes the whole order free has nothing to combine with.
fn blocked_by_term(card: &Discount, billing: &PlanBilling, months: i64) -> bool {
    let free = card.unit == Unit::Percent
        && card.value >= 100
        && covered_months(card, months) == months.max(1);
    !card.stackable && !free && billing.percent_off(months) > 0
}

/// What a card is to be used on.
pub struct Item<'a> {
    pub shop: Shop,
    pub id: i64,
    /// For one month, or for the whole of a plan sold once.
    pub price_cents: i64,
    pub billing: &'a PlanBilling,
}

impl<'a> Item<'a> {
    pub fn plan(plan: &SubPlanEntity, billing: &'a PlanBilling) -> Self {
        Self {
            shop: Shop::Plans,
            id: plan.id,
            price_cents: plan.price_cents,
            billing,
        }
    }
}

/// A discount that an order gets.
#[derive(Debug)]
pub struct Applied {
    /// How the order names the card.
    pub label: String,
    pub off_cents: i64,
    /// To be checked again in the transaction that inserts the order.
    pub limits: Limits,
}

/// The card, if this user may use it on this item now, and what it takes off an order of
/// `months` months.
fn resolve(
    state: &AppState,
    user_id: i64,
    item: &Item<'_>,
    months: i64,
    choice: Choice<'_>,
) -> AppResult<(Found, Discount, i64)> {
    count_guess(state, user_id, choice)?;
    let found = transaction(&state.db, |tx| find(tx, user_id, choice))?;
    let found = known(state, user_id, choice, found)?;
    let Effect::Discount(card) = found.batch.effect.clone() else {
        return Err(AppError::bad_request("这不是打折卡，请到用户中心兑换"));
    };
    let (free, wrong, only_for) = match item.shop {
        Shop::Plans => (
            "免费套餐不需要打折卡",
            "这张打折卡不适用于该套餐",
            &card.plan_ids,
        ),
        Shop::Servers => (
            "免费产品不需要打折卡",
            "这张打折卡不适用于该产品",
            &card.product_ids,
        ),
    };
    if item.price_cents <= 0 {
        return Err(AppError::bad_request(free));
    }
    if card.scope != item.shop || !only_for.is_empty() && !only_for.contains(&item.id) {
        return Err(AppError::bad_request(wrong));
    }
    if let Some(why) = transaction(&state.db, |tx| found.limits().refusal(tx, user_id))? {
        return Err(AppError::conflict(why));
    }
    let price = item.billing.price(item.price_cents, months);
    let off = discount_for(&card, price, months);
    Ok((found, card, off))
}

/// The discount for an order, if the buyer chose a card.
pub fn apply(
    state: &AppState,
    user_id: i64,
    item: &Item<'_>,
    months: i64,
    choice: Option<Choice<'_>>,
) -> AppResult<Option<Applied>> {
    let Some(choice) = choice else {
        return Ok(None);
    };
    let (found, card, off_cents) = resolve(state, user_id, item, months, choice)?;
    if blocked_by_term(&card, item.billing, months) {
        return Err(AppError::conflict("这张打折卡不能和长期折扣一起用"));
    }
    Ok(Some(Applied {
        label: found.label(),
        off_cents,
        limits: found.limits(),
    }))
}

/// What an order would cost with a card.
pub fn quote_item(
    state: &AppState,
    user_id: i64,
    item: &Item<'_>,
    months: i64,
    choice: Option<Choice<'_>>,
) -> AppResult<QuoteView> {
    let choice = choice.ok_or_else(|| AppError::bad_request("请输入打折卡"))?;
    let price = item.billing.price(item.price_cents, months);
    let (found, card, off) = resolve(state, user_id, item, months, choice)?;
    let blocked = blocked_by_term(&card, item.billing, months);
    let off = if blocked { 0 } else { off };
    let covered = covered_months(&card, months);
    Ok(QuoteView {
        code: found.label(),
        original_cents: price,
        discount_cents: off,
        amount_cents: price - off,
        only_months: (covered < months).then_some(covered),
        blocked_by_term: blocked,
    })
}

pub fn quote_plan(state: &AppState, user_id: i64, req: QuoteReq) -> AppResult<QuoteView> {
    let plan = state.subscriptions.require_plan(req.plan_id)?;
    if !plan.enabled || !plan.visible {
        return Err(AppError::bad_request("该套餐当前不可购买"));
    }
    let billing = PlanBilling::of(&plan);
    let months = billing.check_months(req.months)?;
    let choice = Choice::of(req.code.as_deref(), req.card_id);
    quote_item(state, user_id, &Item::plan(&plan, &billing), months, choice)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(unit: Unit, value: i64) -> Discount {
        Discount {
            unit,
            value,
            per_month: false,
            max_months: None,
            scope: Shop::Plans,
            plan_ids: vec![],
            product_ids: vec![],
            stackable: false,
        }
    }

    #[test]
    fn discounts_never_exceed_the_price() {
        assert_eq!(discount_for(&card(Unit::Percent, 20), 9900, 0), 1980);
        assert_eq!(discount_for(&card(Unit::Percent, 100), 9900, 0), 9900);
        assert_eq!(discount_for(&card(Unit::Percent, 33), 1, 0), 0);
        assert_eq!(discount_for(&card(Unit::Amount, 500), 9900, 0), 500);
        assert_eq!(discount_for(&card(Unit::Amount, 50_000), 9900, 0), 9900);
    }

    #[test]
    fn discounts_follow_the_months_bought() {
        let year = 14_000 * 12;
        assert_eq!(discount_for(&card(Unit::Amount, 14_000), year, 12), 14_000);
        let mut monthly = card(Unit::Amount, 14_000);
        monthly.per_month = true;
        assert_eq!(discount_for(&monthly, year, 12), year);
        assert_eq!(discount_for(&monthly, 14_000, 0), 14_000);
        // Already 20% off: the card cannot take off more than what is left.
        assert_eq!(discount_for(&monthly, year * 8 / 10, 12), year * 8 / 10);
        monthly.max_months = Some(3);
        assert_eq!(discount_for(&monthly, year, 12), 14_000 * 3);

        let mut free = card(Unit::Percent, 100);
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
        let mut free = card(Unit::Percent, 100);
        assert!(!blocked_by_term(&free, &billing, 12));
        free.max_months = Some(1);
        assert!(!blocked_by_term(&free, &billing, 1));
        assert!(blocked_by_term(&free, &billing, 12));
        assert!(blocked_by_term(&card(Unit::Percent, 50), &billing, 12));
    }
}
