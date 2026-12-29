//! Orders that put money into a balance.

use super::contracts::*;
use super::features::checked_currency;
use super::ledger::{self, Change, Kind};
use crate::AppState;
use crate::modules::payments::features::{resolve_channel, start_checkout};
use crate::modules::payments::gateway::Invoice;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_order_no;
use crate::shared::tx::{Cols, Entity, Tx, transaction};
use chrono::Utc;
use thorn_data::entities::UserEntity;

/// Order numbers begin with this, so a payment finds its way here.
const PREFIX: &str = "TOP";
const MAX_PENDING_PER_USER: i64 = 3;
const LEAST_CENTS: i64 = 100;
const MOST_CENTS: i64 = 100_000_000;

impl Entity for TopupView {
    const SELECT: &'static str = "t.order_no, t.user_id, COALESCE(u.username, t.username),
        t.amount_cents, t.currency, t.provider, t.provider_trade_no, t.status, t.checkout_url,
        t.instructions, t.created_at, t.paid_at
        FROM topups t LEFT JOIN users u ON u.id = t.user_id";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            order_no: c.text()?,
            user_id: c.opt_int()?,
            username: c.text()?,
            amount_cents: c.int()?,
            currency: c.text()?,
            payment_provider: c.text()?,
            provider_trade_no: c.opt_text()?,
            status: c.text()?,
            checkout_url: c.opt_text()?,
            payment_instructions: c.opt_text()?,
            created_at: c.int()?,
            paid_at: c.opt_int()?,
        })
    }
}

fn now() -> i64 {
    Utc::now().timestamp()
}

fn require(tx: &Tx<'_>, order_no: &str) -> AppResult<TopupView> {
    tx.one("WHERE t.order_no = ?1", &[order_no.into()])?
        .ok_or_else(|| AppError::not_found("订单不存在"))
}

pub fn list(state: &AppState, owner: Option<i64>) -> AppResult<Vec<TopupView>> {
    transaction(&state.db, |tx| match owner {
        Some(id) => tx.list("WHERE t.user_id = ?1 ORDER BY t.id DESC", &[id.into()]),
        None => tx.list("ORDER BY t.id DESC", &[]),
    })
}

/// The order with this number, if it is a top-up.
pub fn find(state: &AppState, order_no: &str) -> AppResult<Option<TopupView>> {
    if !order_no.starts_with(PREFIX) {
        return Ok(None);
    }
    transaction(&state.db, |tx| {
        tx.one("WHERE t.order_no = ?1", &[order_no.into()])
    })
}

pub async fn create(state: &AppState, user: &UserEntity, req: TopupReq) -> AppResult<TopupView> {
    let currency = checked_currency(&req.currency)?;
    if !(LEAST_CENTS..=MOST_CENTS).contains(&req.amount_cents) {
        return Err(AppError::bad_request("充值金额需在 1~1000000 之间"));
    }
    let code = req.payment_provider.trim().to_ascii_lowercase();
    let channel = resolve_channel(state, &code, &currency)?;
    let order_no = format!("{PREFIX}{}", generate_order_no());
    transaction(&state.db, |tx| {
        let pending = tx.count(
            "SELECT COUNT(*) FROM topups WHERE user_id = ?1 AND status = 'pending'",
            &[user.id.into()],
        )?;
        if pending >= MAX_PENDING_PER_USER {
            return Err(AppError::too_many_requests(
                "待支付的充值过多，请先支付或取消",
            ));
        }
        tx.insert(
            "INSERT INTO topups (order_no, user_id, username, amount_cents, currency, provider,
                 status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?7)",
            &[
                order_no.as_str().into(),
                user.id.into(),
                user.username.as_str().into(),
                req.amount_cents.into(),
                currency.as_str().into(),
                channel.channel.code.as_str().into(),
                now().into(),
            ],
        )
    })?;
    let invoice = Invoice {
        order_no: order_no.clone(),
        title: "余额充值".into(),
        amount_cents: req.amount_cents,
        currency,
    };
    let checkout = match start_checkout(state, &channel, &invoice).await {
        Ok(checkout) => checkout,
        Err(e) => {
            let _ = cancel(state, &order_no, None);
            return Err(e);
        }
    };
    transaction(&state.db, |tx| {
        tx.run(
            "UPDATE topups SET checkout_url = ?2, instructions = ?3,
                 provider_trade_no = COALESCE(provider_trade_no, ?4), updated_at = ?5
             WHERE order_no = ?1",
            &[
                order_no.as_str().into(),
                checkout.checkout_url.into(),
                checkout.instructions.into(),
                checkout.provider_trade_no.into(),
                now().into(),
            ],
        )?;
        require(tx, &order_no)
    })
}

/// Cancels one that is not paid; `owner` may only cancel their own.
pub fn cancel(state: &AppState, order_no: &str, owner: Option<i64>) -> AppResult<TopupView> {
    transaction(&state.db, |tx| {
        let order = require(tx, order_no)?;
        if owner.is_some() && owner != order.user_id {
            return Err(AppError::not_found("订单不存在"));
        }
        let changed = tx.run(
            "UPDATE topups SET status = 'cancelled', updated_at = ?2
             WHERE order_no = ?1 AND status = 'pending'",
            &[order_no.into(), now().into()],
        )?;
        if changed == 0 {
            return Err(AppError::conflict("订单不是待支付状态"));
        }
        require(tx, order_no)
    })
}

/// Cancels those that nobody paid since `before`. A payment that comes later still counts.
pub fn cancel_old(tx: &Tx<'_>, before: i64) -> AppResult<()> {
    tx.run(
        "UPDATE topups SET status = 'cancelled', updated_at = ?2
         WHERE status = 'pending' AND created_at <= ?1",
        &[before.into(), now().into()],
    )?;
    Ok(())
}

/// The money is there. Saying it again does nothing.
pub fn settle(state: &AppState, order_no: &str, trade_no: Option<&str>) -> AppResult<()> {
    let settled = transaction(&state.db, |tx| {
        let order = require(tx, order_no)?;
        let changed = tx.run(
            "UPDATE topups SET status = 'paid', paid_at = ?2, updated_at = ?2,
                 provider_trade_no = COALESCE(?3, provider_trade_no)
             WHERE order_no = ?1 AND status <> 'paid'",
            &[
                order_no.into(),
                now().into(),
                trade_no.map(str::to_string).into(),
            ],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        if let Some(user_id) = order.user_id {
            ledger::change(
                tx,
                &Change {
                    user_id,
                    currency: &order.currency,
                    cents: order.amount_cents,
                    kind: Kind::Topup,
                    order_no: Some(order_no),
                    note: "",
                    actor: "",
                },
            )?;
        }
        Ok(Some(order))
    })?;
    if let Some(order) = settled {
        let who = match order.user_id {
            Some(_) => order.username,
            None => format!("{}（账户已删除，需要退款）", order.username),
        };
        state.notify.order_paid(
            order_no,
            &who,
            "余额充值",
            order.amount_cents,
            &order.currency,
        );
    }
    Ok(())
}

pub fn confirm(state: &AppState, order_no: &str, req: ConfirmTopupReq) -> AppResult<TopupView> {
    let trade_no = req.provider_trade_no.as_deref().map(str::trim);
    settle(state, order_no, trade_no.filter(|s| !s.is_empty()))?;
    transaction(&state.db, |tx| require(tx, order_no))
}
