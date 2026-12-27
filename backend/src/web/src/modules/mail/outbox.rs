//! Sends the panel's own mails with their templates and records how that went.

use super::contracts::{MailContent, SendTestReq};
use super::render::{self, Vars};
use super::repositories::MailRepository;
use super::templates::{SystemMail, campaign_variables, clean};
use crate::AppState;
use crate::modules::notify::contracts::MailSettings;
use crate::modules::notify::mailer::{self, Outgoing};
use crate::shared::errors::{AppError, AppResult};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;

pub const TEST: &str = "test";
pub const CAMPAIGN: &str = "campaign";

#[derive(Clone)]
pub struct Outbox {
    pub repo: MailRepository,
    /// Tells the worker that a campaign has something to send.
    pub wake: Arc<Notify>,
    has_worker: Arc<AtomicBool>,
}

impl Outbox {
    pub fn new(repo: MailRepository) -> Self {
        Self {
            repo,
            wake: Arc::default(),
            has_worker: Arc::default(),
        }
    }

    /// True for the first caller only: one worker is enough.
    pub fn claim_worker(&self) -> bool {
        !self.has_worker.swap(true, Ordering::Relaxed)
    }

    pub async fn send_system(
        &self,
        smtp: &MailSettings,
        mail: SystemMail,
        to: &str,
        user_id: Option<i64>,
        vars: &Vars<'_>,
    ) -> Result<(), String> {
        let content = match self.repo.system_template(mail.code()) {
            Ok(own) => own.unwrap_or_else(|| mail.built_in()),
            Err(err) => {
                tracing::warn!(error = %err, "could not load a mail template; using the built-in one");
                mail.built_in()
            }
        };
        // Whoever may read the log must not be able to use a code.
        let logged: Vec<_> = vars
            .iter()
            .map(|(k, v)| {
                (
                    *k,
                    if *k == "code" {
                        "••••••".into()
                    } else {
                        v.clone()
                    },
                )
            })
            .collect();
        let message = compose(&content, to, vars);
        let subject = render::subject(&content.subject, &logged);
        self.send(smtp, mail.code(), user_id, message, &subject)
            .await
    }

    /// Sends and logs. A log that cannot be written does not make the mail a failure.
    pub async fn send(
        &self,
        smtp: &MailSettings,
        kind: &str,
        user_id: Option<i64>,
        message: Outgoing,
        logged_subject: &str,
    ) -> Result<(), String> {
        let to = message.to.clone();
        let result = mailer::send(smtp, message).await;
        let error = result.as_ref().err().map(String::as_str);
        if let Err(err) = self
            .repo
            .record(kind, user_id, to.trim(), logged_subject, error)
        {
            tracing::warn!(error = %err, "could not log a mail");
        }
        result
    }
}

pub fn compose(content: &MailContent, to: &str, vars: &Vars) -> Outgoing {
    Outgoing {
        to: to.to_string(),
        subject: render::subject(&content.subject, vars),
        body: render::body(&content.body, content.format, vars),
        unsubscribe: None,
    }
}

/// Mails what is being edited, with sample values, to try it out.
pub async fn send_test(state: &AppState, req: SendTestReq) -> AppResult<()> {
    let variables = match req.code.as_deref() {
        Some(code) => SystemMail::parse(code)?.variables(),
        None => campaign_variables(),
    };
    let content = clean(req.content, &variables)?;
    let settings = state.notify.repo().load()?;
    if !settings.mail.enabled {
        return Err(AppError::bad_request(MAIL_IS_OFF));
    }
    let site = state.notify.sender_name(&settings);
    let vars: Vec<_> = variables
        .iter()
        .map(|v| {
            let value = if v.name == "site" { &site } else { v.sample };
            (v.name, value.to_string())
        })
        .collect();
    let message = compose(&content, &req.to, &vars);
    let subject = message.subject.clone();
    state
        .mail
        .send(&settings.mail, TEST, None, message, &subject)
        .await
        .map_err(|e| AppError::bad_request(format!("发送失败：{e}")))
}

pub const MAIL_IS_OFF: &str = "还没有开启邮件发送，请先在系统设置的邮件设置里开启";
