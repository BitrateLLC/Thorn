use super::contracts::{AdjustReq, BalanceView};
use super::ledger::{self, Change, Kind};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::text::optional_text;
use crate::shared::tx::transaction;

const ENTRIES_SHOWN: i64 = 100;
const MOST_CENTS: i64 = 10_000_000_000;

pub(super) fn checked_currency(raw: &str) -> AppResult<String> {
    let currency = raw.trim().to_ascii_uppercase();
    if (3..=8).contains(&currency.len()) && currency.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(currency)
    } else {
        Err(AppError::bad_request("货币不正确"))
    }
}

/// What a user has; `for_admin` also tells who changed it.
pub fn view(state: &AppState, user_id: i64, for_admin: bool) -> AppResult<BalanceView> {
    transaction(&state.db, |tx| {
        let balances = tx.list("WHERE user_id = ?1 ORDER BY currency", &[user_id.into()])?;
        let mut entries: Vec<super::contracts::EntryView> = tx.list(
            "WHERE user_id = ?1 ORDER BY id DESC LIMIT ?2",
            &[user_id.into(), ENTRIES_SHOWN.into()],
        )?;
        if !for_admin {
            entries.iter_mut().for_each(|e| e.actor.clear());
        }
        let sold_in =
            tx.0.query(
                "SELECT currency FROM sub_plans WHERE enabled = 1
                 UNION SELECT currency FROM idc.products WHERE enabled = 1 ORDER BY 1",
                &[],
            )
            .map_err(AppError::from_db)?;
        Ok(BalanceView {
            balances,
            entries,
            currencies: sold_in
                .iter()
                .filter_map(|r| r.get_string(0).ok())
                .collect(),
        })
    })
}

/// An administrator gives or takes money.
pub fn adjust(state: &AppState, user_id: i64, req: AdjustReq, actor: &str) -> AppResult<()> {
    let user = state.iam.require_user(user_id)?;
    let currency = checked_currency(&req.currency)?;
    let note = optional_text(&req.note, "备注", 200)?;
    if req.cents == 0 || req.cents.abs() > MOST_CENTS {
        return Err(AppError::bad_request("金额不正确"));
    }
    let done = transaction(&state.db, |tx| {
        ledger::change(
            tx,
            &Change {
                user_id: user.id,
                currency: &currency,
                cents: req.cents,
                kind: Kind::Adjust,
                order_no: None,
                note: &note,
                actor,
            },
        )
    })?;
    if done {
        Ok(())
    } else {
        Err(AppError::conflict("余额不够扣"))
    }
}
