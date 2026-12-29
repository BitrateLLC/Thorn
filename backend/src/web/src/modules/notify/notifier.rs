//! Turns panel events into Telegram messages and mails.
//!
//! Sending never blocks the caller: every message goes out on its own task and a
//! failure is only logged. Settings are read from the database on each event, so a
//! change on the settings page applies right away.

use super::contracts::NotificationSettings;
use super::repositories::{EXPIRY_REMINDER, NotifyRepository};
use super::telegram::{TelegramClient, escape};
use crate::AppState;
use crate::modules::mail::outbox::Outbox;
use crate::modules::mail::templates::SystemMail;
use crate::modules::system::repositories::SiteSettingsRepository;
use crate::modules::tickets::repositories::TicketEntity;
use chrono::{Local, TimeZone, Utc};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use thorn_data::entities::UserEntity;

/// How long a machine must stay disconnected before it counts as offline, so an
/// agent restart or a short network blip does not page anyone.
pub const OFFLINE_GRACE: Duration = Duration::from_secs(120);
/// Most expiry reminders sent in one pass; the rest go out on the next pass.
const REMINDER_BATCH: usize = 50;

#[derive(Clone)]
pub struct Notifier {
    repo: NotifyRepository,
    site: SiteSettingsRepository,
    outbox: Outbox,
    telegram: TelegramClient,
    /// Machines an offline alert was sent for, so the recovery alert pairs with it.
    offline_alerted: Arc<Mutex<HashSet<String>>>,
}

impl Notifier {
    pub fn new(repo: NotifyRepository, site: SiteSettingsRepository, outbox: Outbox) -> Self {
        Self {
            repo,
            site,
            outbox,
            telegram: TelegramClient::new(),
            offline_alerted: Arc::default(),
        }
    }

    pub fn repo(&self) -> &NotifyRepository {
        &self.repo
    }

    pub fn telegram(&self) -> &TelegramClient {
        &self.telegram
    }

    /// Name used in mail subjects and signatures: the mail sender name, else the site name.
    pub fn sender_name(&self, settings: &NotificationSettings) -> String {
        match settings.mail.from_name.trim() {
            "" => self.site.load().unwrap_or_default().site_name,
            name => name.to_string(),
        }
    }

    fn settings(&self) -> Option<NotificationSettings> {
        match self.repo.load() {
            Ok(s) => Some(s),
            Err(err) => {
                tracing::warn!(error = %err, "could not load notification settings");
                None
            }
        }
    }

    /// Sends to the admin Telegram chat in the background when Telegram is on.
    fn telegram_alert(&self, settings: &NotificationSettings, event: &'static str, html: String) {
        if !settings.telegram.enabled {
            return;
        }
        let client = self.telegram.clone();
        let cfg = settings.telegram.clone();
        tokio::spawn(async move {
            match client.send(&cfg, &html).await {
                Ok(()) => tracing::info!(
                    event = "notify.telegram_sent",
                    kind = event,
                    "telegram notification sent"
                ),
                Err(err) => tracing::warn!(
                    event = "notify.telegram_failed",
                    kind = event,
                    error = %err,
                    "telegram notification failed"
                ),
            }
        });
    }

    /// An agent session ended. Alerts if the machine is still gone after the grace period.
    pub fn machine_disconnected(&self, state: &AppState, machine_id: &str) {
        let Some(settings) = self.settings() else {
            return;
        };
        if !settings.events.machine_offline || !settings.telegram.enabled {
            return;
        }
        let state = state.clone();
        let machine_id = machine_id.to_string();
        tokio::spawn(async move {
            tokio::time::sleep(OFFLINE_GRACE).await;
            if state.hub.is_online(&machine_id).await {
                return;
            }
            // Deleted machines disconnect too; they are not "offline".
            let Ok(machine) = state.machines.require(&machine_id) else {
                return;
            };
            let notifier = &state.notify;
            if !notifier
                .offline_alerted
                .lock()
                .unwrap()
                .insert(machine_id.clone())
            {
                return;
            }
            let Some(settings) = notifier.settings() else {
                return;
            };
            if !settings.events.machine_offline {
                return;
            }
            let last_seen = machine
                .last_seen_at
                .map(format_time)
                .unwrap_or_else(|| "未知".into());
            notifier.telegram_alert(
                &settings,
                "machine_offline",
                format!(
                    "🔴 <b>机器离线</b>\n{}（<code>{}</code>）已断开超过 {} 分钟\n最后在线：{}",
                    escape(&machine.name),
                    escape(&machine.machine_id),
                    OFFLINE_GRACE.as_secs() / 60,
                    last_seen,
                ),
            );
        });
    }

    /// An agent connected. Sends a recovery alert if an offline alert went out before.
    pub fn machine_connected(&self, state: &AppState, machine_id: &str) {
        if !self.offline_alerted.lock().unwrap().remove(machine_id) {
            return;
        }
        let Some(settings) = self.settings() else {
            return;
        };
        if !settings.events.machine_offline {
            return;
        }
        let name = state
            .machines
            .require(machine_id)
            .map(|m| m.name)
            .unwrap_or_else(|_| machine_id.to_string());
        self.telegram_alert(
            &settings,
            "machine_online",
            format!(
                "🟢 <b>机器恢复在线</b>\n{}（<code>{}</code>）",
                escape(&name),
                escape(machine_id)
            ),
        );
    }

    /// An agent reported a pushed configuration it could not apply.
    pub fn sync_failed(&self, state: &AppState, machine_id: &str, what: &str, error: &str) {
        let Some(settings) = self.settings() else {
            return;
        };
        if !settings.events.sync_failed {
            return;
        }
        let name = state
            .machines
            .require(machine_id)
            .map(|m| m.name)
            .unwrap_or_else(|_| machine_id.to_string());
        self.telegram_alert(
            &settings,
            "sync_failed",
            format!(
                "⚠️ <b>节点下发失败</b>\n机器：{}（<code>{}</code>）\n{}\n<pre>{}</pre>",
                escape(&name),
                escape(machine_id),
                escape(what),
                escape(error),
            ),
        );
    }

    /// Something about a virtual machine needs an administrator.
    pub fn idc_problem(&self, instance: &str, owner: &str, problem: &str) {
        let Some(settings) = self.settings() else {
            return;
        };
        if !settings.events.idc_problem {
            return;
        }
        self.telegram_alert(
            &settings,
            "idc_problem",
            format!(
                "⚠️ <b>云主机需要处理</b>\n云主机：{}\n用户：{}\n<pre>{}</pre>",
                escape(instance),
                escape(owner),
                escape(problem),
            ),
        );
    }

    /// The agent of a cluster is gone. Alerts if it is still gone after the grace period.
    pub fn cluster_disconnected(&self, state: &AppState, cluster_id: i64, name: String) {
        let on = |s: &NotificationSettings| s.events.machine_offline && s.telegram.enabled;
        if !self.settings().is_some_and(|s| on(&s)) {
            return;
        }
        let state = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(OFFLINE_GRACE).await;
            if state.idc.hub.is_online(cluster_id) {
                return;
            }
            let Some(settings) = state.notify.settings().filter(on) else {
                return;
            };
            state.notify.telegram_alert(
                &settings,
                "cluster_offline",
                format!(
                    "🔴 <b>集群离线</b>\n{} 的 Orris 已断开超过 {} 分钟",
                    escape(&name),
                    OFFLINE_GRACE.as_secs() / 60,
                ),
            );
        });
    }

    /// Something in a cluster went wrong, or is right again.
    pub fn cluster_alert(&self, good: bool, cluster: &str, what: &str) {
        let Some(settings) = self.settings().filter(|s| s.events.machine_offline) else {
            return;
        };
        let mark = if good { "🟢" } else { "🔴" };
        let text = format!("{mark} <b>{}</b>\n{}", escape(cluster), escape(what));
        self.telegram_alert(&settings, "cluster_alert", text);
    }

    /// Whether [`Notifier::mail_owner`] would try to reach this user.
    pub fn can_mail(&self, user: &UserEntity) -> bool {
        self.settings().is_some_and(|s| s.mail.enabled) && !user.email.trim().is_empty()
    }

    /// Mails the owner of a virtual machine; without an address or mail server, nothing
    /// happens. Returns whether it was sent.
    pub async fn mail_owner(
        &self,
        user: &UserEntity,
        mail: SystemMail,
        mut vars: Vec<(&'static str, String)>,
    ) -> bool {
        let Some(settings) = self.settings() else {
            return false;
        };
        if !settings.mail.enabled || user.email.trim().is_empty() {
            return false;
        }
        vars.push(("site", self.sender_name(&settings)));
        vars.push(("name", greeting(&user.display_name)));
        let sent = self
            .outbox
            .send_system(&settings.mail, mail, &user.email, Some(user.id), &vars)
            .await;
        if let Err(err) = &sent {
            tracing::warn!(event = "notify.mail_failed", kind = mail.code(), error = %err, "mail failed");
        }
        sent.is_ok()
    }

    /// How many days before the end reminders go out; `None` when they are off.
    pub fn reminder_days(&self) -> Option<i64> {
        let settings = self.settings()?;
        (settings.mail.enabled && settings.events.expiry_reminder)
            .then(|| i64::from(settings.events.expiry_reminder_days.clamp(1, 30)))
    }

    /// An order was paid (payment callback or manual confirmation).
    pub fn order_paid(
        &self,
        order_no: &str,
        username: &str,
        plan: &str,
        amount_cents: i64,
        currency: &str,
    ) {
        let Some(settings) = self.settings() else {
            return;
        };
        if !settings.events.order_paid {
            return;
        }
        self.telegram_alert(
            &settings,
            "order_paid",
            format!(
                "💰 <b>新订单已支付</b>\n用户：{}\n套餐：{}\n金额：{:.2} {}\n订单号：<code>{}</code>",
                escape(username),
                escape(plan),
                amount_cents as f64 / 100.0,
                escape(currency),
                escape(order_no),
            ),
        );
    }

    /// A user opened a ticket (`is_new`) or replied to one: alert the admin chat.
    pub fn ticket_from_user(&self, ticket: &TicketEntity, body: &str, is_new: bool) {
        let Some(settings) = self.settings() else {
            return;
        };
        if !settings.events.ticket_new {
            return;
        }
        let excerpt: String = body.chars().take(300).collect();
        self.telegram_alert(
            &settings,
            "ticket",
            format!(
                "{} <b>{}</b> #{}\n用户：{}\n标题：{}\n\n{}",
                if is_new { "🎫" } else { "💬" },
                if is_new {
                    "新工单"
                } else {
                    "工单有新回复"
                },
                ticket.id,
                escape(&ticket.username),
                escape(&ticket.subject),
                escape(&excerpt),
            ),
        );
    }

    /// Staff answered a ticket: mail its owner when mail is on and they have an address.
    pub async fn ticket_answered(&self, ticket: &TicketEntity, body: &str) {
        let Some(settings) = self.settings() else {
            return;
        };
        if !settings.mail.enabled || !settings.events.ticket_reply || ticket.email.trim().is_empty()
        {
            return;
        }
        let vars = [
            ("site", self.sender_name(&settings)),
            ("name", greeting(&ticket.display_name)),
            ("ticket", ticket.subject.clone()),
            ("reply", body.to_string()),
        ];
        let outbox = self.outbox.clone();
        let mail = settings.mail;
        let to = ticket.email.clone();
        let user_id = ticket.user_id;
        let ticket_id = ticket.id;
        tokio::spawn(async move {
            match outbox
                .send_system(&mail, SystemMail::TicketReply, &to, Some(user_id), &vars)
                .await
            {
                Ok(()) => tracing::info!(
                    event = "notify.mail_sent",
                    kind = "ticket_reply",
                    ticket_id,
                    "ticket reply mail sent"
                ),
                Err(err) => tracing::warn!(
                    event = "notify.mail_failed",
                    kind = "ticket_reply",
                    ticket_id,
                    error = %err,
                    "ticket reply mail failed"
                ),
            }
        });
    }

    /// Mails users whose subscription ends within the configured number of days.
    /// Each subscription is reminded once per end date. Returns how many were sent.
    pub async fn send_expiry_reminders(&self) -> usize {
        let Some(settings) = self.settings() else {
            return 0;
        };
        if !settings.mail.enabled || !settings.events.expiry_reminder {
            return 0;
        }
        let days = settings.events.expiry_reminder_days.clamp(1, 30) as i64;
        let now = Utc::now().timestamp();
        let due =
            match self
                .repo
                .expiring_without_reminder(now, now + days * 86_400, REMINDER_BATCH)
            {
                Ok(due) => due,
                Err(err) => {
                    tracing::warn!(error = %err, "could not list expiring subscriptions");
                    return 0;
                }
            };
        let site = self.sender_name(&settings);
        let mut sent = 0;
        for sub in due {
            let left_days = ((sub.expires_at - now) as f64 / 86_400.0).ceil().max(1.0) as i64;
            let vars = [
                ("site", site.clone()),
                ("name", greeting(&sub.display_name)),
                ("plan", sub.plan_name.unwrap_or_else(|| "订阅".into())),
                ("expires_at", format_time(sub.expires_at)),
                ("days", left_days.to_string()),
            ];
            let mail = SystemMail::Expiry;
            match self
                .outbox
                .send_system(&settings.mail, mail, &sub.email, Some(sub.user_id), &vars)
                .await
            {
                Ok(()) => {
                    sent += 1;
                    if let Err(err) = self.repo.mark_reminded(
                        sub.subscription_id,
                        EXPIRY_REMINDER,
                        sub.expires_at,
                    ) {
                        tracing::warn!(error = %err, subscription_id = sub.subscription_id, "could not record expiry reminder");
                    }
                }
                Err(err) => {
                    // Not recorded, so a later pass tries again.
                    tracing::warn!(
                        event = "notify.mail_failed",
                        subscription_id = sub.subscription_id,
                        error = %err,
                        "expiry reminder mail failed"
                    );
                }
            }
        }
        if sent > 0 {
            tracing::info!(
                event = "notify.expiry_reminders_sent",
                count = sent,
                "sent subscription expiry reminders"
            );
        }
        sent
    }
}

fn greeting(display_name: &str) -> String {
    match display_name.trim() {
        "" => "你好".into(),
        name => name.into(),
    }
}

/// Unix seconds as panel-local "YYYY-MM-DD HH:MM".
pub fn format_time(ts: i64) -> String {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| ts.to_string())
}
