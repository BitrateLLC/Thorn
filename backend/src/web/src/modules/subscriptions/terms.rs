//! How plans are sold and metered: the price of a number of months, how long a purchase
//! lasts, and when used traffic goes back to zero. Calendar rules follow the panel's time
//! zone (`TZ`).
use crate::shared::errors::{AppError, AppResult};
use chrono::{DateTime, Datelike, Local, Months, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use thorn_data::entities::{SubPlanEntity, UserSubscriptionEntity};

const DAY: i64 = 86_400;
/// The longest term one order can buy.
pub const MAX_MONTHS: i64 = 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillingMode {
    /// `price_cents` buys `duration_days` once (0 = forever).
    #[default]
    Fixed,
    /// `price_cents` is for one month and the buyer picks how many.
    Monthly,
}

/// Orders of at least `months` months cost `percent_off` percent less.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermDiscount {
    pub months: i64,
    pub percent_off: i64,
}

/// When used traffic goes back to zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum TrafficReset {
    #[default]
    None,
    /// At midnight on this day of every month.
    MonthDay(i64),
    /// Every so many days, counted from the purchase.
    Days(i64),
}

impl TrafficReset {
    pub fn from_columns(kind: &str, value: i64) -> Self {
        match kind {
            "month_day" => Self::MonthDay(value),
            "days" => Self::Days(value),
            _ => Self::None,
        }
    }

    pub fn columns(self) -> (&'static str, i64) {
        match self {
            Self::None => ("none", 0),
            Self::MonthDay(day) => ("month_day", day),
            Self::Days(days) => ("days", days),
        }
    }

    /// The first reset after `now` for traffic that starts counting at `now`.
    pub fn first_after(self, now: i64) -> Option<i64> {
        self.first_after_in(&Local, now)
    }

    fn first_after_in<Tz: TimeZone>(self, tz: &Tz, now: i64) -> Option<i64> {
        match self {
            Self::None => None,
            Self::Days(days) => Some(now + days.max(1) * DAY),
            Self::MonthDay(day) => {
                let today = tz.timestamp_opt(now, 0).single()?.date_naive();
                let this_month = today.with_day(day.clamp(1, 28) as u32)?;
                [this_month, this_month + Months::new(1)]
                    .into_iter()
                    .filter_map(|date| midnight(tz, date))
                    .find(|&at| at > now)
            }
        }
    }

    /// The reset following the one due at `due`, skipping any that passed meanwhile.
    pub fn next_after(self, due: i64, now: i64) -> Option<i64> {
        match self {
            Self::Days(days) => {
                let step = days.max(1) * DAY;
                Some(due + ((now - due).max(0) / step + 1) * step)
            }
            _ => self.first_after(now),
        }
    }
}

/// Midnight of `date`, or the first hour that exists when clocks skip it.
fn midnight<Tz: TimeZone>(tz: &Tz, date: NaiveDate) -> Option<i64> {
    (0..3)
        .filter_map(|hour| date.and_hms_opt(hour, 0, 0))
        .find_map(|at| tz.from_local_datetime(&at).earliest())
        .map(|at| at.timestamp())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanBilling {
    pub mode: BillingMode,
    /// The numbers of months offered.
    pub month_options: Vec<i64>,
    /// Whether the buyer may enter another number of months.
    pub custom_months: bool,
    pub discounts: Vec<TermDiscount>,
    pub reset: TrafficReset,
    /// Renewing also clears used traffic, on top of the regular resets.
    pub reset_on_renew: bool,
}

impl PlanBilling {
    pub fn of(plan: &SubPlanEntity) -> Self {
        serde_json::from_str(&plan.billing_json).unwrap_or_default()
    }

    /// Checks the rules and drops those that do not apply to the plan.
    pub fn validated(mut self, price_cents: i64, traffic_limit: Option<u64>) -> AppResult<Self> {
        match self.mode {
            BillingMode::Fixed => {
                self.month_options.clear();
                self.custom_months = false;
                self.discounts.clear();
            }
            BillingMode::Monthly => {
                if price_cents <= 0 {
                    return Err(AppError::bad_request(
                        "按月付费的套餐价格需大于 0，免费套餐请选「一次性」",
                    ));
                }
                let in_range = |m: i64| (1..=MAX_MONTHS).contains(&m);
                if !self.month_options.iter().all(|&m| in_range(m))
                    || !self.discounts.iter().all(|d| in_range(d.months))
                {
                    return Err(AppError::bad_request(format!(
                        "月数需在 1~{MAX_MONTHS} 之间"
                    )));
                }
                self.month_options.sort_unstable();
                self.month_options.dedup();
                if self.month_options.is_empty() {
                    return Err(AppError::bad_request("请至少提供一个购买时长"));
                }
                if self
                    .discounts
                    .iter()
                    .any(|d| !(1..=99).contains(&d.percent_off))
                {
                    return Err(AppError::bad_request("折扣需在 0.1 折到 9.9 折之间"));
                }
                self.discounts.sort_by_key(|d| d.months);
                if self
                    .discounts
                    .windows(2)
                    .any(|w| w[0].months == w[1].months)
                {
                    return Err(AppError::bad_request("同一个月数只能设置一个折扣"));
                }
            }
        }
        match self.reset {
            TrafficReset::MonthDay(day) if !(1..=28).contains(&day) => {
                return Err(AppError::bad_request("重置日期需在 1~28 号之间"));
            }
            TrafficReset::Days(days) if !(1..=3650).contains(&days) => {
                return Err(AppError::bad_request("重置间隔需在 1~3650 天之间"));
            }
            _ => {}
        }
        if traffic_limit.is_none() {
            self.reset = TrafficReset::None;
        }
        self.reset_on_renew &= self.reset != TrafficReset::None;
        Ok(self)
    }

    /// The months an order may buy; 0 for a plan sold for a fixed term.
    pub fn check_months(&self, months: Option<i64>) -> AppResult<i64> {
        let months = months.unwrap_or(0);
        let allowed = match self.mode {
            BillingMode::Fixed => months == 0,
            BillingMode::Monthly => {
                let least = self.month_options.first().copied().unwrap_or(1);
                self.month_options.contains(&months)
                    || (self.custom_months && (least..=MAX_MONTHS).contains(&months))
            }
        };
        if !allowed {
            return Err(AppError::bad_request(
                "套餐不提供这个购买时长，请刷新后重新选择",
            ));
        }
        Ok(months)
    }

    /// What `months` months cost, after the discount for the longest term reached.
    pub fn price(&self, price_cents: i64, months: i64) -> i64 {
        if months <= 0 {
            return price_cents;
        }
        let full = price_cents * months;
        full - full * self.percent_off(months) / 100
    }

    /// The discount an order of this many months reaches; 0 when there is none.
    pub fn percent_off(&self, months: i64) -> i64 {
        self.discounts
            .iter()
            .filter(|d| d.months <= months)
            .max_by_key(|d| d.months)
            .map_or(0, |d| d.percent_off)
    }
}

/// How long a purchase lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Term {
    Months(i64),
    /// 0 = forever.
    Days(i64),
}

impl Term {
    pub fn of_order(months: i64, plan: &SubPlanEntity) -> Self {
        if months > 0 {
            Self::Months(months)
        } else {
            Self::Days(plan.duration_days.max(0))
        }
    }

    pub fn is_forever(self) -> bool {
        self == Self::Days(0)
    }

    fn end_from(self, start: i64) -> Option<i64> {
        self.end_from_in(&Local, start)
    }

    fn end_from_in<Tz: TimeZone>(self, tz: &Tz, start: i64) -> Option<i64> {
        match self {
            Self::Days(0) => None,
            Self::Days(days) => Some(start.saturating_add(days * DAY)),
            Self::Months(months) => Some(
                tz.timestamp_opt(start, 0)
                    .single()
                    .and_then(|at: DateTime<Tz>| at.checked_add_months(Months::new(months as u32)))
                    .map_or(start + months * 30 * DAY, |at| at.timestamp()),
            ),
        }
    }
}

/// The same time of day so many months later.
pub fn add_months(start: i64, months: i64) -> i64 {
    Term::Months(months).end_from(start).unwrap_or(start)
}

/// The first monthly anniversary of `anchor` after `now`.
pub fn next_month(anchor: i64, now: i64) -> i64 {
    (1..)
        .map(|n| add_months(anchor, n))
        .find(|&at| at > now)
        .expect("months go on")
}

/// What a purchase leaves on the subscription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activation {
    pub expires_at: Option<i64>,
    pub traffic_limit: Option<u64>,
    pub clear_usage: bool,
    pub reset: TrafficReset,
    pub next_reset_at: Option<i64>,
}

/// The same plan, not yet expired and not suspended: buying it again continues it.
pub fn continues(held: &UserSubscriptionEntity, plan: &SubPlanEntity, now: i64) -> bool {
    held.plan_id == Some(plan.id)
        && matches!(held.status.as_str(), "active" | "quota_exceeded")
        && held.expires_at.is_none_or(|at| at > now)
}

/// Traffic that comes with `term`. Without resets, a purchase of several months gets all of
/// its monthly traffic at once.
fn traffic_for(plan: &SubPlanEntity, billing: &PlanBilling, term: Term) -> Option<u64> {
    let limit = plan.traffic_limit_bytes.filter(|&v| v > 0)?;
    Some(match term {
        Term::Months(months) if billing.reset == TrafficReset::None => {
            limit.saturating_mul(months as u64).min(i64::MAX as u64)
        }
        _ => limit,
    })
}

/// Time is added to what is left of the same plan.
fn extended(
    held: Option<&UserSubscriptionEntity>,
    plan: &SubPlanEntity,
    term: Term,
    now: i64,
) -> Option<i64> {
    let start = held
        .filter(|h| h.plan_id == Some(plan.id))
        .and_then(|h| h.expires_at)
        .map_or(now, |at| at.max(now));
    term.end_from(start)
}

fn next_reset(
    continued: Option<&UserSubscriptionEntity>,
    reset: TrafficReset,
    clear_usage: bool,
    now: i64,
) -> Option<i64> {
    continued
        .filter(|h| TrafficReset::from_columns(&h.reset_kind, h.reset_value) == reset)
        // Counting days starts over when the traffic does.
        .filter(|_| !(clear_usage && matches!(reset, TrafficReset::Days(_))))
        .and_then(|h| h.next_reset_at)
        .filter(|&at| at > now)
        .or_else(|| reset.first_after(now))
}

/// A paid (or free) order. Renewing a plan whose traffic resets only adds time, unless the
/// plan says otherwise; renewing one that never resets adds its traffic to what is left.
pub fn purchase(
    held: Option<&UserSubscriptionEntity>,
    plan: &SubPlanEntity,
    term: Term,
    now: i64,
) -> Activation {
    let billing = PlanBilling::of(plan);
    let bought = traffic_for(plan, &billing, term);
    let continued = held.filter(|h| continues(h, plan, now));
    // An endless subscription stays endless whatever is bought on top.
    let expires_at = match continued {
        Some(h) if h.expires_at.is_none() => None,
        _ => extended(held, plan, term, now),
    };
    let (traffic_limit, clear_usage) = match continued {
        None => (bought, true),
        Some(h) if billing.reset == TrafficReset::None => {
            let left = h.traffic_limit_bytes.map_or(0, |l| {
                l.saturating_sub(h.used_up.saturating_add(h.used_down))
            });
            let total = bought.map(|b| b.saturating_add(left).min(i64::MAX as u64));
            (total, true)
        }
        Some(h) => (bought, billing.reset_on_renew || h.reset_kind == "none"),
    };
    Activation {
        expires_at,
        traffic_limit,
        clear_usage,
        reset: billing.reset,
        next_reset_at: next_reset(continued, billing.reset, clear_usage, now),
    }
}

/// A subscription handed out by an administrator, who decides about the used traffic.
pub fn grant(
    held: Option<&UserSubscriptionEntity>,
    plan: &SubPlanEntity,
    term: Term,
    traffic_override: Option<u64>,
    clear_usage: bool,
    now: i64,
) -> Activation {
    let billing = PlanBilling::of(plan);
    let continued = held.filter(|h| continues(h, plan, now));
    let clear_usage = clear_usage || continued.is_none_or(|h| h.status != "active");
    let traffic_limit = traffic_override.or_else(|| {
        let limit = traffic_for(plan, &billing, term)?;
        // Traffic bought earlier on top of the plan's own is kept with the usage.
        let kept = continued.filter(|_| !clear_usage);
        Some(limit.max(kept.and_then(|h| h.traffic_limit_bytes).unwrap_or(0)))
    });
    Activation {
        expires_at: extended(held, plan, term, now),
        traffic_limit,
        clear_usage,
        reset: billing.reset,
        next_reset_at: next_reset(continued, billing.reset, clear_usage, now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    const NOW: i64 = 1_800_000_000;
    const TB: u64 = 1 << 40;

    fn monthly() -> PlanBilling {
        PlanBilling {
            mode: BillingMode::Monthly,
            month_options: vec![1, 3, 6, 12],
            custom_months: true,
            discounts: vec![
                TermDiscount {
                    months: 6,
                    percent_off: 10,
                },
                TermDiscount {
                    months: 12,
                    percent_off: 20,
                },
            ],
            ..Default::default()
        }
    }

    fn plan(billing: &PlanBilling, duration_days: i64) -> SubPlanEntity {
        SubPlanEntity {
            id: 1,
            slug: "p".into(),
            name: "P".into(),
            description: String::new(),
            price_cents: 1000,
            currency: "CNY".into(),
            duration_days,
            traffic_limit_bytes: Some(10 * TB),
            speed_limit_bps: None,
            device_limit: None,
            endpoint_ids_json: "[]".into(),
            visible: true,
            enabled: true,
            sort_order: 0,
            created_at: 0,
            updated_at: 0,
            billing_json: serde_json::to_string(billing).unwrap(),
        }
    }

    fn held(reset: TrafficReset, expires_at: Option<i64>, used: u64) -> UserSubscriptionEntity {
        let (kind, value) = reset.columns();
        UserSubscriptionEntity {
            id: 1,
            user_id: 1,
            plan_id: Some(1),
            status: "active".into(),
            sub_token: String::new(),
            proxy_uuid: String::new(),
            proxy_password: String::new(),
            ss2022_key_16: String::new(),
            ss2022_key_32: String::new(),
            traffic_limit_bytes: Some(10 * TB),
            used_up: 0,
            used_down: used,
            speed_limit_bps: None,
            device_limit: None,
            started_at: 0,
            expires_at,
            created_at: 0,
            updated_at: 0,
            reset_kind: kind.into(),
            reset_value: value,
            next_reset_at: reset.first_after(NOW - DAY),
        }
    }

    fn ts(text: &str) -> i64 {
        DateTime::parse_from_rfc3339(text).unwrap().timestamp()
    }

    #[test]
    fn longer_terms_use_the_highest_discount_reached() {
        let b = monthly();
        assert_eq!(b.price(1000, 1), 1000);
        assert_eq!(b.price(1000, 5), 5000);
        assert_eq!(b.price(1000, 6), 5400);
        assert_eq!(b.price(1000, 8), 7200);
        assert_eq!(b.price(1000, 12), 9600);
        assert_eq!(b.price(1000, 24), 19_200);
        assert_eq!(PlanBilling::default().price(1000, 0), 1000);
    }

    #[test]
    fn only_offered_months_can_be_bought() {
        let mut b = monthly();
        assert_eq!(b.check_months(Some(2)).unwrap(), 2);
        assert!(b.check_months(Some(MAX_MONTHS + 1)).is_err());
        assert!(b.check_months(None).is_err());
        b.month_options = vec![3, 12];
        assert!(b.check_months(Some(2)).is_err(), "below the shortest offer");
        b.custom_months = false;
        assert!(b.check_months(Some(4)).is_err());
        assert_eq!(b.check_months(Some(12)).unwrap(), 12);
        assert_eq!(PlanBilling::default().check_months(None).unwrap(), 0);
        assert!(PlanBilling::default().check_months(Some(1)).is_err());
    }

    #[test]
    fn rules_are_validated_and_trimmed() {
        assert!(monthly().validated(0, None).is_err(), "free by the month");
        let mut b = monthly();
        b.discounts.push(TermDiscount {
            months: 6,
            percent_off: 30,
        });
        assert!(
            b.validated(1000, None).is_err(),
            "two discounts for 6 months"
        );
        let mut b = monthly();
        b.reset = TrafficReset::MonthDay(31);
        assert!(b.clone().validated(1000, Some(1)).is_err());
        b.reset = TrafficReset::MonthDay(1);
        let unlimited = b.clone().validated(1000, None).unwrap();
        assert_eq!(unlimited.reset, TrafficReset::None);
        b.mode = BillingMode::Fixed;
        let fixed = b.validated(1000, Some(1)).unwrap();
        assert!(fixed.discounts.is_empty() && fixed.month_options.is_empty());
        assert_eq!(fixed.reset, TrafficReset::MonthDay(1));
    }

    #[test]
    fn stored_rules_survive_a_round_trip_and_old_plans_have_none() {
        let mut b = monthly();
        b.reset = TrafficReset::Days(30);
        let text = serde_json::to_string(&b).unwrap();
        assert!(
            text.contains(r#""reset":{"kind":"days","value":30}"#),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<PlanBilling>(&text).unwrap(), b);
        assert_eq!(
            serde_json::from_str::<PlanBilling>("{}").unwrap(),
            PlanBilling::default()
        );
    }

    #[test]
    fn resets_follow_the_calendar_or_the_purchase() {
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        let first = |day, now: &str| TrafficReset::MonthDay(day).first_after_in(&tz, ts(now));
        assert_eq!(
            first(1, "2026-12-23T15:00:00+08:00"),
            Some(ts("2027-01-01T00:00:00+08:00"))
        );
        assert_eq!(
            first(1, "2027-01-01T00:00:00+08:00"),
            Some(ts("2027-02-01T00:00:00+08:00")),
            "a reset is never due again at once"
        );
        assert_eq!(
            first(15, "2026-12-31T20:00:00Z"),
            Some(ts("2027-01-15T00:00:00+08:00")),
            "already January in the panel's time zone"
        );
        let every_30 = TrafficReset::Days(30);
        assert_eq!(every_30.first_after(NOW), Some(NOW + 30 * DAY));
        assert_eq!(every_30.next_after(NOW, NOW + 5), Some(NOW + 30 * DAY));
        assert_eq!(
            every_30.next_after(NOW, NOW + 70 * DAY),
            Some(NOW + 90 * DAY)
        );
    }

    #[test]
    fn months_end_on_the_calendar_day() {
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        let end = |n, from: &str| Term::Months(n).end_from_in(&tz, ts(from));
        assert_eq!(
            end(2, "2026-12-23T15:00:00+08:00"),
            Some(ts("2027-02-23T15:00:00+08:00"))
        );
        assert_eq!(
            end(1, "2027-01-31T15:00:00+08:00"),
            Some(ts("2027-02-28T15:00:00+08:00"))
        );
        assert_eq!(Term::Days(0).end_from(NOW), None);
    }

    #[test]
    fn renewing_a_plan_that_resets_only_adds_time() {
        let mut b = monthly();
        b.reset = TrafficReset::MonthDay(1);
        let end = NOW + 10 * DAY;
        let h = held(b.reset, Some(end), 4 * TB);
        let a = purchase(Some(&h), &plan(&b, 0), Term::Months(1), NOW);
        assert_eq!(a.expires_at, Term::Months(1).end_from(end));
        assert_eq!((a.traffic_limit, a.clear_usage), (Some(10 * TB), false));
        assert_eq!(a.next_reset_at, h.next_reset_at);

        b.reset_on_renew = true;
        assert!(purchase(Some(&h), &plan(&b, 0), Term::Months(1), NOW).clear_usage);

        b.reset = TrafficReset::Days(30);
        let h = held(b.reset, Some(end), 4 * TB);
        let a = purchase(Some(&h), &plan(&b, 0), Term::Months(1), NOW);
        assert_eq!(a.next_reset_at, Some(NOW + 30 * DAY), "a new cycle");
    }

    #[test]
    fn traffic_that_never_resets_adds_up() {
        let package = plan(&PlanBilling::default(), 0);
        let mut h = held(TrafficReset::None, None, 7 * TB);
        let a = purchase(Some(&h), &package, Term::Days(0), NOW);
        assert_eq!((a.traffic_limit, a.clear_usage), (Some(13 * TB), true));
        assert_eq!((a.expires_at, a.next_reset_at), (None, None));

        h.status = "quota_exceeded".into();
        h.used_down = 11 * TB;
        let a = purchase(Some(&h), &package, Term::Days(0), NOW);
        assert_eq!(a.traffic_limit, Some(10 * TB));

        // Expired traffic is gone, and so is that of another plan.
        let h = held(TrafficReset::None, Some(NOW - 1), 0);
        let a = purchase(Some(&h), &package, Term::Days(30), NOW);
        assert_eq!(a.traffic_limit, Some(10 * TB));
        assert_eq!(a.expires_at, Some(NOW + 30 * DAY));
        let mut h = held(TrafficReset::None, None, 0);
        h.plan_id = Some(2);
        let a = purchase(Some(&h), &package, Term::Days(30), NOW);
        assert_eq!(a.traffic_limit, Some(10 * TB));
        assert_eq!(a.expires_at, Some(NOW + 30 * DAY));

        // Several months without resets get all of their traffic at once.
        let a = purchase(None, &plan(&monthly(), 0), Term::Months(3), NOW);
        assert_eq!(a.traffic_limit, Some(30 * TB));
    }

    #[test]
    fn an_endless_subscription_is_never_shortened() {
        let h = held(TrafficReset::None, None, 0);
        let a = purchase(Some(&h), &plan(&monthly(), 0), Term::Months(1), NOW);
        assert_eq!(a.expires_at, None);
    }

    #[test]
    fn grants_leave_usage_to_the_administrator() {
        let p = plan(&PlanBilling::default(), 30);
        let mut h = held(TrafficReset::None, Some(NOW + DAY), TB);
        h.traffic_limit_bytes = Some(13 * TB);
        let keep = grant(Some(&h), &p, Term::Days(30), None, false, NOW);
        assert_eq!(
            (keep.traffic_limit, keep.clear_usage),
            (Some(13 * TB), false)
        );
        assert_eq!(keep.expires_at, Some(NOW + 31 * DAY));
        let clear = grant(Some(&h), &p, Term::Days(30), None, true, NOW);
        assert_eq!(
            (clear.traffic_limit, clear.clear_usage),
            (Some(10 * TB), true)
        );
        let custom = grant(Some(&h), &p, Term::Days(30), Some(TB), false, NOW);
        assert_eq!(custom.traffic_limit, Some(TB));
    }
}
