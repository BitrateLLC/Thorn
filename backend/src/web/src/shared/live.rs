//! Tells open admin pages that something they show has changed, so they need not keep
//! asking. Only what kind of thing changed is passed on; the page then reads it through the
//! ordinary endpoints, which check what the user may see.
//!
//! The repositories report their writes and [`super::agent_hub`] who is connected. A
//! subscriber that is slow or busy misses nothing: it learns what changed since it last
//! looked, however often that was.

use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Topic {
    /// A machine was edited, connected or disconnected, or its desired state moved on.
    Machines,
    /// An agent reported its load, traffic and the state of its nodes.
    Metrics,
    Nodes,
    Logs,
    Upgrades,
    /// Virtual machines, their jobs, and what their hosts report.
    Idc,
}

impl Topic {
    const ALL: [Self; 6] = [
        Self::Machines,
        Self::Metrics,
        Self::Nodes,
        Self::Logs,
        Self::Upgrades,
        Self::Idc,
    ];

    /// A subscriber hears about a topic at most this often. Reports arrive all the time once
    /// there are many machines.
    fn gap(self) -> Duration {
        match self {
            Self::Metrics => Duration::from_secs(5),
            _ => Duration::from_secs(1),
        }
    }
}

/// How many changes there were, by topic.
type Counts = [u64; Topic::ALL.len()];

#[derive(Clone)]
pub struct Live {
    counts: Arc<watch::Sender<Counts>>,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            counts: Arc::new(watch::channel(Counts::default()).0),
        }
    }
}

impl Live {
    /// Call it once the change can be read.
    pub fn changed(&self, topic: Topic) {
        self.counts
            .send_modify(|counts| counts[topic as usize] += 1);
    }

    pub fn subscribe(&self) -> Changes {
        let counts = self.counts.subscribe();
        let told = *counts.borrow();
        Changes {
            counts,
            told,
            next_at: [Instant::now(); Topic::ALL.len()],
        }
    }
}

pub struct Changes {
    counts: watch::Receiver<Counts>,
    /// The counts when each topic was last passed on.
    told: Counts,
    next_at: [Instant; Topic::ALL.len()],
}

impl Changes {
    /// The topics with changes; waits while there are none. `None` once the panel stops.
    pub async fn next(&mut self) -> Option<Vec<Topic>> {
        loop {
            let counts = *self.counts.borrow_and_update();
            let now = Instant::now();
            let (due, later): (Vec<Topic>, Vec<Topic>) = Topic::ALL
                .into_iter()
                .filter(|t| counts[*t as usize] != self.told[*t as usize])
                .partition(|t| self.next_at[*t as usize] <= now);
            if !due.is_empty() {
                for topic in &due {
                    self.told[*topic as usize] = counts[*topic as usize];
                    self.next_at[*topic as usize] = now + topic.gap();
                }
                return Some(due);
            }
            let next_at = later.iter().map(|t| self.next_at[*t as usize]).min();
            tokio::select! {
                changed = self.counts.changed() => changed.ok()?,
                () = async { tokio::time::sleep_until(next_at.unwrap_or(now)).await },
                    if next_at.is_some() => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn bursts_become_one_message_and_nothing_is_missed() {
        let live = Live::default();
        live.changed(Topic::Nodes); // before anyone listened
        let mut changes = live.subscribe();
        for _ in 0..100 {
            live.changed(Topic::Machines);
            live.changed(Topic::Metrics);
        }
        let started = Instant::now();
        assert_eq!(
            changes.next().await,
            Some(vec![Topic::Machines, Topic::Metrics])
        );
        assert_eq!(started.elapsed(), Duration::ZERO);

        // Reports wait for their turn and do not hold up the rest.
        live.changed(Topic::Metrics);
        live.changed(Topic::Logs);
        assert_eq!(changes.next().await, Some(vec![Topic::Logs]));
        live.changed(Topic::Machines);
        assert_eq!(changes.next().await, Some(vec![Topic::Machines]));
        assert_eq!(started.elapsed().as_secs(), 1);
        assert_eq!(changes.next().await, Some(vec![Topic::Metrics]));
        assert_eq!(started.elapsed().as_secs(), 5);
        let quiet = tokio::time::timeout(Duration::from_secs(60), changes.next());
        assert!(quiet.await.is_err());
    }
}
