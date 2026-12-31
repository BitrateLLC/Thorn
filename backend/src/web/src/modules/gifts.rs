//! Gift cards (礼品卡): codes that are worth something. Discounts are used on an order, by the
//! code or from the account it was put into; everything else takes effect when it is redeemed.
//!
//! A batch says what its cards do. Its cards either share one code, or each has a code of its
//! own that works once and of which only a hash is kept.
pub mod admin;
pub mod codes;
pub mod contracts;
pub mod controller;
pub mod discount;
mod entities;
pub mod redeem;

pub use entities::{Choice, Limits, is_discount_lost};

use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use entities::Found;

/// Call before looking a code up. Wrong codes count against the user. Past the limit right
/// ones are refused too, or the answers would still tell them apart; a right one does not
/// clear the count either. A card in the account has no code to guess.
fn count_guess(state: &AppState, user_id: i64, choice: Choice<'_>) -> AppResult<()> {
    if matches!(choice, Choice::Code(_)) && !state.gift_limiter.attempt(&user_id.to_string()) {
        return Err(AppError::too_many_requests(
            "礼品卡输错次数过多，请一小时后再试",
        ));
    }
    Ok(())
}

/// What the lookup found; a right code no longer counts as a guess.
fn known(
    state: &AppState,
    user_id: i64,
    choice: Choice<'_>,
    found: Option<Found>,
) -> AppResult<Found> {
    let found = found.ok_or_else(|| AppError::bad_request("礼品卡无效或已过期"))?;
    if matches!(choice, Choice::Code(_)) {
        state.gift_limiter.forgive(&user_id.to_string());
    }
    Ok(found)
}
