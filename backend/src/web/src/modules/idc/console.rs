//! What the agent is asked for while someone waits: how busy a machine was, and its screen.
//!
//! A screen takes two WebSockets that meet here. The agent brings its one while the question
//! is being answered; the browser then has a moment to come for it with a ticket that works
//! once. From there on the panel only passes frames through.

use super::contracts::{ConsoleView, MetricsView};
use super::entities::{Instance, Status};
use super::hub::Expected;
use super::instances::Caller;
use super::{Idc, agent, now};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::random_hex;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use thorn_idc_protocol::{Ask, ErrorCode, PanelMessage, Question, Reply, Span};
use tokio::time::{Instant, interval, sleep_until, timeout};

const ANSWER_LIMIT: Duration = Duration::from_secs(20);
/// The agent looks through the whole cluster.
const CLUSTER_ANSWER_LIMIT: Duration = Duration::from_secs(60);
/// How long a browser may take to come for a screen.
const TICKET_LIMIT: Duration = Duration::from_secs(30);
const LONGEST: Duration = Duration::from_secs(4 * 3600);
const SEND_LIMIT: Duration = Duration::from_secs(20);
/// Both sides are pinged and the right to watch is looked at again.
const CHECK_EVERY: Duration = Duration::from_secs(25);
/// Keys, clicks and pasted text are small.
const LARGEST_FROM_BROWSER: usize = 1 << 20;
const MOST_CONSOLES_PER_USER: usize = 5;
const METRICS_FRESH: Duration = Duration::from_secs(30);

/// A screen that waits for its browser.
pub struct Screen {
    socket: WebSocket,
    viewer: Viewer,
    instance_id: String,
    _seat: super::hub::Seat,
}

/// Whoever opened a screen.
#[derive(Clone)]
pub struct Viewer {
    pub principal: AuthPrincipal,
    pub admin: bool,
}

impl Viewer {
    fn caller(&self) -> Caller<'_> {
        let user = &self.principal.user;
        if self.admin {
            Caller::Admin(&user.username)
        } else {
            Caller::Owner(user.id, &user.username)
        }
    }

    /// The machine, if it has a screen this viewer may see.
    fn target(&self, idc: &Idc, id: &str) -> AppResult<Instance> {
        let instance = idc.tx(|tx| self.caller().instance(tx, id))?;
        if !matches!(instance.status, Status::Active) || instance.vmid.is_none() {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        if instance.held || instance.suspended || instance.expired(now()) {
            return Err(AppError::conflict("云主机已停用"));
        }
        if !instance.running {
            return Err(AppError::conflict("云主机没有开机"));
        }
        Ok(instance)
    }

    /// Whether nothing changed since that takes the screen away.
    fn may_go_on(&self, state: &AppState, id: &str) -> bool {
        let right = |p: AuthPrincipal| match self.admin {
            true => p.require_admin("idc:update", "idc"),
            false => p.require_portal("portal:read", "portal"),
        };
        let instance = || state.idc.tx(|tx| self.caller().instance(tx, id));
        self.principal.again(state).and_then(right).is_ok()
            && instance().is_ok_and(|i| !i.held && !i.expired(now()))
    }
}

/// Asks the agent about a machine and waits for what it says.
pub(super) async fn ask(idc: &Idc, instance: &Instance, question: Question) -> AppResult<Reply> {
    ask_as(idc, instance, random_hex(16), question).await
}

/// With an id the caller needs to know.
async fn ask_as(
    idc: &Idc,
    instance: &Instance,
    id: String,
    question: Question,
) -> AppResult<Reply> {
    let vmid = instance
        .vmid
        .ok_or_else(|| AppError::conflict("云主机还没有就绪"))?;
    let ask = Ask {
        id,
        instance: instance.id.clone(),
        vmid: vmid as u32,
        question,
    };
    send(idc, instance.cluster_id, ask, ANSWER_LIMIT).await
}

/// Asks about the cluster as a whole.
pub(super) async fn ask_cluster(
    idc: &Idc,
    cluster_id: i64,
    question: Question,
) -> AppResult<Reply> {
    let ask = Ask {
        id: random_hex(16),
        instance: String::new(),
        vmid: 0,
        question,
    };
    send(idc, cluster_id, ask, CLUSTER_ANSWER_LIMIT).await
}

async fn send(idc: &Idc, cluster_id: i64, ask: Ask, limit: Duration) -> AppResult<Reply> {
    let away = || AppError::conflict("机房暂时连不上，请稍后再试");
    if !idc.hub.is_online(cluster_id) {
        return Err(away());
    }
    let (id, instance) = (ask.id.clone(), ask.instance.clone());
    let answer = idc.hub.ask(cluster_id, id, PanelMessage::Ask(ask));
    match timeout(limit, answer).await {
        Ok(Some(Ok(reply))) => Ok(reply),
        Ok(Some(Err(error))) => {
            tracing::warn!(event = "idc.question_failed", cluster = cluster_id, %instance, code = ?error.code, error = %error.message, "an IDC agent could not answer");
            Err(match error.code {
                ErrorCode::NotFound => AppError::conflict("机房里找不到这台云主机"),
                _ => AppError::conflict("机房没能完成这个请求，请稍后再试"),
            })
        }
        Ok(None) | Err(_) => Err(away()),
    }
}

pub async fn metrics(
    state: &AppState,
    caller: Caller<'_>,
    id: &str,
    span: Span,
) -> AppResult<MetricsView> {
    let idc = &state.idc;
    let instance = idc.tx(|tx| caller.instance(tx, id))?;
    if let Some(points) = idc.hub.recent_metrics(id, span, METRICS_FRESH) {
        return Ok(MetricsView { points });
    }
    match ask(idc, &instance, Question::Metrics { span }).await? {
        Reply::Metrics { points } => {
            idc.hub
                .keep_metrics(id, span, points.clone(), METRICS_FRESH);
            Ok(MetricsView { points })
        }
        _ => Err(AppError::internal("the agent answered something else")),
    }
}

/// Gets the screen of a machine ready for this viewer.
pub async fn open(state: &AppState, viewer: Viewer, id: &str) -> AppResult<ConsoleView> {
    let idc = &state.idc;
    let instance = viewer.target(idc, id)?;
    let seat = idc
        .hub
        .take_seat(viewer.principal.user.id, MOST_CONSOLES_PER_USER)
        .ok_or_else(|| {
            AppError::too_many_requests(format!("最多同时打开 {MOST_CONSOLES_PER_USER} 个控制台"))
        })?;
    let question = random_hex(32);
    let screen = idc.hub.expect_screen(instance.cluster_id, &question);
    let reply = ask_as(idc, &instance, question, Question::Console).await?;
    let Reply::Console { password } = reply else {
        return Err(AppError::internal("the agent answered something else"));
    };
    // The agent connected before it answered, but the two may overtake each other.
    let socket = timeout(SEND_LIMIT, screen)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| AppError::conflict("机房暂时连不上，请稍后再试"))?;
    tracing::info!(event = "idc.console_opened", instance = %id, user = %viewer.principal.user.username, "console opened");
    let ticket = random_hex(32);
    let screen = Screen {
        socket,
        viewer,
        instance_id: id.to_string(),
        _seat: seat,
    };
    idc.hub.offer(ticket.clone(), screen, TICKET_LIMIT);
    Ok(ConsoleView {
        path: format!("{BROWSER_PATH}{ticket}"),
        password: password.0,
    })
}

pub const BROWSER_PATH: &str = "/api/v1/idc/console/";

/// The agent brings a screen.
pub async fn from_agent(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let cluster = agent::authenticate(&state, &headers)?
        .ok_or_else(|| AppError::unauthorized("unknown agent or wrong token"))?;
    let Expected(hand_over) = state
        .idc
        .hub
        .take_expected(cluster.id, &id)
        .ok_or_else(|| AppError::not_found("nobody waits for this"))?;
    Ok(ws.on_upgrade(async move |socket| drop(hand_over.send(socket))))
}

/// The browser comes for it. The ticket is all it takes: a page cannot send headers here.
pub async fn from_browser(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Path(ticket): Path<String>,
) -> AppResult<Response> {
    let screen = state
        .idc
        .hub
        .take_screen(&ticket)
        .ok_or_else(|| AppError::not_found("控制台已失效，请重新打开"))?;
    let ws = ws.max_message_size(LARGEST_FROM_BROWSER);
    Ok(ws.on_upgrade(async move |browser| pass_on(state, screen, browser).await))
}

/// Until one side leaves, the time is up, or the viewer lost the right to watch.
async fn pass_on(state: AppState, screen: Screen, browser: WebSocket) {
    let (mut to_agent, mut from_agent) = screen.socket.split();
    let (mut to_browser, mut from_browser) = browser.split();
    let end = Instant::now() + LONGEST;
    let mut check = interval(CHECK_EVERY);
    check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    check.reset();
    let mut heard = Instant::now();
    loop {
        let sent = tokio::select! {
            frame = from_agent.next() => match frame {
                Some(Ok(Message::Binary(data))) => {
                    timeout(SEND_LIMIT, to_browser.send(Message::Binary(data))).await
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => continue,
            },
            frame = from_browser.next() => {
                heard = Instant::now();
                match frame {
                    Some(Ok(Message::Binary(data))) => {
                        timeout(SEND_LIMIT, to_agent.send(Message::Binary(data))).await
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                    Some(Ok(_)) => continue,
                }
            },
            _ = check.tick() => {
                // A browser answers pings by itself; one that does not is gone.
                let gone = heard.elapsed() > CHECK_EVERY * 3;
                if gone || !screen.viewer.may_go_on(&state, &screen.instance_id) {
                    break;
                }
                let ping = || Message::Ping(Vec::new().into());
                let _ = timeout(SEND_LIMIT, to_agent.send(ping())).await;
                timeout(SEND_LIMIT, to_browser.send(ping())).await
            }
            _ = sleep_until(end) => break,
        };
        if !matches!(sent, Ok(Ok(()))) {
            break;
        }
    }
    let _ = timeout(SEND_LIMIT, to_browser.close()).await;
    let _ = timeout(SEND_LIMIT, to_agent.close()).await;
}
