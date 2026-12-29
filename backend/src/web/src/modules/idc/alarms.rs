//! Tells administrators once when something in a cluster goes wrong, and once when it is
//! over.

use super::entities::Cluster;
use crate::AppState;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use thorn_idc_protocol::Report;

const NODE_GRACE: Duration = Duration::from_secs(120);
/// In percent.
const FULL: u64 = 90;
const FULL_NO_MORE: u64 = 85;

type Key = (i64, String);

#[derive(Default)]
pub struct Alarms {
    /// What is wrong since when, and whether that was told.
    open: HashMap<Key, (Instant, bool)>,
}

impl Alarms {
    /// `Some(true)` if it is time to tell of it, `Some(false)` if it is over and was told.
    fn check(&mut self, key: Key, wrong: bool, grace: Duration, now: Instant) -> Option<bool> {
        if !wrong {
            let (_, told) = self.open.remove(&key)?;
            return told.then_some(false);
        }
        let (since, told) = self.open.entry(key).or_insert((now, false));
        if *told || now.duration_since(*since) < grace {
            return None;
        }
        *told = true;
        Some(true)
    }

    fn told(&self, key: &Key) -> bool {
        self.open.get(key).is_some_and(|(_, told)| *told)
    }
}

pub(super) fn look(state: &AppState, cluster: &Cluster, report: &Report) {
    let mut lines = Vec::new();
    let now = Instant::now();
    let mut alarms = state.idc.alarms();
    for node in &report.nodes {
        let key = (cluster.id, format!("node {}", node.name));
        match alarms.check(key, !node.online, NODE_GRACE, now) {
            Some(true) => lines.push((false, format!("节点 {} 离线", node.name))),
            Some(false) => lines.push((true, format!("节点 {} 恢复在线", node.name))),
            None => {}
        }
    }
    for s in report.storages.iter().filter(|s| s.total > 0) {
        // One that all nodes share is one.
        let name = if cluster.is_shared(&s.name) {
            s.name.clone()
        } else {
            format!("{}（{}）", s.name, s.node)
        };
        let key = (cluster.id, format!("storage {name}"));
        let percent = s.used.saturating_mul(100) / s.total;
        // Not over again as soon as a file is deleted.
        let limit = if alarms.told(&key) {
            FULL_NO_MORE
        } else {
            FULL
        };
        match alarms.check(key, percent >= limit, Duration::ZERO, now) {
            Some(true) => lines.push((false, format!("存储 {name} 已用 {percent}%"))),
            Some(false) => lines.push((true, format!("存储 {name} 降到 {percent}%"))),
            None => {}
        }
    }
    drop(alarms);
    for (good, text) in lines {
        state.notify.cluster_alert(good, &cluster.name, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alarm_is_told_once_and_so_is_its_end() {
        let mut alarms = Alarms::default();
        let start = Instant::now();
        let mut at = |secs: u64, wrong: bool| {
            let now = start + Duration::from_secs(secs);
            alarms.check((1, "x".into()), wrong, NODE_GRACE, now)
        };
        assert_eq!(at(0, true), None);
        assert_eq!(at(60, false), None, "it was short");
        assert_eq!(at(100, true), None);
        assert_eq!(at(219, true), None);
        assert_eq!(at(220, true), Some(true));
        assert_eq!(at(500, true), None);
        assert_eq!(at(600, false), Some(false));
        assert_eq!(at(700, false), None);
    }
}
