//! Sends campaigns in the background, one mail at a time and no faster than each allows.
//! All of its state is in the database, so a restart goes on where it stopped.

use super::contracts::{MailContent, MailFormat};
use super::outbox::{MAIL_IS_OFF, compose};
use super::render;
use super::repositories::{QueuedMail, RunningCampaign};
use super::subscribers::{one_click_url, page_url};
use crate::AppState;
use crate::modules::notify::mailer;
use crate::shared::errors::AppResult;
use chrono::Utc;
use std::time::Duration;

const IDLE_CHECK: Duration = Duration::from_secs(30);
/// So many failures in a row mean the mail server is the problem, not the addresses.
const MAX_FAIL_STREAK: i64 = 10;
const LOG_KEPT_SECS: i64 = 90 * 86_400;
const PURGE_EVERY: Duration = Duration::from_secs(6 * 3600);

pub fn spawn(state: &AppState) {
    if !state.mail.claim_worker() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        match state
            .mail
            .repo
            .fail_interrupted("发送途中面板重启，不确定是否送达")
        {
            Ok(0) => {}
            Ok(count) => tracing::warn!(
                event = "mail.interrupted",
                count,
                "mails were being sent when the panel stopped"
            ),
            Err(err) => tracing::warn!(error = %err, "could not check for interrupted mails"),
        }
        let mut purged: Option<tokio::time::Instant> = None;
        loop {
            if purged.is_none_or(|at| at.elapsed() >= PURGE_EVERY) {
                purged = Some(tokio::time::Instant::now());
                let before = Utc::now().timestamp() - LOG_KEPT_SECS;
                if let Err(err) = state.mail.repo.purge_log(before) {
                    tracing::warn!(error = %err, "could not purge the mail log");
                }
            }
            match send_next(&state).await {
                Ok(true) => continue,
                Ok(false) => {}
                Err(err) => tracing::warn!(error = %err, "could not send campaign mails"),
            }
            let _ = tokio::time::timeout(IDLE_CHECK, state.mail.wake.notified()).await;
        }
    });
}

/// Sends one mail and waits as long as the campaign's pace asks for. False when there is
/// nothing to do.
async fn send_next(state: &AppState) -> AppResult<bool> {
    let repo = &state.mail.repo;
    let Some(campaign) = repo.running_campaign()? else {
        return Ok(false);
    };
    let settings = state.notify.repo().load()?;
    if !settings.mail.enabled {
        repo.pause_campaign(campaign.id, Some(MAIL_IS_OFF))?;
        return Ok(true);
    }
    let Some(mail) = repo.claim_mail(campaign.id)? else {
        repo.finish_campaign(campaign.id)?;
        tracing::info!(
            event = "mail.campaign_finished",
            campaign_id = campaign.id,
            "mail campaign finished"
        );
        return Ok(true);
    };
    let next = tokio::time::Instant::now()
        + Duration::from_secs(60) / campaign.per_minute.clamp(1, 60_000) as u32;

    let site = state.notify.sender_name(&settings);
    let message = match address(state, &campaign, &mail, &site)? {
        Ok(message) => message,
        Err(reason) => {
            let subject = &campaign.content.subject;
            repo.finish_mail(mail.id, &mail.recipient, subject, "skipped", Some(reason))?;
            return Ok(true);
        }
    };
    let (to, subject) = (message.to.clone(), message.subject.clone());
    match mailer::send(&settings.mail, message).await {
        Ok(()) => {
            repo.finish_mail(mail.id, &to, &subject, "sent", None)?;
            repo.clear_failures(campaign.id)?;
        }
        Err(err) => {
            repo.finish_mail(mail.id, &to, &subject, "failed", Some(&err))?;
            if repo.count_failure(campaign.id)? >= MAX_FAIL_STREAK {
                repo.pause_campaign(
                    campaign.id,
                    Some(&format!(
                        "连续 {MAX_FAIL_STREAK} 封发送失败，已自动暂停：{err}"
                    )),
                )?;
                tracing::warn!(
                    event = "mail.campaign_paused",
                    campaign_id = campaign.id,
                    error = %err,
                    "mail campaign paused after too many failures"
                );
            }
        }
    }
    tokio::time::sleep_until(next).await;
    Ok(true)
}

/// The mail for one reader, or why they do not get it: things may have changed since it was
/// queued.
fn address(
    state: &AppState,
    campaign: &RunningCampaign,
    mail: &QueuedMail,
    site: &str,
) -> AppResult<Result<mailer::Outgoing, &'static str>> {
    let repo = &state.mail.repo;
    let reader = match mail.user_id {
        Some(id) => repo.reader(id)?.map(|r| (id, r)),
        None => None,
    };
    let Some((user_id, reader)) = reader else {
        return Ok(Err("账户已删除"));
    };
    if !reader.enabled {
        return Ok(Err("账户已停用"));
    }
    if reader.opted_out {
        return Ok(Err("已退订"));
    }
    if reader.email.is_empty() {
        return Ok(Err("没有邮箱"));
    }
    let token = repo.unsubscribe_token(user_id)?;
    let name = match reader.display_name.trim() {
        "" => reader.username.clone(),
        name => name.to_string(),
    };
    let vars = [
        ("site", site.to_string()),
        ("name", name),
        ("username", reader.username),
        ("email", reader.email.clone()),
        ("unsubscribe", page_url(&campaign.link_base, &token)),
    ];
    let content = with_unsubscribe(&campaign.content);
    let mut message = compose(&content, &reader.email, &vars);
    message.unsubscribe = Some(one_click_url(&campaign.link_base, &token));
    Ok(Ok(message))
}

/// Every mail to many users says how to stop them, even if its author forgot.
fn with_unsubscribe(content: &MailContent) -> MailContent {
    let mut content = content.clone();
    if render::variables(&content.body).contains(&"unsubscribe") {
        return content;
    }
    match content.format {
        MailFormat::Text => {
            let body = content.body.trim_end();
            content.body = format!("{body}\n\n--\n不想再收到此类邮件：{{{{unsubscribe}}}}\n");
        }
        MailFormat::Html => {
            let footer = "<p style=\"margin:32px 0 0;font-size:12px;color:#888\">\
                          <a href=\"{{unsubscribe}}\" style=\"color:#888\">退订此类邮件</a></p>";
            let at = content
                .body
                .to_ascii_lowercase()
                .rfind("</body>")
                .unwrap_or(content.body.len());
            content.body.insert_str(at, footer);
        }
    }
    content
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unsubscribe_link_is_added_once_and_inside_the_page() {
        let content = |body: &str, format| MailContent {
            subject: "s".into(),
            body: body.into(),
            format,
        };
        let html = with_unsubscribe(&content("<html><BODY>嗨</BODY></html>", MailFormat::Html));
        assert!(html.body.ends_with("</p></BODY></html>"), "{}", html.body);
        assert_eq!(with_unsubscribe(&html), html);
        let text = with_unsubscribe(&content("嗨\n", MailFormat::Text));
        assert_eq!(text.body, "嗨\n\n--\n不想再收到此类邮件：{{unsubscribe}}\n");
    }
}
