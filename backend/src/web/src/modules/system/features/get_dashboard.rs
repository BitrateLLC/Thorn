use crate::AppState;
use crate::modules::system::contracts::{DailyRevenuePoint, DashboardQuery, DashboardView};
use crate::shared::errors::{AppError, AppResult};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, TimeZone};
use std::collections::BTreeMap;

/// Longest revenue range one request may ask for.
const MAX_RANGE_DAYS: u64 = 366;
/// Range used when the client does not send one (matches the UI default).
const DEFAULT_RANGE_DAYS: u64 = 30;

/// Which dashboard sections the caller may see; hidden sections are returned as zeros.
#[derive(Clone, Copy, Debug)]
pub struct DashboardAccess {
    /// Orders and revenue (`subscriptions:read`).
    pub revenue: bool,
    /// User counts (`users:read`).
    pub users: bool,
    /// Node traffic (`machines:read`).
    pub traffic: bool,
}

/// Builds the admin dashboard.
///
/// Days are calendar days in the panel's local timezone (`TZ`). "Today" and "this month"
/// are compared with the same elapsed span of yesterday and of last month, so a morning
/// view is not measured against a whole day. Tickets and commissions are not tracked by
/// Thorn yet and are always zero.
pub fn get_dashboard(
    state: &AppState,
    query: &DashboardQuery,
    access: DashboardAccess,
    now: DateTime<Local>,
) -> AppResult<DashboardView> {
    let now_ts = now.timestamp();
    let today = now.date_naive();
    let today_start = midnight(today);
    let yesterday_start = midnight(prev_day(today));
    let yesterday_cut = (yesterday_start + (now_ts - today_start)).min(today_start);

    let month_first = today.with_day(1).unwrap_or(today);
    let month_start = midnight(month_first);
    let prev_month_first = prev_day(month_first).with_day(1).unwrap_or(month_first);
    let prev_month_start = midnight(prev_month_first);
    let prev_month_cut = (prev_month_start + (now_ts - month_start)).min(month_start);

    let (range_from, range_to) = parse_range(query, today)?;
    let range_from_ts = midnight(range_from);
    let range_to_ts = midnight(next_day(range_to));

    let mut view = DashboardView::default();

    if access.revenue {
        let since = prev_month_start.min(yesterday_start).min(range_from_ts);
        let (mut today_c, mut yesterday_c, mut month_c, mut prev_month_c) =
            (0i64, 0i64, 0i64, 0i64);
        let mut per_day: BTreeMap<NaiveDate, (i64, u64)> = BTreeMap::new();
        for (paid_at, cents) in state.dashboard.paid_orders_since(since)? {
            if paid_at > now_ts {
                continue;
            }
            if paid_at >= today_start {
                today_c += cents;
            } else if paid_at >= yesterday_start && paid_at < yesterday_cut {
                yesterday_c += cents;
            }
            if paid_at >= month_start {
                month_c += cents;
            } else if paid_at >= prev_month_start && paid_at < prev_month_cut {
                prev_month_c += cents;
            }
            if paid_at >= range_from_ts && paid_at < range_to_ts {
                let entry = per_day.entry(local_date(paid_at)).or_default();
                entry.0 += cents;
                entry.1 += 1;
            }
        }

        let mut day = range_from;
        while day <= range_to {
            let (cents, orders) = per_day.get(&day).copied().unwrap_or_default();
            view.daily_revenue.push(DailyRevenuePoint {
                date: day.format("%Y-%m-%d").to_string(),
                cents,
                orders,
            });
            day = next_day(day);
        }
        view.total_revenue_cents = per_day.values().map(|(c, _)| c).sum();
        view.revenue_orders = per_day.values().map(|(_, n)| n).sum();
        view.avg_order_cents = match view.revenue_orders {
            0 => 0,
            n => view.total_revenue_cents / n as i64,
        };
        view.today_revenue_cents = today_c;
        view.today_revenue_delta_pct = delta_pct(today_c, yesterday_c);
        view.month_revenue_cents = month_c;
        view.month_revenue_delta_pct = delta_pct(month_c, prev_month_c);
    }

    if access.users {
        let (mut month_new, mut prev_month_new) = (0i64, 0i64);
        for created_at in state.dashboard.customer_created_since(prev_month_start)? {
            if created_at >= month_start {
                month_new += 1;
            } else if created_at < prev_month_cut {
                prev_month_new += 1;
            }
        }
        view.month_new_users = month_new as u64;
        view.month_new_users_delta_pct = delta_pct(month_new, prev_month_new);
        view.total_users = state.dashboard.count_customers()?;
        view.active_users = state.dashboard.count_active_subscriptions(now_ts)?;
    }

    if access.traffic {
        let today_key = today.format("%Y-%m-%d").to_string();
        let month_key = month_first.format("%Y-%m-%d").to_string();
        (view.month_upload_bytes, view.month_download_bytes) =
            state.dashboard.traffic_between(&month_key, &today_key)?;
        (view.today_upload_bytes, view.today_download_bytes) =
            state.dashboard.traffic_between(&today_key, &today_key)?;
    }

    Ok(view)
}

fn parse_range(query: &DashboardQuery, today: NaiveDate) -> AppResult<(NaiveDate, NaiveDate)> {
    let parse = |raw: &Option<String>, name: &str| -> AppResult<Option<NaiveDate>> {
        match raw.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => Ok(None),
            Some(s) => NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map(Some)
                .map_err(|_| AppError::bad_request(format!("{name} 应为 YYYY-MM-DD 格式的日期"))),
        }
    };
    let end = parse(&query.end, "end")?.unwrap_or(today);
    let start = parse(&query.start, "start")?.unwrap_or_else(|| {
        end.checked_sub_days(Days::new(DEFAULT_RANGE_DAYS - 1))
            .unwrap_or(end)
    });
    let (start, end) = if start > end {
        (end, start)
    } else {
        (start, end)
    };
    let earliest = end
        .checked_sub_days(Days::new(MAX_RANGE_DAYS - 1))
        .unwrap_or(start);
    Ok((start.max(earliest), end))
}

/// Percentage change from `prev` to `cur`, rounded to one decimal; +100% when starting from 0.
fn delta_pct(cur: i64, prev: i64) -> f64 {
    match (cur, prev) {
        (0, 0) => 0.0,
        (_, 0) => 100.0,
        _ => ((cur - prev) as f64 / prev as f64 * 1000.0).round() / 10.0,
    }
}

/// Unix time of local midnight starting `day` (the first valid instant across a DST gap).
fn midnight(day: NaiveDate) -> i64 {
    let naive = day.and_hms_opt(0, 0, 0).unwrap_or_default();
    Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| {
            Local
                .from_local_datetime(&(naive + chrono::Duration::hours(1)))
                .earliest()
        })
        .map_or_else(|| naive.and_utc().timestamp(), |dt| dt.timestamp())
}

fn local_date(ts: i64) -> NaiveDate {
    Local.timestamp_opt(ts, 0).single().map_or_else(
        || {
            DateTime::from_timestamp(ts, 0)
                .unwrap_or_default()
                .date_naive()
        },
        |dt| dt.date_naive(),
    )
}

fn prev_day(day: NaiveDate) -> NaiveDate {
    day.pred_opt().unwrap_or(day)
}

fn next_day(day: NaiveDate) -> NaiveDate {
    day.succ_opt().unwrap_or(day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_pct_handles_zero_baselines() {
        assert_eq!(delta_pct(0, 0), 0.0);
        assert_eq!(delta_pct(500, 0), 100.0);
        assert_eq!(delta_pct(150, 100), 50.0);
        assert_eq!(delta_pct(50, 100), -50.0);
        assert_eq!(delta_pct(1, 3), -66.7);
    }

    #[test]
    fn range_defaults_swaps_and_caps() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let q = |s: Option<&str>, e: Option<&str>| DashboardQuery {
            start: s.map(Into::into),
            end: e.map(Into::into),
        };
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(
            parse_range(&q(None, None), today).unwrap(),
            (d("2026-11-11"), today)
        );
        assert_eq!(
            parse_range(&q(Some("2026-12-05"), Some("2026-12-01")), today).unwrap(),
            (d("2026-12-01"), d("2026-12-05"))
        );
        assert_eq!(
            parse_range(&q(Some("2020-01-01"), Some("2026-12-10")), today).unwrap(),
            (d("2025-12-10"), today)
        );
        assert!(parse_range(&q(Some("12/01/2026"), None), today).is_err());
    }
}
