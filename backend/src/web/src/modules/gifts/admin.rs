//! Batches of cards: making, changing and voiding them, and who used them.
use super::codes;
use super::contracts::*;
use super::entities::{Batch, by_code};
use crate::AppState;
use crate::modules::balance::features::checked_currency;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::text::optional_text;
use crate::shared::tx::{Tx, json, transaction};
use chrono::Utc;
use thorn_data::SqlValue;

const MOST_CARDS_AT_ONCE: i64 = 1000;
const MOST_CENTS: i64 = 100_000_000;
const PAGE: i64 = 50;

/// The editable part of a batch, checked.
struct Fields {
    name: String,
    effect: Effect,
    code: Option<String>,
    max_uses: Option<i64>,
    per_user_limit: Option<i64>,
    starts_at: Option<i64>,
    expires_at: Option<i64>,
    enabled: bool,
}

fn positive(v: Option<i64>, what: &str) -> AppResult<Option<i64>> {
    match v {
        Some(n) if n <= 0 => Err(AppError::bad_request(format!(
            "{what}需大于 0，留空表示不限"
        ))),
        other => Ok(other),
    }
}

fn checked_count(count: i64) -> AppResult<i64> {
    if (1..=MOST_CARDS_AT_ONCE).contains(&count) {
        Ok(count)
    } else {
        Err(AppError::bad_request("每次生成 1~1000 张"))
    }
}

fn checked_discount(state: &AppState, mut d: Discount) -> AppResult<Discount> {
    match d.unit {
        Unit::Percent if !(1..=100).contains(&d.value) => {
            return Err(AppError::bad_request("折扣比例需在 1% 到 100% 之间"));
        }
        Unit::Amount if d.value <= 0 => {
            return Err(AppError::bad_request("减免金额需大于 0"));
        }
        _ => {}
    }
    // A discount taken once per order does not depend on its months.
    d.per_month &= d.unit == Unit::Amount;
    d.max_months = if d.unit == Unit::Percent || d.per_month {
        positive(d.max_months, "优惠月数")?
    } else {
        None
    };
    // Only the list of its own shop is kept.
    match d.scope {
        Shop::Plans => d.product_ids.clear(),
        Shop::Servers => d.plan_ids.clear(),
    }
    for ids in [&mut d.plan_ids, &mut d.product_ids] {
        ids.sort_unstable();
        ids.dedup();
    }
    for &id in &d.plan_ids {
        state.subscriptions.require_plan(id)?;
    }
    state.idc.require_products(&d.product_ids)?;
    Ok(d)
}

fn checked_effect(state: &AppState, effect: Effect) -> AppResult<Effect> {
    Ok(match effect {
        Effect::Discount(d) => Effect::Discount(checked_discount(state, d)?),
        Effect::Balance { cents, currency } => {
            if !(1..=MOST_CENTS).contains(&cents) {
                return Err(AppError::bad_request("金额不正确"));
            }
            let currency = checked_currency(&currency)?;
            Effect::Balance { cents, currency }
        }
        Effect::TrafficReset { scope } => Effect::TrafficReset { scope },
    })
}

fn checked(state: &AppState, req: SaveGiftReq) -> AppResult<Fields> {
    let name = optional_text(&req.name, "备注名", 60)?;
    let effect = checked_effect(state, req.effect)?;
    let code = req.code.map(|c| codes::normalize_shared(&c));
    let per_user_limit = positive(req.per_user_limit, "每人使用次数")?;
    if let Some(code) = &code {
        if !(3..=32).contains(&code.len())
            || !code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(AppError::bad_request(
                "通用码需为 3~32 位字母、数字、- 或 _",
            ));
        }
        // One code for everybody gets around.
        match effect {
            Effect::Balance { .. } => {
                return Err(AppError::bad_request("余额卡只能一人一码"));
            }
            Effect::TrafficReset { .. } if per_user_limit.is_none() => {
                return Err(AppError::bad_request("通用码需要限制每人使用次数"));
            }
            _ => {}
        }
    }
    let max_uses = match code {
        Some(_) => positive(req.max_uses, "总使用次数")?,
        // There are as many uses as cards.
        None => None,
    };
    let starts_at = req.starts_at.filter(|&t| t > 0);
    let expires_at = req.expires_at.filter(|&t| t > 0);
    if let (Some(s), Some(e)) = (starts_at, expires_at)
        && e <= s
    {
        return Err(AppError::bad_request("结束时间需晚于开始时间"));
    }
    Ok(Fields {
        name,
        effect,
        code,
        max_uses,
        per_user_limit,
        starts_at,
        expires_at,
        enabled: req.enabled,
    })
}

fn require(tx: &Tx<'_>, id: i64) -> AppResult<Batch> {
    tx.one("WHERE b.id = ?1", &[id.into()])?
        .ok_or_else(|| AppError::not_found("礼品卡不存在"))
}

fn ensure_code_free(tx: &Tx<'_>, code: Option<&str>, except: i64) -> AppResult<()> {
    let Some(code) = code else { return Ok(()) };
    let taken = tx.count(
        "SELECT COUNT(*) FROM gift_batches WHERE code = ?1 AND id <> ?2",
        &[code.into(), except.into()],
    )?;
    if taken > 0 {
        return Err(AppError::conflict(format!("通用码 {code} 已存在")));
    }
    Ok(())
}

/// Makes cards for a batch and returns their codes, which are not kept.
fn issue(tx: &Tx<'_>, batch_id: i64, count: i64) -> AppResult<Vec<String>> {
    let now = Utc::now().timestamp();
    (0..count)
        .map(|_| {
            let code = codes::generate();
            tx.insert(
                "INSERT INTO gift_cards (batch_id, code_hash, tail, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                &[
                    batch_id.into(),
                    codes::hash(&code).into(),
                    codes::tail(&code).into(),
                    now.into(),
                ],
            )?;
            Ok(code)
        })
        .collect()
}

pub fn list(state: &AppState) -> AppResult<Vec<GiftView>> {
    transaction(&state.db, |tx| tx.list("ORDER BY b.id DESC", &[]))
}

pub fn get(state: &AppState, id: i64) -> AppResult<GiftView> {
    transaction(&state.db, |tx| require(tx, id))
}

pub fn create(state: &AppState, req: SaveGiftReq, actor: &str) -> AppResult<IssuedView> {
    let count = match (&req.code, req.count) {
        (Some(_), _) => 0,
        (None, count) => checked_count(count.unwrap_or(0))?,
    };
    let f = checked(state, req)?;
    let issued = transaction(&state.db, |tx| {
        ensure_code_free(tx, f.code.as_deref(), 0)?;
        let id = tx.insert(
            "INSERT INTO gift_batches (name, kind, effect_json, code, max_uses, per_user_limit,
                 starts_at, expires_at, enabled, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            &[
                f.name.as_str().into(),
                f.effect.kind().into(),
                json(&f.effect),
                f.code.clone().into(),
                f.max_uses.into(),
                f.per_user_limit.into(),
                f.starts_at.into(),
                f.expires_at.into(),
                i64::from(f.enabled).into(),
                Utc::now().timestamp().into(),
            ],
        )?;
        let codes = issue(tx, id, count)?;
        let gift = require(tx, id)?;
        Ok(IssuedView { gift, codes })
    })?;
    let gift = &issued.gift;
    tracing::info!(
        event = "gift.created",
        id = gift.id,
        kind = gift.effect.kind(),
        count,
        actor
    );
    Ok(issued)
}

pub fn update(state: &AppState, id: i64, req: SaveGiftReq, actor: &str) -> AppResult<GiftView> {
    let f = checked(state, req)?;
    let gift = transaction(&state.db, |tx| {
        let old = require(tx, id)?;
        // Cards that are out keep what they are worth.
        let same = match (&old.effect, &f.effect) {
            (Effect::Discount(_), Effect::Discount(_)) => true,
            (old, new) => old == new,
        };
        if !same || old.code.is_some() != f.code.is_some() {
            return Err(AppError::bad_request("已生成的礼品卡不能改类型和面值"));
        }
        ensure_code_free(tx, f.code.as_deref(), id)?;
        tx.run(
            "UPDATE gift_batches SET name = ?2, effect_json = ?3, code = ?4, max_uses = ?5,
                 per_user_limit = ?6, starts_at = ?7, expires_at = ?8, enabled = ?9,
                 updated_at = ?10
             WHERE id = ?1",
            &[
                id.into(),
                f.name.as_str().into(),
                json(&f.effect),
                f.code.clone().into(),
                f.max_uses.into(),
                f.per_user_limit.into(),
                f.starts_at.into(),
                f.expires_at.into(),
                i64::from(f.enabled).into(),
                Utc::now().timestamp().into(),
            ],
        )?;
        require(tx, id)
    })?;
    tracing::info!(event = "gift.updated", id, enabled = gift.enabled, actor);
    Ok(gift)
}

pub fn delete(state: &AppState, id: i64, actor: &str) -> AppResult<()> {
    transaction(&state.db, |tx| {
        tx.run("DELETE FROM gift_batches WHERE id = ?1", &[id.into()])
    })?;
    tracing::info!(event = "gift.deleted", id, actor);
    Ok(())
}

pub fn issue_more(state: &AppState, id: i64, count: i64, actor: &str) -> AppResult<IssuedView> {
    let count = checked_count(count)?;
    let issued = transaction(&state.db, |tx| {
        if require(tx, id)?.code.is_some() {
            return Err(AppError::bad_request("通用码不需要生成卡密"));
        }
        let codes = issue(tx, id, count)?;
        let gift = require(tx, id)?;
        Ok(IssuedView { gift, codes })
    })?;
    tracing::info!(event = "gift.issued", id, count, actor);
    Ok(issued)
}

fn page_start(page: Option<i64>) -> i64 {
    (page.unwrap_or(1).clamp(1, 1_000_000) - 1) * PAGE
}

/// The cards of a batch that each have their own code, the newest first.
pub fn cards(state: &AppState, id: i64, q: &CardQuery) -> AppResult<CardPage> {
    let wanted = q.state.as_deref().unwrap_or("").to_string();
    let which = "WHERE batch_id = ?1 AND (?2 = '' OR state = ?2)";
    transaction(&state.db, |tx| {
        let mut params: Vec<SqlValue> = vec![id.into(), wanted.into()];
        let all = tx.count(
            &format!(
                "SELECT COUNT(*) FROM (SELECT {} {which}) counted",
                <CardView as crate::shared::tx::Entity>::SELECT
            ),
            &params,
        )?;
        params.extend([PAGE.into(), page_start(q.page).into()]);
        let items = tx.list(
            &format!("{which} ORDER BY id DESC LIMIT ?3 OFFSET ?4"),
            &params,
        )?;
        Ok(CardPage {
            items,
            total: all,
            page_size: PAGE,
        })
    })
}

/// Who used the cards of a batch, the latest first.
pub fn uses(state: &AppState, id: i64, page: Option<i64>) -> AppResult<UsePage> {
    transaction(&state.db, |tx| {
        let total = require(tx, id)?.used;
        let items = tx.list(
            "WHERE batch_id = ?1 ORDER BY used_at DESC LIMIT ?2 OFFSET ?3",
            &[id.into(), PAGE.into(), page_start(page).into()],
        )?;
        Ok(UsePage {
            items,
            total,
            page_size: PAGE,
        })
    })
}

fn card_view(tx: &Tx<'_>, batch_id: i64, card_id: i64) -> AppResult<CardView> {
    let one = "WHERE batch_id = ?1 AND id = ?2";
    tx.one(one, &[batch_id.into(), card_id.into()])?
        .ok_or_else(|| AppError::not_found("礼品卡不存在"))
}

/// Makes a card that nobody has used worthless.
pub fn void_card(
    state: &AppState,
    batch_id: i64,
    card_id: i64,
    actor: &str,
) -> AppResult<CardView> {
    let card = transaction(&state.db, |tx| {
        if card_view(tx, batch_id, card_id)?.state == "used" {
            return Err(AppError::conflict("这张礼品卡已经用过了"));
        }
        tx.run(
            "UPDATE gift_cards SET voided = 1 WHERE id = ?1",
            &[card_id.into()],
        )?;
        card_view(tx, batch_id, card_id)
    })?;
    tracing::info!(event = "gift.voided", id = batch_id, card = card_id, actor);
    Ok(card)
}

/// The batch and card a code belongs to, for support.
pub fn lookup(state: &AppState, code: &str) -> AppResult<LookupView> {
    transaction(&state.db, |tx| {
        let found = by_code(tx, code)?.ok_or_else(|| AppError::not_found("没有这个卡密"))?;
        let card = match &found.card {
            Some(card) => Some(card_view(tx, card.batch_id, card.id)?),
            None => None,
        };
        Ok(LookupView {
            gift: found.batch,
            card,
        })
    })
}
