//! Starting the used traffic of subscriptions over outside of the regular resets.
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::Tx;
use chrono::Utc;
use thorn_data::SqlTx;

/// Starts the traffic of these users over and turns those that had run out back on. The
/// regular resets stay on schedule. Returns how many have a subscription.
pub fn start_over(tx: &SqlTx<'_>, user_ids: &[i64]) -> Result<usize, String> {
    tx.execute_for_ids(
        "UPDATE user_subscriptions
         SET used_up = 0, used_down = 0,
             status = CASE WHEN status = 'quota_exceeded' THEN 'active' ELSE status END,
             updated_at = ?1
         WHERE user_id IN ({ids})",
        &[Utc::now().timestamp().into()],
        user_ids,
    )
}

/// The plan of this user and the traffic used, or why starting over would do nothing.
pub fn resettable(tx: &Tx<'_>, user_id: i64) -> AppResult<Result<(String, i64), &'static str>> {
    let row =
        tx.0.query_one(
            "SELECT p.name, s.used_up + s.used_down, s.traffic_limit_bytes, s.status, s.expires_at
             FROM user_subscriptions s LEFT JOIN sub_plans p ON p.id = s.plan_id
             WHERE s.user_id = ?1",
            &[user_id.into()],
        )
        .map_err(AppError::from_db)?;
    let Some(row) = row else {
        return Ok(Err("你还没有套餐，用不上这张卡"));
    };
    let status = row.get_string(3).map_err(AppError::internal)?;
    let ends = row.get_opt_i64(4).map_err(AppError::internal)?;
    let used = row.get_i64(1).map_err(AppError::internal)?;
    let limit = row.get_opt_i64(2).map_err(AppError::internal)?;
    if status == "suspended" {
        return Ok(Err("你的套餐已停用，用不上这张卡"));
    }
    if status == "expired" || ends.is_some_and(|at| at <= Utc::now().timestamp()) {
        return Ok(Err("你的套餐已到期，续费后再用这张卡"));
    }
    if limit.is_none() {
        return Ok(Err("你的套餐不限流量，用不上这张卡"));
    }
    if used == 0 {
        return Ok(Err("你还没有用过流量，不需要重置"));
    }
    let name = row.get_opt_string(0).map_err(AppError::internal)?;
    Ok(Ok((name.unwrap_or_default(), used)))
}
