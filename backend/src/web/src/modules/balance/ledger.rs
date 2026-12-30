//! The only place where balances change. Every change leaves an entry, in the same
//! transaction as whatever it is for.

use super::contracts::{Balance, EntryView};
use crate::shared::errors::AppResult;
use crate::shared::tx::{Cols, Entity, Tx};
use chrono::Utc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Topup,
    Payment,
    Refund,
    Adjust,
    Gift,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Topup => "topup",
            Self::Payment => "payment",
            Self::Refund => "refund",
            Self::Adjust => "adjust",
            Self::Gift => "gift",
        }
    }
}

pub struct Change<'a> {
    pub user_id: i64,
    pub currency: &'a str,
    /// Negative takes money away.
    pub cents: i64,
    pub kind: Kind,
    pub order_no: Option<&'a str>,
    pub note: &'a str,
    /// The administrator, if one does it.
    pub actor: &'a str,
}

/// `false`, and nothing changed, if there is not that much to take away.
pub fn change(tx: &Tx<'_>, change: &Change<'_>) -> AppResult<bool> {
    let now = Utc::now().timestamp();
    let whose = [change.user_id.into(), change.currency.into()];
    tx.run(
        "INSERT INTO balances (user_id, currency, cents, updated_at) VALUES (?1, ?2, 0, ?3)
         ON CONFLICT DO NOTHING",
        &[change.user_id.into(), change.currency.into(), now.into()],
    )?;
    let changed = tx.run(
        "UPDATE balances SET cents = cents + ?3, updated_at = ?4
         WHERE user_id = ?1 AND currency = ?2 AND cents + ?3 >= 0",
        &[
            change.user_id.into(),
            change.currency.into(),
            change.cents.into(),
            now.into(),
        ],
    )?;
    if changed == 0 {
        return Ok(false);
    }
    let left = tx.count(
        "SELECT cents FROM balances WHERE user_id = ?1 AND currency = ?2",
        &whose,
    )?;
    tx.insert(
        "INSERT INTO balance_entries (user_id, currency, cents, balance, kind, order_no, note,
             actor, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        &[
            change.user_id.into(),
            change.currency.into(),
            change.cents.into(),
            left.into(),
            change.kind.as_str().into(),
            change.order_no.map(str::to_string).into(),
            change.note.into(),
            change.actor.into(),
            now.into(),
        ],
    )?;
    Ok(true)
}

/// Pays an order; `false` if there is not enough.
pub fn pay(
    tx: &Tx<'_>,
    user_id: i64,
    currency: &str,
    cents: i64,
    order_no: &str,
    title: &str,
) -> AppResult<bool> {
    change(
        tx,
        &Change {
            user_id,
            currency,
            cents: -cents,
            kind: Kind::Payment,
            order_no: Some(order_no),
            note: title,
            actor: "",
        },
    )
}

pub fn held(tx: &Tx<'_>, user_id: i64, currency: &str) -> AppResult<i64> {
    tx.count(
        "SELECT cents FROM balances WHERE user_id = ?1 AND currency = ?2",
        &[user_id.into(), currency.into()],
    )
}

impl Entity for Balance {
    const SELECT: &'static str = "currency, cents FROM balances";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            currency: c.text()?,
            cents: c.int()?,
        })
    }
}

impl Entity for EntryView {
    const SELECT: &'static str = "id, currency, cents, balance, kind, order_no, note, actor,
        created_at FROM balance_entries";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            currency: c.text()?,
            cents: c.int()?,
            balance: c.int()?,
            kind: c.text()?,
            order_no: c.opt_text()?,
            note: c.text()?,
            actor: c.text()?,
            created_at: c.int()?,
        })
    }
}
