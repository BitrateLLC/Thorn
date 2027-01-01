//! Notices machines that are busy for so long that the others on their node suffer, tells
//! administrators, and slows them down if the settings say so.

use super::contracts::IdcSettings;
use super::entities::{Abuse, Instance, require_instance};
use super::{jobs, now};
use crate::AppState;
use crate::shared::errors::AppResult;
use crate::shared::tx::{Tx, json};
use std::collections::HashMap;

/// Without a word from the agent for so long, measuring starts over.
const GAP_SECS: i64 = 600;

/// What each machine did since measuring began. In memory only: after a restart of the panel
/// it takes a little longer until something is noticed.
#[derive(Default)]
pub struct Meters(HashMap<String, Meter>);

struct Meter {
    from: i64,
    last: i64,
    /// Share of its cores, times seconds.
    cpu: f64,
    sent: i64,
}

/// The average of a whole spell.
#[derive(Debug, PartialEq)]
pub(super) struct Load {
    cpu_percent: f64,
    mbps: f64,
}

impl Meters {
    /// `sent` is what it sent since the last call. The answer comes once in `spell` seconds.
    fn add(&mut self, id: &str, at: i64, cpu: f64, sent: i64, spell: i64) -> Option<Load> {
        let fresh = Meter {
            from: at,
            last: at,
            cpu: 0.0,
            sent: 0,
        };
        let Some(meter) = self.0.get_mut(id).filter(|m| at - m.last <= GAP_SECS) else {
            self.0.retain(|_, m| at - m.last <= GAP_SECS);
            self.0.insert(id.to_string(), fresh);
            return None;
        };
        meter.cpu += cpu * (at - meter.last) as f64;
        meter.sent += sent;
        meter.last = at;
        let secs = at - meter.from;
        if secs < spell.max(1) {
            return None;
        }
        let load = Load {
            cpu_percent: meter.cpu / secs as f64 * 100.0,
            mbps: meter.sent as f64 * 8.0 / 1e6 / secs as f64,
        };
        *meter = fresh;
        Some(load)
    }

    fn forget(&mut self, id: &str) {
        self.0.remove(id);
    }
}

/// What a report says about a machine.
pub(super) struct Seen {
    pub running: bool,
    pub cpu: f64,
    pub sent: i64,
}

/// What changed about a machine.
pub(super) enum Verdict {
    /// What to tell administrators.
    Busy(String),
    Calm,
}

/// Measures, and writes down if a machine became too busy or calmed down.
pub(super) fn look(
    tx: &Tx<'_>,
    settings: &IdcSettings,
    meters: &mut Meters,
    instance: &Instance,
    seen: &Seen,
) -> AppResult<Option<Verdict>> {
    let watched = settings.abuse_cpu_percent > 0 || settings.abuse_mbps > 0;
    let load = if !seen.running || !watched || instance.abuse_exempt {
        meters.forget(&instance.id);
        Load {
            cpu_percent: 0.0,
            mbps: 0.0,
        }
    } else {
        let spell = settings.abuse_minutes * 60;
        match meters.add(&instance.id, now(), seen.cpu, seen.sent, spell) {
            Some(load) => load,
            None => return Ok(None),
        }
    };
    let over = |limit: i64, is: f64| limit > 0 && is >= limit as f64;
    let cpu = over(settings.abuse_cpu_percent, load.cpu_percent);
    let traffic = over(settings.abuse_mbps, load.mbps);
    match &instance.abuse {
        // That is for an administrator to end.
        Some(known) if known.slowed => Ok(None),
        Some(_) if !cpu && !traffic => {
            write(tx, &instance.id, None)?;
            Ok(Some(Verdict::Calm))
        }
        None if cpu || traffic => {
            let abuse = Abuse {
                cpu,
                traffic,
                since: now(),
                slowed: settings.abuse_slow,
            };
            write(tx, &instance.id, Some(&abuse))?;
            let mut what = Vec::new();
            what.extend(cpu.then(|| format!("CPU 平均 {:.0}%", load.cpu_percent)));
            what.extend(traffic.then(|| format!("上行平均 {:.0} Mbps", load.mbps)));
            let slowed = if settings.abuse_slow {
                "，已自动限速"
            } else {
                ""
            };
            Ok(Some(Verdict::Busy(format!(
                "最近 {} 分钟占用过高：{}{slowed}",
                settings.abuse_minutes,
                what.join("，"),
            ))))
        }
        _ => Ok(None),
    }
}

fn write(tx: &Tx<'_>, id: &str, abuse: Option<&Abuse>) -> AppResult<()> {
    tx.run(
        "UPDATE idc.instances SET abuse_json = ?2, retry_at = NULL, updated_at = ?3
         WHERE id = ?1",
        &[id.into(), json(&abuse), now().into()],
    )?;
    Ok(())
}

/// An administrator slows a machine down, or lets it run as it was sold.
pub fn set_slowed(state: &AppState, id: &str, slowed: bool) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        let known = instance.abuse.as_ref();
        let abuse = slowed.then(|| Abuse {
            cpu: known.is_none_or(|a| a.cpu),
            traffic: known.is_none_or(|a| a.traffic),
            since: known.map_or_else(now, |a| a.since),
            slowed: true,
        });
        write(tx, id, abuse.as_ref())?;
        Ok(instance.user_id)
    })?;
    state.idc.meters().forget(id);
    jobs::reconcile(state, id)?;
    state.idc.changed(Some(owner));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_burst_is_no_abuse() {
        let mut meters = Meters::default();
        let mut add = |at, cpu, sent| meters.add("i", at, cpu, sent, 3600);
        assert_eq!(
            add(0, 1.0, 5_000_000_000),
            None,
            "nothing to compare it with"
        );
        for minute in 1..60 {
            let cpu = if minute <= 6 { 1.0 } else { 0.0 };
            assert_eq!(add(minute * 60, cpu, 7_500_000), None);
        }
        let load = add(3600, 0.0, 7_500_000).unwrap();
        assert!((load.cpu_percent - 10.0).abs() < 0.01, "{load:?}");
        assert!((load.mbps - 1.0).abs() < 0.01, "{load:?}");
        assert_eq!(add(3660, 1.0, 0), None, "the next spell");
        // The agent was away: what happened meanwhile is not known.
        assert_eq!(add(9000, 1.0, i64::MAX / 2), None);
        assert_eq!(add(9060, 1.0, 0), None);
    }
}
