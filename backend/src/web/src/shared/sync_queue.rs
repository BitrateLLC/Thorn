//! What the delivery worker still has to bring to the agents.
//!
//! Anything that changes nodes, users, plans or machines only says so here; it does not
//! decide which machine gets which message. `modules::delivery` collects the changes,
//! compares the result with what each agent last received, and sends the difference.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::Notify;

/// Reasons kept for the machine log when many changes are delivered together.
const MAX_REASONS: usize = 3;

#[derive(Debug, Default)]
pub struct PendingSync {
    /// Something changed: compare every connected machine.
    pub changed: bool,
    /// Machines that get their whole state again even if nothing changed, with the reason.
    pub resend: BTreeMap<String, String>,
    reasons: Vec<String>,
    more_reasons: bool,
}

impl PendingSync {
    pub fn is_empty(&self) -> bool {
        !self.changed && self.resend.is_empty()
    }

    fn add_reason(&mut self, reason: String) {
        if self.reasons.contains(&reason) {
            return;
        }
        if self.reasons.len() < MAX_REASONS {
            self.reasons.push(reason);
        } else {
            self.more_reasons = true;
        }
    }

    /// Why this machine is being updated, for its log.
    pub fn reason_for(&self, machine_id: &str) -> String {
        if let Some(reason) = self.resend.get(machine_id) {
            return reason.clone();
        }
        let mut text = self.reasons.join("; ");
        if self.more_reasons {
            text.push_str("; …");
        }
        text
    }
}

#[derive(Default)]
struct Inner {
    pending: Mutex<PendingSync>,
    wake: Notify,
    has_worker: AtomicBool,
    /// Held while changes are delivered, so an older state never overtakes a newer one.
    delivering: tokio::sync::Mutex<()>,
}

#[derive(Clone, Default)]
pub struct SyncQueue {
    inner: Arc<Inner>,
}

impl SyncQueue {
    fn pending(&self) -> MutexGuard<'_, PendingSync> {
        self.inner
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Something that agents may need to know about was saved.
    pub fn changed(&self, reason: impl Into<String>) {
        {
            let mut pending = self.pending();
            pending.changed = true;
            pending.add_reason(reason.into());
        }
        self.inner.wake.notify_one();
    }

    /// This machine needs its whole state, whatever it got before (it just connected, or an
    /// administrator asked for it).
    pub fn resend(&self, machine_id: &str, reason: impl Into<String>) {
        self.pending()
            .resend
            .insert(machine_id.to_string(), reason.into());
        self.inner.wake.notify_one();
    }

    /// Takes everything collected so far.
    pub fn take(&self) -> PendingSync {
        std::mem::take(&mut *self.pending())
    }

    /// Puts changes back that could not be delivered.
    pub fn restore(&self, failed: PendingSync) {
        {
            let mut pending = self.pending();
            pending.changed |= failed.changed;
            pending.more_reasons |= failed.more_reasons;
            for (machine_id, reason) in failed.resend {
                pending.resend.entry(machine_id).or_insert(reason);
            }
            for reason in failed.reasons {
                pending.add_reason(reason);
            }
        }
        self.inner.wake.notify_one();
    }

    /// Waits until something is pending.
    pub async fn wait(&self) {
        self.inner.wake.notified().await;
    }

    pub async fn delivering(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.inner.delivering.lock().await
    }

    /// True for the first caller only: one worker serves the queue.
    pub fn claim_worker(&self) -> bool {
        !self.inner.has_worker.swap(true, Ordering::SeqCst)
    }
}
