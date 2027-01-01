//! Virtual machines for customers: what is on sale, who has what, and getting it done.
//!
//! The machines live on Proxmox VE clusters. An agent next to each cluster dials in
//! ([`agent`]) and carries out jobs ([`jobs`]). The database says what every instance should
//! be like; [`worker`] compares that with what was last applied and queues the job that
//! brings them together, so nothing gets lost when an agent is away. What someone waits for
//! at a page goes past all that ([`console`]).
//!
//! All tables are in the `idc` schema (`migrations/idc`).

mod abuse;
mod addresses;
mod adopt;
pub mod agent;
mod alarms;
pub mod api_keys;
mod capacity;
pub mod catalog;
mod chores;
mod console;
pub mod contracts;
pub mod controller;
mod disks;
pub mod drift;
mod entities;
mod hourly;
pub mod hub;
pub mod instances;
pub mod jobs;
mod maintenance;
mod meters;
pub mod orders;
mod private;
mod provision;
mod rdns;
mod upgrade;
pub mod worker;

use crate::shared::errors::{AppError, AppResult};
use crate::shared::live::{Live, Topic};
use crate::shared::security::AttemptLimiter;
use crate::shared::tx::{Tx, transaction};
use abuse::Meters;
use alarms::Alarms;
use hub::Hub;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use thorn_data::Database;
use tokio::sync::broadcast;
pub use upgrade::AgentReleases;

#[derive(Clone)]
pub struct Idc {
    db: Database,
    pub hub: Hub,
    live: Live,
    /// Ids of users whose instances changed, for their open pages.
    owners: broadcast::Sender<i64>,
    worker_claimed: Arc<AtomicBool>,
    pub agents: AgentReleases,
    alarms: Arc<Mutex<Alarms>>,
    meters: Arc<Mutex<Meters>>,
    /// Names given to addresses, per user.
    rdns_limiter: AttemptLimiter,
    /// Requests of programs, per key.
    api_limiter: AttemptLimiter,
}

impl Idc {
    pub fn new(db: Database, live: Live) -> Self {
        Self {
            db,
            hub: Hub::default(),
            live,
            owners: broadcast::channel(256).0,
            worker_claimed: Arc::default(),
            agents: AgentReleases::default(),
            alarms: Arc::default(),
            meters: Arc::default(),
            rdns_limiter: AttemptLimiter::new(Duration::from_secs(3600), 30),
            api_limiter: AttemptLimiter::new(Duration::from_secs(60), 120),
        }
    }

    /// Runs `f` in a transaction. An error undoes it.
    fn tx<T>(&self, f: impl FnOnce(&Tx<'_>) -> AppResult<T>) -> AppResult<T> {
        transaction(&self.db, f)
    }

    fn alarms(&self) -> MutexGuard<'_, Alarms> {
        self.alarms.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn meters(&self) -> MutexGuard<'_, Meters> {
        self.meters.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells open pages that something changed; `owner` if it is one of their instances.
    fn changed(&self, owner: Option<i64>) {
        self.live.changed(Topic::Idc);
        if let Some(user_id) = owner {
            let _ = self.owners.send(user_id);
        }
    }

    pub fn watch_owners(&self) -> broadcast::Receiver<i64> {
        self.owners.subscribe()
    }

    /// Users with instances cannot be deleted. Orders not paid yet are cancelled.
    pub fn before_users_go(&self, users: &[i64]) -> AppResult<()> {
        self.tx(|tx| {
            for &user_id in users {
                let mine = tx.count(
                    "SELECT COUNT(*) FROM idc.instances WHERE user_id = ?1",
                    &[user_id.into()],
                )?;
                if mine > 0 {
                    let name = tx.text(
                        "SELECT username FROM users WHERE id = ?1",
                        &[user_id.into()],
                    )?;
                    return Err(AppError::conflict(format!(
                        "用户 {} 还有 {mine} 台云主机，请先删除云主机",
                        name.unwrap_or_default()
                    )));
                }
                tx.run(
                    "UPDATE idc.orders SET status = 'cancelled', updated_at = ?2
                     WHERE user_id = ?1 AND status = 'pending'",
                    &[user_id.into(), now().into()],
                )?;
                api_keys::forget_user(tx, user_id)?;
                meters::forget_user(tx, user_id)?;
            }
            Ok(())
        })
    }

    fn claim_worker(&self) -> bool {
        !self.worker_claimed.swap(true, Ordering::AcqRel)
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
