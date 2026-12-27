//! Carries out upgrades: one machine first, then a few at a time once one has worked. The
//! first failure stops the rest, so a bad release costs one machine rather than all.

use super::contracts::{JobState, JobView, Reason};
use super::releases::{LATEST_URL, Releases, is_outdated};
use crate::AppState;
use crate::shared::live::Topic;
use crate::shared::ttl_store::random_id;
use chrono::Utc;
use futures_util::future::join_all;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

/// Machines upgraded at the same time once the first has worked.
const AT_ONCE: usize = 5;

struct Job {
    /// Names the request to the agent; anything it says about another id is old news.
    id: String,
    accepted: bool,
    view: JobView,
}

#[derive(Default)]
struct Inner {
    /// Machines whose agent acts on upgrade requests.
    supported: HashSet<String>,
    jobs: HashMap<String, Job>,
    queue: VecDeque<String>,
    working: bool,
}

#[derive(Clone)]
pub struct Upgrades {
    pub releases: Releases,
    /// How long an agent may take to confirm a request.
    pub answer_timeout: Duration,
    /// How long a host may take to upgrade. Longer than the limit it sets itself (8 min).
    pub outcome_timeout: Duration,
    inner: Arc<Mutex<Inner>>,
    /// Bumped whenever an agent reports something.
    reports: Arc<watch::Sender<()>>,
}

impl Default for Upgrades {
    fn default() -> Self {
        Self::new(LATEST_URL)
    }
}

impl Upgrades {
    pub fn new(latest_url: &str) -> Self {
        Self {
            releases: Releases::new(latest_url),
            answer_timeout: Duration::from_secs(20),
            outcome_timeout: Duration::from_secs(600),
            inner: Arc::default(),
            reports: Arc::new(watch::channel(()).0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_supported(&self, machine_id: &str, supported: bool) {
        let mut inner = self.lock();
        if supported {
            inner.supported.insert(machine_id.to_string());
        } else {
            inner.supported.remove(machine_id);
        }
    }

    pub fn is_supported(&self, machine_id: &str) -> bool {
        self.lock().supported.contains(machine_id)
    }

    pub fn job(&self, machine_id: &str) -> Option<JobView> {
        self.lock().jobs.get(machine_id).map(|j| j.view.clone())
    }

    /// Queues the machines that are not already being upgraded.
    pub fn start(&self, state: &AppState, machine_ids: Vec<String>, version: &str) {
        let mut inner = self.lock();
        for machine_id in machine_ids {
            let active = |j: &Job| j.view.state.is_active();
            if inner.jobs.get(&machine_id).is_some_and(active) {
                continue;
            }
            inner.queue.push_back(machine_id.clone());
            inner.jobs.insert(
                machine_id,
                Job {
                    id: random_id(),
                    accepted: false,
                    view: JobView {
                        state: JobState::Queued,
                        version: version.to_string(),
                        reason: None,
                        error: None,
                        at: Utc::now().timestamp(),
                    },
                },
            );
        }
        if !inner.working && !inner.queue.is_empty() {
            inner.working = true;
            tokio::spawn(work(state.clone()));
        }
        drop(inner);
        state.live.changed(Topic::Upgrades);
    }

    /// Takes in an agent's `upgrade_status`.
    pub fn report(
        &self,
        state: &AppState,
        machine_id: &str,
        id: &str,
        status: &str,
        error: Option<String>,
    ) {
        let error = error.map(|e| e.chars().take(1000).collect());
        let outcome = match status {
            "accepted" => None,
            "refused" => Some((JobState::Skipped, Some(Reason::Host), error)),
            "failed" => Some((JobState::Failed, Some(Reason::Host), error)),
            "done" => Some((JobState::Done, None, None)),
            _ => return,
        };
        let is_current = {
            let mut inner = self.lock();
            match inner.jobs.get_mut(machine_id).filter(|j| j.id == id) {
                Some(job) => {
                    job.accepted = true;
                    true
                }
                None => false,
            }
        };
        if !is_current {
            return;
        }
        if let Some((job_state, reason, error)) = outcome {
            self.finish(state, machine_id, id, job_state, reason, error);
        }
        self.reports.send_replace(());
    }

    /// Ends a job, or corrects how it ended: a report may come after the panel gave up.
    fn finish(
        &self,
        state: &AppState,
        machine_id: &str,
        id: &str,
        job_state: JobState,
        reason: Option<Reason>,
        error: Option<String>,
    ) {
        let view = {
            let mut inner = self.lock();
            let Some(job) = inner.jobs.get_mut(machine_id).filter(|j| j.id == id) else {
                return;
            };
            if job.view.state == job_state && job.view.reason == reason {
                return; // The agent repeats its last outcome after a reconnect.
            }
            job.view.state = job_state;
            job.view.reason = reason;
            job.view.error = error;
            job.view.at = Utc::now().timestamp();
            job.view.clone()
        };
        state.live.changed(Topic::Upgrades);
        let version = &view.version;
        let why = match (&view.error, reason) {
            (Some(error), _) => error.clone(),
            (None, Some(Reason::NoAnswer)) => "the agent did not answer".to_string(),
            (None, Some(Reason::Timeout)) => "no outcome reported in time".to_string(),
            _ => String::new(),
        };
        let (event, detail) = match job_state {
            JobState::Done => ("upgrade", format!("upgraded to {version}")),
            JobState::Failed => (
                "upgrade_failed",
                format!("upgrade to {version} failed: {why}"),
            ),
            JobState::Skipped if reason == Some(Reason::Host) => (
                "upgrade_failed",
                format!("upgrade to {version} refused: {why}"),
            ),
            _ => return,
        };
        tracing::info!(event = "agent.upgrade", machine_id = %machine_id, state = ?job_state, detail = %detail);
        state.logs.append(machine_id, event, None, detail);
    }

    /// Waits until `done` holds for the job, for at most `limit`.
    async fn wait_for(
        &self,
        machine_id: &str,
        id: &str,
        limit: Duration,
        done: impl Fn(&Job) -> bool,
    ) -> bool {
        let deadline = Instant::now() + limit;
        let mut reports = self.reports.subscribe();
        loop {
            {
                let inner = self.lock();
                match inner.jobs.get(machine_id).filter(|j| j.id == id) {
                    Some(job) if done(job) => return true,
                    Some(_) => {}
                    None => return true,
                }
            }
            match tokio::time::timeout_at(deadline, reports.changed()).await {
                Ok(Ok(())) => {}
                _ => return false,
            }
        }
    }
}

async fn work(state: AppState) {
    let upgrades = &state.upgrades;
    let mut proven = false;
    loop {
        let batch: Vec<String> = {
            let mut inner = upgrades.lock();
            let n = if proven { AT_ONCE } else { 1 }.min(inner.queue.len());
            if n == 0 {
                inner.working = false;
                return;
            }
            inner.queue.drain(..n).collect()
        };
        let ends = join_all(batch.iter().map(|m| upgrade_one(&state, m))).await;
        proven |= ends.contains(&JobState::Done);
        if ends.contains(&JobState::Failed) {
            let mut inner = upgrades.lock();
            for machine_id in std::mem::take(&mut inner.queue) {
                if let Some(job) = inner.jobs.get_mut(&machine_id) {
                    job.view.state = JobState::Skipped;
                    job.view.reason = Some(Reason::Stopped);
                    job.view.at = Utc::now().timestamp();
                }
            }
            inner.working = false;
            drop(inner);
            state.live.changed(Topic::Upgrades);
            return;
        }
    }
}

/// Upgrades one machine and returns how it ended.
async fn upgrade_one(state: &AppState, machine_id: &str) -> JobState {
    let upgrades = &state.upgrades;
    let (id, version) = {
        let mut inner = upgrades.lock();
        let Some(job) = inner.jobs.get_mut(machine_id) else {
            return JobState::Skipped;
        };
        job.view.state = JobState::Running;
        (job.id.clone(), job.view.version.clone())
    };
    state.live.changed(Topic::Upgrades);
    let end = |job_state, reason| {
        upgrades.finish(state, machine_id, &id, job_state, Some(reason), None);
        job_state
    };

    let installed = match state.machines.get(machine_id) {
        Ok(Some(machine)) => machine.agent_version.unwrap_or_default(),
        _ => return end(JobState::Skipped, Reason::Offline),
    };
    if !state.hub.is_online(machine_id).await {
        return end(JobState::Skipped, Reason::Offline);
    }
    if !upgrades.is_supported(machine_id) {
        return end(JobState::Skipped, Reason::Unsupported);
    }
    if !is_outdated(&installed, &version) {
        return end(JobState::Skipped, Reason::Current);
    }
    if !state.hub.upgrade(machine_id, &id, &version).await {
        return end(JobState::Skipped, Reason::Offline);
    }
    state.logs.append(
        machine_id,
        "upgrade",
        None,
        format!("upgrade from {installed} to {version} requested"),
    );

    let answered = |job: &Job| job.accepted;
    if !upgrades
        .wait_for(machine_id, &id, upgrades.answer_timeout, answered)
        .await
    {
        return end(JobState::Failed, Reason::NoAnswer);
    }
    let ended = |job: &Job| !job.view.state.is_active();
    if !upgrades
        .wait_for(machine_id, &id, upgrades.outcome_timeout, ended)
        .await
    {
        return end(JobState::Failed, Reason::Timeout);
    }
    upgrades
        .job(machine_id)
        .map_or(JobState::Skipped, |j| j.state)
}
