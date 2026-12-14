use super::contracts::{
    CreateTicketReq, ReplyTicketReq, SetTicketStatusReq, TicketDetailView, TicketMessageView,
    TicketView,
};
use super::repositories::TicketEntity;
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};

/// A user may keep this many tickets that are not closed.
pub const MAX_UNCLOSED_PER_USER: i64 = 5;
const SUBJECT_MAX: usize = 100;
const BODY_MAX: usize = 5000;

fn to_view(t: TicketEntity) -> TicketView {
    TicketView {
        id: t.id,
        user_id: t.user_id,
        username: t.username,
        display_name: t.display_name,
        subject: t.subject,
        status: t.status,
        message_count: t.message_count,
        created_at: t.created_at,
        updated_at: t.updated_at,
    }
}

fn clean_body(raw: &str) -> AppResult<String> {
    let body = raw.trim().to_string();
    if body.is_empty() {
        return Err(AppError::bad_request("请填写内容"));
    }
    if body.chars().count() > BODY_MAX {
        return Err(AppError::bad_request(format!("内容最多 {BODY_MAX} 个字")));
    }
    Ok(body)
}

/// The ticket, which must belong to `owner` when one is given (portal callers).
fn load(state: &AppState, id: i64, owner: Option<i64>) -> AppResult<TicketEntity> {
    match state.tickets.get(id)? {
        Some(t) if owner.is_none_or(|uid| uid == t.user_id) => Ok(t),
        _ => Err(AppError::not_found("工单不存在")),
    }
}

fn detail(state: &AppState, ticket: TicketEntity) -> AppResult<TicketDetailView> {
    let messages = state
        .tickets
        .messages(ticket.id)?
        .into_iter()
        .map(|m| TicketMessageView {
            id: m.id,
            is_staff: m.is_staff,
            author: m.author,
            body: m.body,
            created_at: m.created_at,
        })
        .collect();
    Ok(TicketDetailView {
        ticket: to_view(ticket),
        messages,
    })
}

pub fn list_tickets(
    state: &AppState,
    owner: Option<i64>,
    status: Option<&str>,
) -> AppResult<Vec<TicketView>> {
    let status = status
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");
    if let Some(s) = status
        && !matches!(s, "open" | "answered" | "closed")
    {
        return Err(AppError::bad_request("未知的工单状态"));
    }
    Ok(state
        .tickets
        .list(owner, status)?
        .into_iter()
        .map(to_view)
        .collect())
}

pub fn get_ticket(state: &AppState, id: i64, owner: Option<i64>) -> AppResult<TicketDetailView> {
    let ticket = load(state, id, owner)?;
    detail(state, ticket)
}

pub fn create_ticket(
    state: &AppState,
    user_id: i64,
    req: CreateTicketReq,
) -> AppResult<TicketDetailView> {
    let subject = req.subject.trim().to_string();
    if subject.is_empty() {
        return Err(AppError::bad_request("请填写标题"));
    }
    if subject.chars().count() > SUBJECT_MAX {
        return Err(AppError::bad_request(format!(
            "标题最多 {SUBJECT_MAX} 个字"
        )));
    }
    let body = clean_body(&req.body)?;
    if state.tickets.count_unclosed_by(user_id)? >= MAX_UNCLOSED_PER_USER {
        return Err(AppError::too_many_requests(format!(
            "最多同时保留 {MAX_UNCLOSED_PER_USER} 个未关闭的工单，请先关闭已解决的工单"
        )));
    }
    let id = state.tickets.create(user_id, &subject, &body)?;
    let ticket = load(state, id, None)?;
    tracing::info!(
        event = "ticket.created",
        ticket_id = id,
        user_id,
        "ticket created"
    );
    state.notify.ticket_from_user(&ticket, &body, true);
    detail(state, ticket)
}

/// A reply from the ticket's owner (portal) or from staff (admin). A user reply puts the
/// ticket back in the staff queue; a staff reply marks it answered. Either reopens a
/// closed ticket.
pub async fn reply_ticket(
    state: &AppState,
    id: i64,
    author_id: i64,
    as_staff: bool,
    req: ReplyTicketReq,
) -> AppResult<TicketDetailView> {
    let ticket = load(state, id, (!as_staff).then_some(author_id))?;
    let body = clean_body(&req.body)?;
    let status = if as_staff { "answered" } else { "open" };
    state
        .tickets
        .reply(ticket.id, author_id, as_staff, &body, status)?;
    tracing::info!(
        event = "ticket.replied",
        ticket_id = id,
        staff = as_staff,
        "ticket replied"
    );
    let ticket = load(state, id, None)?;
    if as_staff {
        state.notify.ticket_answered(&ticket, &body).await;
    } else {
        state.notify.ticket_from_user(&ticket, &body, false);
    }
    detail(state, ticket)
}

pub fn set_ticket_status(
    state: &AppState,
    id: i64,
    owner: Option<i64>,
    req: SetTicketStatusReq,
) -> AppResult<TicketDetailView> {
    let ticket = load(state, id, owner)?;
    let status = match req.status.as_str() {
        "closed" => "closed",
        // Owners reopen by replying; staff may reopen directly.
        "open" if owner.is_none() => "open",
        _ => return Err(AppError::bad_request("未知的工单状态")),
    };
    state.tickets.set_status(ticket.id, status)?;
    tracing::info!(
        event = "ticket.status",
        ticket_id = id,
        status,
        "ticket status changed"
    );
    let ticket = load(state, id, None)?;
    detail(state, ticket)
}

pub fn delete_ticket(state: &AppState, id: i64) -> AppResult<()> {
    if !state.tickets.delete(id)? {
        return Err(AppError::not_found("工单不存在"));
    }
    tracing::info!(event = "ticket.deleted", ticket_id = id, "ticket deleted");
    Ok(())
}
