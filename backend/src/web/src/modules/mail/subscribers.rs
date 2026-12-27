//! Unsubscribing from mails to many users. The link in such a mail is all it takes.

use super::contracts::SubscriberView;
use crate::AppState;
use crate::modules::iam::features::mask_email;
use crate::shared::errors::{AppError, AppResult};

fn require(state: &AppState, token: &str) -> AppResult<super::repositories::Subscriber> {
    state
        .mail
        .repo
        .subscriber(token)?
        .ok_or_else(|| AppError::not_found("退订链接无效"))
}

pub fn get(state: &AppState, token: &str) -> AppResult<SubscriberView> {
    let s = require(state, token)?;
    Ok(SubscriberView {
        email: mask_email(&s.email),
        subscribed: !s.opted_out,
    })
}

pub fn set(state: &AppState, token: &str, subscribed: bool) -> AppResult<SubscriberView> {
    let s = require(state, token)?;
    if s.opted_out == subscribed {
        state.mail.repo.set_opted_out(s.user_id, !subscribed)?;
    }
    get(state, token)
}

/// The page a person unsubscribes on.
pub fn page_url(base: &str, token: &str) -> String {
    format!("{base}/unsubscribe/{token}")
}

/// What a mail program calls for its own unsubscribe button (RFC 8058).
pub fn one_click_url(base: &str, token: &str) -> String {
    format!("{base}/api/v1/public/mail/unsubscribe/{token}")
}
