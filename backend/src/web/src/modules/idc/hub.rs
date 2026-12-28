//! The agents that are connected right now, and what is asked of them.

use super::console::Screen;
use axum::extract::ws::WebSocket;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use thorn_idc_protocol::{JobError, PanelMessage, Point, Reply, Span};
use tokio::sync::{mpsc, oneshot};

struct Session {
    id: u64,
    /// Dropping it ends the connection.
    outbox: mpsc::UnboundedSender<PanelMessage>,
}

type Outcome = Result<Reply, JobError>;

/// Where the screen an agent brings is waited for.
pub struct Expected(pub oneshot::Sender<WebSocket>);

#[derive(Clone, Default)]
pub struct Hub {
    next_id: Arc<AtomicU64>,
    /// By cluster.
    sessions: Arc<Mutex<HashMap<i64, Session>>>,
    waiting: Arc<Mutex<Waiting>>,
}

#[derive(Default)]
struct Waiting {
    /// Questions without an answer yet, with the cluster that was asked.
    answers: HashMap<String, (i64, oneshot::Sender<Outcome>)>,
    /// Screens an agent was asked for, by question.
    expected: HashMap<String, (i64, Expected)>,
    /// Screens a browser may come for, by ticket.
    screens: HashMap<String, Screen>,
    /// Open consoles by user.
    seats: HashMap<i64, usize>,
    metrics: HashMap<(String, Span), (Instant, Vec<Point>)>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One of the few consoles a user may have open; free again once dropped.
pub struct Seat {
    waiting: Arc<Mutex<Waiting>>,
    user_id: i64,
}

impl Drop for Seat {
    fn drop(&mut self) {
        let seats = &mut lock(&self.waiting).seats;
        if let Some(taken) = seats.get_mut(&self.user_id) {
            *taken -= 1;
            if *taken == 0 {
                seats.remove(&self.user_id);
            }
        }
    }
}

/// Forgets a question, whether it was answered or nobody waits any more.
struct Forget<'a>(&'a Hub, String);

impl Drop for Forget<'_> {
    fn drop(&mut self) {
        let mut waiting = lock(&self.0.waiting);
        waiting.answers.remove(&self.1);
        waiting.expected.remove(&self.1);
    }
}

impl Hub {
    /// Takes the place of an older connection, which ends.
    pub fn register(&self, cluster_id: i64) -> (u64, mpsc::UnboundedReceiver<PanelMessage>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (outbox, messages) = mpsc::unbounded_channel();
        lock(&self.sessions).insert(cluster_id, Session { id, outbox });
        (id, messages)
    }

    /// True if this was still the current connection.
    pub fn unregister(&self, cluster_id: i64, session_id: u64) -> bool {
        let mut sessions = lock(&self.sessions);
        let current = sessions
            .get(&cluster_id)
            .is_some_and(|s| s.id == session_id);
        if current {
            sessions.remove(&cluster_id);
        }
        current
    }

    pub fn disconnect(&self, cluster_id: i64) {
        lock(&self.sessions).remove(&cluster_id);
    }

    pub fn is_online(&self, cluster_id: i64) -> bool {
        lock(&self.sessions).contains_key(&cluster_id)
    }

    /// Without a connection the message is dropped: open jobs are sent again when the agent
    /// comes back.
    pub fn send(&self, cluster_id: i64, message: PanelMessage) {
        if let Some(session) = lock(&self.sessions).get(&cluster_id) {
            let _ = session.outbox.send(message);
        }
    }

    /// Sends a question and waits for its answer, as long as the caller likes to.
    pub(super) async fn ask(
        &self,
        cluster_id: i64,
        id: String,
        question: PanelMessage,
    ) -> Option<Outcome> {
        let (sender, answer) = oneshot::channel();
        lock(&self.waiting)
            .answers
            .insert(id.clone(), (cluster_id, sender));
        let _forget = Forget(self, id);
        self.send(cluster_id, question);
        answer.await.ok()
    }

    /// Only the agent that was asked can answer.
    pub(super) fn answer(&self, cluster_id: i64, id: &str, outcome: Outcome) {
        let mut waiting = lock(&self.waiting);
        if waiting.answers.get(id).is_some_and(|a| a.0 == cluster_id)
            && let Some((_, sender)) = waiting.answers.remove(id)
        {
            let _ = sender.send(outcome);
        }
    }

    /// Waits for the screen an agent brings for this question.
    pub(super) fn expect_screen(
        &self,
        cluster_id: i64,
        id: &str,
    ) -> impl Future<Output = Option<WebSocket>> + use<> {
        let (sender, screen) = oneshot::channel();
        lock(&self.waiting)
            .expected
            .insert(id.to_string(), (cluster_id, Expected(sender)));
        async move { screen.await.ok() }
    }

    pub(super) fn take_expected(&self, cluster_id: i64, id: &str) -> Option<Expected> {
        let expected = &mut lock(&self.waiting).expected;
        if expected.get(id)?.0 != cluster_id {
            return None;
        }
        expected.remove(id).map(|(_, e)| e)
    }

    /// Keeps a screen until a browser comes with the ticket, but not for long.
    pub(super) fn offer(&self, ticket: String, screen: Screen, limit: Duration) {
        lock(&self.waiting).screens.insert(ticket.clone(), screen);
        let hub = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(limit).await;
            drop(hub.take_screen(&ticket));
        });
    }

    pub(super) fn take_screen(&self, ticket: &str) -> Option<Screen> {
        lock(&self.waiting).screens.remove(ticket)
    }

    pub(super) fn take_seat(&self, user_id: i64, most: usize) -> Option<Seat> {
        let mut waiting = lock(&self.waiting);
        let taken = waiting.seats.entry(user_id).or_default();
        if *taken >= most {
            return None;
        }
        *taken += 1;
        Some(Seat {
            waiting: self.waiting.clone(),
            user_id,
        })
    }

    pub(super) fn recent_metrics(
        &self,
        id: &str,
        span: Span,
        fresh: Duration,
    ) -> Option<Vec<Point>> {
        let waiting = lock(&self.waiting);
        let (at, points) = waiting.metrics.get(&(id.to_string(), span))?;
        (at.elapsed() < fresh).then(|| points.clone())
    }

    pub(super) fn keep_metrics(&self, id: &str, span: Span, points: Vec<Point>, fresh: Duration) {
        let metrics = &mut lock(&self.waiting).metrics;
        metrics.retain(|_, (at, _)| at.elapsed() < fresh);
        metrics.insert((id.to_string(), span), (Instant::now(), points));
    }
}
