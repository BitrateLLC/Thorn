//! Redeeming cards in the user centre. What a card does happens in the transaction that marks
//! it as used, so it is never spent for nothing and never works twice.
use super::contracts::*;
use super::entities::{Choice, Found, Holding, find, of_holding};
use super::{count_guess, known};
use crate::AppState;
use crate::modules::balance::ledger::{self, Change, Kind};
use crate::modules::idc::instances;
use crate::modules::subscriptions::traffic;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::{Tx, json, transaction};
use chrono::Utc;
use thorn_data::entities::UserEntity;

const HISTORY: i64 = 50;

/// What traffic can start over for, or why there is nothing.
fn targets(tx: &Tx<'_>, user_id: i64, scope: Shop) -> AppResult<Result<Vec<Target>, &'static str>> {
    match scope {
        Shop::Plans => Ok(traffic::resettable(tx, user_id)?.map(|(name, used_bytes)| {
            vec![Target {
                id: String::new(),
                name,
                used_bytes,
            }]
        })),
        Shop::Servers => Ok(instances::resettable(tx, user_id)?.map(|list| {
            list.into_iter()
                .map(|i| Target {
                    id: i.id,
                    name: i.name,
                    used_bytes: i.used_bytes,
                })
                .collect()
        })),
    }
}

fn already_held(tx: &Tx<'_>, user_id: i64, found: &Found) -> AppResult<bool> {
    let held = tx.count(
        "SELECT COUNT(*) FROM gift_holdings
         WHERE user_id = ?1 AND batch_id = ?2 AND COALESCE(card_id, 0) = ?3",
        &[
            user_id.into(),
            found.batch.id.into(),
            found.card.as_ref().map_or(0, |c| c.id).into(),
        ],
    )?;
    Ok(held > 0)
}

/// What a card would do for this user; nothing is spent.
pub fn preview(state: &AppState, user_id: i64, code: &str) -> AppResult<PreviewView> {
    let choice = Choice::Code(code);
    count_guess(state, user_id, choice)?;
    transaction(&state.db, |tx| {
        let found = known(state, user_id, choice, find(tx, user_id, choice)?)?;
        let mut to_choose = Vec::new();
        let mut problem = found.limits().refusal(tx, user_id)?;
        if problem.is_none() {
            match &found.batch.effect {
                Effect::TrafficReset { scope } => match targets(tx, user_id, *scope)? {
                    Ok(list) => to_choose = list,
                    Err(why) => problem = Some(why),
                },
                Effect::Discount(_) if already_held(tx, user_id, &found)? => {
                    problem = Some("这张打折卡已经在你的账户里");
                }
                _ => {}
            }
        }
        Ok(PreviewView {
            effect: found.batch.effect.clone(),
            expires_at: found.batch.expires_at,
            targets: to_choose,
            problem: problem.map(str::to_string),
        })
    })
}

/// Uses a card. A discount goes into the account, to be chosen at the next payment.
pub fn redeem(state: &AppState, user: &UserEntity, req: RedeemReq) -> AppResult<RedeemedView> {
    let choice = Choice::Code(&req.code);
    count_guess(state, user.id, choice)?;
    let (batch_id, effect, target) = transaction(&state.db, |tx| {
        let found = known(state, user.id, choice, find(tx, user.id, choice)?)?;
        if let Some(why) = found.limits().refusal(tx, user.id)? {
            return Err(AppError::conflict(why));
        }
        let target = carry_out(tx, user, &found, req.target.as_deref())?;
        Ok((found.batch.id, found.batch.effect, target))
    })?;
    tracing::info!(
        event = "gift.redeemed",
        id = batch_id,
        kind = effect.kind(),
        user_id = user.id
    );
    if let Effect::TrafficReset { scope } = effect {
        match scope {
            Shop::Plans => state.sync.changed("traffic reset by a gift card"),
            Shop::Servers => instances::traffic_was_reset(state, &target.id, user.id),
        }
    }
    Ok(RedeemedView {
        effect,
        target: target.name,
    })
}

/// Does what the card is for, and writes its use down.
fn carry_out(
    tx: &Tx<'_>,
    user: &UserEntity,
    found: &Found,
    wanted: Option<&str>,
) -> AppResult<Target> {
    let now = Utc::now().timestamp();
    let card_id = found.card.as_ref().map(|c| c.id);
    let mut target = Target {
        id: String::new(),
        name: String::new(),
        used_bytes: 0,
    };
    match &found.batch.effect {
        Effect::Discount(_) => {
            if already_held(tx, user.id, found)? {
                return Err(AppError::conflict("这张打折卡已经在你的账户里"));
            }
            tx.insert(
                "INSERT INTO gift_holdings (user_id, batch_id, card_id, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                &[
                    user.id.into(),
                    found.batch.id.into(),
                    card_id.into(),
                    now.into(),
                ],
            )?;
            // It is used by an order.
            return Ok(target);
        }
        Effect::Balance { cents, currency } => {
            let change = Change {
                user_id: user.id,
                currency,
                cents: *cents,
                kind: Kind::Gift,
                order_no: None,
                note: "",
                actor: "",
            };
            ledger::change(tx, &change)?;
        }
        Effect::TrafficReset { scope } => {
            let mut list = targets(tx, user.id, *scope)?.map_err(AppError::conflict)?;
            let at = match (wanted.filter(|w| !w.is_empty()), list.len()) {
                (Some(id), _) => list.iter().position(|t| t.id == id),
                (None, 1) => Some(0),
                (None, _) => None,
            };
            let at = at.ok_or_else(|| AppError::bad_request("请选择要重置流量的云主机"))?;
            target = list.swap_remove(at);
            match scope {
                Shop::Plans => traffic::start_over(tx.0, &[user.id])
                    .map(drop)
                    .map_err(AppError::from_db)?,
                Shop::Servers => instances::start_traffic_over(tx, &target.id)?,
            }
        }
    }
    tx.insert(
        "INSERT INTO gift_redemptions (batch_id, card_id, user_id, username, name, effect_json,
             target, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        &[
            found.batch.id.into(),
            card_id.into(),
            user.id.into(),
            user.username.as_str().into(),
            found.batch.name.as_str().into(),
            json(&found.batch.effect),
            target.name.as_str().into(),
            now.into(),
        ],
    )?;
    Ok(target)
}

/// The discounts a user can still use, and what they have redeemed.
pub fn mine(state: &AppState, user_id: i64) -> AppResult<MineView> {
    transaction(&state.db, |tx| {
        let mut held = Vec::new();
        let holdings: Vec<Holding> =
            tx.list("WHERE h.user_id = ?1 ORDER BY h.id DESC", &[user_id.into()])?;
        for holding in &holdings {
            let Some(found) = of_holding(tx, holding)?.filter(|f| f.batch.is_open()) else {
                continue;
            };
            let Effect::Discount(effect) = found.batch.effect.clone() else {
                continue;
            };
            if found.limits().refusal(tx, user_id)?.is_none() {
                held.push(HeldView {
                    id: holding.id,
                    label: found.label(),
                    effect,
                    expires_at: found.batch.expires_at,
                });
            }
        }
        Ok(MineView {
            held,
            redemptions: tx.list(
                "WHERE user_id = ?1 ORDER BY id DESC LIMIT ?2",
                &[user_id.into(), HISTORY.into()],
            )?,
        })
    })
}
