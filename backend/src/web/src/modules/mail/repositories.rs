use super::contracts::{
    Audience, AudienceScope, CampaignView, LogQuery, MailContent, MailFormat, MailLogPage,
    MailLogView, MailTemplateView, Progress, SaveCampaignReq,
};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::ttl_store::random_id;
use chrono::Utc;
use std::collections::HashMap;
use thorn_data::{Database, SqlRow, SqlValue};

const LOG_PAGE_MAX: i64 = 100;

/// A mail of a campaign that was taken from the queue.
#[derive(Debug, Clone)]
pub struct QueuedMail {
    pub id: i64,
    pub user_id: Option<i64>,
    pub recipient: String,
}

/// A campaign as the worker needs it.
#[derive(Debug, Clone)]
pub struct RunningCampaign {
    pub id: i64,
    pub content: MailContent,
    pub per_minute: i64,
    pub link_base: String,
}

/// Someone a campaign is about to be sent to.
#[derive(Debug, Clone)]
pub struct Reader {
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub enabled: bool,
    pub opted_out: bool,
}

/// The state of an unsubscribe link.
#[derive(Debug, Clone)]
pub struct Subscriber {
    pub user_id: i64,
    pub email: String,
    pub opted_out: bool,
}

#[derive(Clone)]
pub struct MailRepository {
    conn: Database,
}

fn now() -> SqlValue {
    SqlValue::from(Utc::now().timestamp())
}

fn content_at(r: &SqlRow, at: usize) -> Result<MailContent, String> {
    Ok(MailContent {
        subject: r.get_string(at)?,
        body: r.get_string(at + 1)?,
        format: MailFormat::parse(&r.get_string(at + 2)?),
    })
}

fn content_params(content: &MailContent) -> [SqlValue; 3] {
    [
        SqlValue::from(content.subject.as_str()),
        SqlValue::from(content.body.as_str()),
        SqlValue::from(content.format.as_str()),
    ]
}

/// Condition on `users u` for who a campaign reaches. Its only parameter, `?1`, is the time.
fn reachable(audience: &Audience) -> String {
    let ids = || {
        let ids: Vec<String> = audience.ids.iter().map(i64::to_string).collect();
        ids.join(", ")
    };
    let subscribed = |more: &str| {
        format!(
            "EXISTS (SELECT 1 FROM user_subscriptions s WHERE s.user_id = u.id
                     AND s.status <> 'expired'
                     AND (s.expires_at IS NULL OR s.expires_at > ?1){more})"
        )
    };
    let scope = match audience.scope {
        AudienceScope::All => "?1 = ?1".to_string(),
        AudienceScope::Active => subscribed(""),
        AudienceScope::Inactive => format!("NOT {}", subscribed("")),
        AudienceScope::Plans => subscribed(&format!(" AND s.plan_id IN ({})", ids())),
        AudienceScope::Groups => format!("?1 = ?1 AND u.group_id IN ({})", ids()),
    };
    let verified = if audience.verified_only {
        " AND LOWER(TRIM(u.email)) = u.verified_email"
    } else {
        ""
    };
    format!(
        "u.enabled = 1 AND TRIM(u.email) <> '' AND {scope}{verified}
         AND NOT EXISTS (SELECT 1 FROM mail_subscribers m
                         WHERE m.user_id = u.id AND m.opted_out_at IS NOT NULL)"
    )
}

const CAMPAIGN_COLUMNS: &str = "id, subject, body, format, audience_json, per_minute, status,
    last_error, created_at, started_at, finished_at";

fn row_to_campaign(r: SqlRow) -> Result<CampaignView, String> {
    Ok(CampaignView {
        id: r.get_i64(0)?,
        content: content_at(&r, 1)?,
        audience: serde_json::from_str(&r.get_string(4)?).map_err(|e| e.to_string())?,
        per_minute: r.get_i64(5)?,
        status: r.get_string(6)?,
        progress: Progress::default(),
        last_error: r.get_opt_string(7)?,
        created_at: r.get_i64(8)?,
        started_at: r.get_opt_i64(9)?,
        finished_at: r.get_opt_i64(10)?,
    })
}

impl MailRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    fn rows<T>(
        &self,
        sql: &str,
        params: &[SqlValue],
        read: impl Fn(SqlRow) -> Result<T, String>,
    ) -> AppResult<Vec<T>> {
        self.conn
            .query(sql, params)
            .and_then(|rows| rows.into_iter().map(read).collect())
            .map_err(AppError::internal)
    }

    fn row<T>(
        &self,
        sql: &str,
        params: &[SqlValue],
        read: impl Fn(SqlRow) -> Result<T, String>,
    ) -> AppResult<Option<T>> {
        Ok(self.rows(sql, params, read)?.into_iter().next())
    }

    /// Rows changed and the id of a new one.
    fn run(&self, sql: &str, params: &[SqlValue]) -> AppResult<(usize, i64)> {
        self.conn.execute(sql, params).map_err(AppError::internal)
    }

    // ---- Templates ----

    pub fn system_template(&self, code: &str) -> AppResult<Option<MailContent>> {
        self.row(
            "SELECT subject, body, format FROM mail_templates WHERE code = ?1",
            &[SqlValue::from(code)],
            |r| content_at(&r, 0),
        )
    }

    pub fn save_system_template(
        &self,
        code: &str,
        name: &str,
        content: &MailContent,
    ) -> AppResult<()> {
        let [subject, body, format] = content_params(content);
        self.run(
            "INSERT INTO mail_templates (code, name, subject, body, format, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
             ON CONFLICT(code) DO UPDATE SET subject = excluded.subject, body = excluded.body,
                 format = excluded.format, updated_at = excluded.updated_at",
            &[
                SqlValue::from(code),
                SqlValue::from(name),
                subject,
                body,
                format,
                now(),
            ],
        )?;
        Ok(())
    }

    pub fn delete_system_template(&self, code: &str) -> AppResult<()> {
        self.run(
            "DELETE FROM mail_templates WHERE code = ?1",
            &[SqlValue::from(code)],
        )?;
        Ok(())
    }

    pub fn custom_templates(&self) -> AppResult<Vec<MailTemplateView>> {
        self.rows(
            "SELECT id, name, updated_at, subject, body, format FROM mail_templates
             WHERE code IS NULL ORDER BY id",
            &[],
            |r| {
                Ok(MailTemplateView {
                    id: r.get_i64(0)?,
                    name: r.get_string(1)?,
                    updated_at: r.get_i64(2)?,
                    content: content_at(&r, 3)?,
                })
            },
        )
    }

    pub fn insert_template(&self, name: &str, content: &MailContent) -> AppResult<i64> {
        let [subject, body, format] = content_params(content);
        let (_, id) = self.run(
            "INSERT INTO mail_templates (name, subject, body, format, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            &[SqlValue::from(name), subject, body, format, now()],
        )?;
        Ok(id)
    }

    pub fn update_template(&self, id: i64, name: &str, content: &MailContent) -> AppResult<()> {
        let [subject, body, format] = content_params(content);
        self.run(
            "UPDATE mail_templates SET name = ?1, subject = ?2, body = ?3, format = ?4,
                 updated_at = ?5
             WHERE id = ?6 AND code IS NULL",
            &[
                SqlValue::from(name),
                subject,
                body,
                format,
                now(),
                SqlValue::from(id),
            ],
        )?;
        Ok(())
    }

    pub fn delete_template(&self, id: i64) -> AppResult<()> {
        self.run(
            "DELETE FROM mail_templates WHERE id = ?1 AND code IS NULL",
            &[SqlValue::from(id)],
        )?;
        Ok(())
    }

    // ---- Campaigns ----

    /// Newest first, with how far each has got.
    pub fn campaigns(&self) -> AppResult<Vec<CampaignView>> {
        let mut campaigns = self.rows(
            &format!("SELECT {CAMPAIGN_COLUMNS} FROM mail_campaigns ORDER BY id DESC"),
            &[],
            row_to_campaign,
        )?;
        let counts = self.rows(
            "SELECT campaign_id, status, COUNT(*) FROM mail_log
             WHERE campaign_id IS NOT NULL GROUP BY campaign_id, status",
            &[],
            |r| Ok((r.get_i64(0)?, r.get_string(1)?, r.get_i64(2)?)),
        )?;
        let mut progress: HashMap<i64, Progress> = HashMap::new();
        for (id, status, n) in counts {
            let p = progress.entry(id).or_default();
            p.total += n;
            match status.as_str() {
                "sent" => p.sent += n,
                "failed" => p.failed += n,
                "skipped" => p.skipped += n,
                _ => {}
            }
        }
        for c in &mut campaigns {
            c.progress = progress.remove(&c.id).unwrap_or_default();
        }
        Ok(campaigns)
    }

    pub fn insert_campaign(&self, req: &SaveCampaignReq) -> AppResult<i64> {
        let [subject, body, format] = content_params(&req.content);
        let (_, id) = self.run(
            "INSERT INTO mail_campaigns (subject, body, format, audience_json, per_minute,
                                         created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            &[
                subject,
                body,
                format,
                SqlValue::from(audience_json(&req.audience)?),
                SqlValue::from(req.per_minute),
                now(),
            ],
        )?;
        Ok(id)
    }

    /// Changes a draft. False when it is not one any more.
    pub fn update_campaign(&self, id: i64, req: &SaveCampaignReq) -> AppResult<bool> {
        let [subject, body, format] = content_params(&req.content);
        let (changed, _) = self.run(
            "UPDATE mail_campaigns SET subject = ?1, body = ?2, format = ?3, audience_json = ?4,
                 per_minute = ?5, updated_at = ?6
             WHERE id = ?7 AND status = 'draft'",
            &[
                subject,
                body,
                format,
                SqlValue::from(audience_json(&req.audience)?),
                SqlValue::from(req.per_minute),
                now(),
                SqlValue::from(id),
            ],
        )?;
        Ok(changed > 0)
    }

    /// Deletes one that is not being sent, along with what it still had queued.
    pub fn delete_campaign(&self, id: i64) -> AppResult<bool> {
        self.conn
            .transaction(|tx| {
                let (gone, _) = tx.execute(
                    "UPDATE mail_campaigns SET status = 'done' WHERE id = ?1 AND status <> 'sending'",
                    &[SqlValue::from(id)],
                )?;
                if gone == 0 {
                    return Ok(false);
                }
                tx.execute(
                    "DELETE FROM mail_log WHERE campaign_id = ?1 AND status = 'queued'",
                    &[SqlValue::from(id)],
                )?;
                tx.execute(
                    "DELETE FROM mail_campaigns WHERE id = ?1",
                    &[SqlValue::from(id)],
                )?;
                Ok(true)
            })
            .map_err(AppError::internal)
    }

    /// How many addresses a campaign would go to now.
    pub fn count_audience(&self, audience: &Audience) -> AppResult<i64> {
        let count = self.row(
            &format!(
                "SELECT COUNT(DISTINCT LOWER(TRIM(u.email))) FROM users u WHERE {}",
                reachable(audience)
            ),
            &[now()],
            |r| r.get_i64(0),
        )?;
        Ok(count.unwrap_or(0))
    }

    /// Queues a draft for everyone it is meant for and starts it. Returns how many that are,
    /// or `None` when it was no draft; with nobody to send to it stays one.
    pub fn start_campaign(
        &self,
        id: i64,
        subject: &str,
        audience: &Audience,
        link_base: &str,
    ) -> AppResult<Option<usize>> {
        let queue = format!(
            "INSERT INTO mail_log (kind, campaign_id, user_id, recipient, subject, status,
                                   created_at, updated_at)
             SELECT 'campaign', CAST(?2 AS BIGINT), u.id, TRIM(u.email), CAST(?3 AS TEXT),
                    'queued', CAST(?1 AS BIGINT), CAST(?1 AS BIGINT)
             FROM users u
             WHERE u.id IN (SELECT MIN(u.id) FROM users u WHERE {}
                            GROUP BY LOWER(TRIM(u.email)))
             ORDER BY u.id",
            reachable(audience)
        );
        let now = now();
        self.conn
            .transaction(|tx| {
                let draft = tx.query_one(
                    "SELECT 1 FROM mail_campaigns WHERE id = ?1 AND status = 'draft'",
                    &[SqlValue::from(id)],
                )?;
                if draft.is_none() {
                    return Ok(None);
                }
                let (queued, _) = tx.execute(
                    &queue,
                    &[now.clone(), SqlValue::from(id), SqlValue::from(subject)],
                )?;
                if queued > 0 {
                    let (started, _) = tx.execute(
                        "UPDATE mail_campaigns SET status = 'sending', link_base = ?1,
                             started_at = ?2, updated_at = ?2
                         WHERE id = ?3 AND status = 'draft'",
                        &[SqlValue::from(link_base), now, SqlValue::from(id)],
                    )?;
                    if started == 0 {
                        // Someone else started it meanwhile; undo the second queue.
                        return Err("the campaign was started twice".into());
                    }
                }
                Ok(Some(queued))
            })
            .map_err(AppError::internal)
    }

    pub fn pause_campaign(&self, id: i64, reason: Option<&str>) -> AppResult<bool> {
        let (changed, _) = self.run(
            "UPDATE mail_campaigns SET status = 'paused', last_error = ?1, updated_at = ?2
             WHERE id = ?3 AND status = 'sending'",
            &[SqlValue::from(reason), now(), SqlValue::from(id)],
        )?;
        Ok(changed > 0)
    }

    pub fn resume_campaign(&self, id: i64) -> AppResult<bool> {
        let (changed, _) = self.run(
            "UPDATE mail_campaigns SET status = 'sending', fail_streak = 0, last_error = NULL,
                 finished_at = NULL, updated_at = ?1
             WHERE id = ?2 AND status IN ('paused', 'done')
               AND EXISTS (SELECT 1 FROM mail_log l
                           WHERE l.campaign_id = mail_campaigns.id AND l.status = 'queued')",
            &[now(), SqlValue::from(id)],
        )?;
        Ok(changed > 0)
    }

    /// Queues the failed mails of a campaign that is not running again.
    pub fn requeue_failed(&self, id: i64) -> AppResult<usize> {
        let (changed, _) = self.run(
            "UPDATE mail_log SET status = 'queued', error = NULL, updated_at = ?1
             WHERE campaign_id = ?2 AND status = 'failed'
               AND EXISTS (SELECT 1 FROM mail_campaigns c
                           WHERE c.id = ?2 AND c.status IN ('paused', 'done'))",
            &[now(), SqlValue::from(id)],
        )?;
        Ok(changed)
    }

    // ---- For the worker ----

    /// The campaign to work on: the one started first.
    pub fn running_campaign(&self) -> AppResult<Option<RunningCampaign>> {
        self.row(
            "SELECT id, subject, body, format, per_minute, link_base FROM mail_campaigns
             WHERE status = 'sending' ORDER BY started_at, id LIMIT 1",
            &[],
            |r| {
                Ok(RunningCampaign {
                    id: r.get_i64(0)?,
                    content: content_at(&r, 1)?,
                    per_minute: r.get_i64(4)?,
                    link_base: r.get_string(5)?,
                })
            },
        )
    }

    /// Takes the next mail of a campaign from the queue; no other worker gets it.
    pub fn claim_mail(&self, campaign_id: i64) -> AppResult<Option<QueuedMail>> {
        loop {
            let next = self.row(
                "SELECT id, user_id, recipient FROM mail_log
                 WHERE campaign_id = ?1 AND status = 'queued' ORDER BY id LIMIT 1",
                &[SqlValue::from(campaign_id)],
                |r| {
                    Ok(QueuedMail {
                        id: r.get_i64(0)?,
                        user_id: r.get_opt_i64(1)?,
                        recipient: r.get_string(2)?,
                    })
                },
            )?;
            let Some(mail) = next else { return Ok(None) };
            let (claimed, _) = self.run(
                "UPDATE mail_log SET status = 'sending', updated_at = ?1
                 WHERE id = ?2 AND status = 'queued'",
                &[now(), SqlValue::from(mail.id)],
            )?;
            if claimed > 0 {
                return Ok(Some(mail));
            }
        }
    }

    pub fn finish_mail(
        &self,
        id: i64,
        recipient: &str,
        subject: &str,
        status: &str,
        error: Option<&str>,
    ) -> AppResult<()> {
        self.run(
            "UPDATE mail_log SET recipient = ?1, subject = ?2, status = ?3, error = ?4,
                 updated_at = ?5
             WHERE id = ?6",
            &[
                SqlValue::from(recipient),
                SqlValue::from(subject),
                SqlValue::from(status),
                SqlValue::from(error),
                now(),
                SqlValue::from(id),
            ],
        )?;
        Ok(())
    }

    /// Counts failures in a row and returns how many there are now.
    pub fn count_failure(&self, campaign_id: i64) -> AppResult<i64> {
        self.run(
            "UPDATE mail_campaigns SET fail_streak = fail_streak + 1 WHERE id = ?1",
            &[SqlValue::from(campaign_id)],
        )?;
        let streak = self.row(
            "SELECT fail_streak FROM mail_campaigns WHERE id = ?1",
            &[SqlValue::from(campaign_id)],
            |r| r.get_i64(0),
        )?;
        Ok(streak.unwrap_or(0))
    }

    pub fn clear_failures(&self, campaign_id: i64) -> AppResult<()> {
        self.run(
            "UPDATE mail_campaigns SET fail_streak = 0 WHERE id = ?1 AND fail_streak <> 0",
            &[SqlValue::from(campaign_id)],
        )?;
        Ok(())
    }

    pub fn finish_campaign(&self, id: i64) -> AppResult<()> {
        self.run(
            "UPDATE mail_campaigns SET status = 'done', finished_at = ?1, updated_at = ?1
             WHERE id = ?2 AND status = 'sending'",
            &[now(), SqlValue::from(id)],
        )?;
        Ok(())
    }

    /// Mails that were on their way when the panel stopped may or may not have arrived.
    /// They count as failed, so nobody gets one twice unless an administrator retries.
    pub fn fail_interrupted(&self, error: &str) -> AppResult<usize> {
        let (changed, _) = self.run(
            "UPDATE mail_log SET status = 'failed', error = ?1, updated_at = ?2
             WHERE status = 'sending'",
            &[SqlValue::from(error), now()],
        )?;
        Ok(changed)
    }

    pub fn reader(&self, user_id: i64) -> AppResult<Option<Reader>> {
        self.row(
            "SELECT u.username, u.display_name, TRIM(u.email), u.enabled, m.opted_out_at
             FROM users u LEFT JOIN mail_subscribers m ON m.user_id = u.id
             WHERE u.id = ?1",
            &[SqlValue::from(user_id)],
            |r| {
                Ok(Reader {
                    username: r.get_string(0)?,
                    display_name: r.get_string(1)?,
                    email: r.get_string(2)?,
                    enabled: r.get_i64(3)? != 0,
                    opted_out: r.get_opt_i64(4)?.is_some(),
                })
            },
        )
    }

    // ---- Log ----

    pub fn record(
        &self,
        kind: &str,
        user_id: Option<i64>,
        recipient: &str,
        subject: &str,
        error: Option<&str>,
    ) -> AppResult<()> {
        self.run(
            "INSERT INTO mail_log (kind, user_id, recipient, subject, status, error,
                                   created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            &[
                SqlValue::from(kind),
                SqlValue::from(user_id),
                SqlValue::from(recipient),
                SqlValue::from(subject),
                SqlValue::from(if error.is_none() { "sent" } else { "failed" }),
                SqlValue::from(error),
                now(),
            ],
        )?;
        Ok(())
    }

    /// Newest first.
    pub fn log(&self, query: &LogQuery) -> AppResult<MailLogPage> {
        let mut filter = String::from("1 = 1");
        let mut params = Vec::new();
        let mut add = |sql: &str, value: SqlValue| {
            params.push(value);
            filter.push_str(&sql.replace("{}", &format!("?{}", params.len())));
        };
        if !query.kind.is_empty() {
            add(" AND l.kind = {}", SqlValue::from(query.kind.as_str()));
        }
        if !query.status.is_empty() {
            add(" AND l.status = {}", SqlValue::from(query.status.as_str()));
        }
        if let Some(id) = query.campaign_id {
            add(" AND l.campaign_id = {}", SqlValue::from(id));
        }
        let q = query.q.trim().to_lowercase();
        if !q.is_empty() {
            let escaped = q
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            add(
                " AND (LOWER(l.recipient) LIKE {} ESCAPE '\\' OR LOWER(l.subject) LIKE {} ESCAPE '\\')",
                SqlValue::from(format!("%{escaped}%")),
            );
        }
        let total = self
            .row(
                &format!("SELECT COUNT(*) FROM mail_log l WHERE {filter}"),
                &params,
                |r| r.get_i64(0),
            )?
            .unwrap_or(0);
        let size = query.page_size.clamp(1, LOG_PAGE_MAX);
        let offset = (query.page.clamp(1, 1_000_000) - 1) * size;
        let items = self.rows(
            &format!(
                "SELECT l.id, l.kind, l.campaign_id, u.username, l.recipient, l.subject,
                        l.status, l.error, l.updated_at
                 FROM mail_log l LEFT JOIN users u ON u.id = l.user_id
                 WHERE {filter} ORDER BY l.id DESC LIMIT {size} OFFSET {offset}"
            ),
            &params,
            |r| {
                Ok(MailLogView {
                    id: r.get_i64(0)?,
                    kind: r.get_string(1)?,
                    campaign_id: r.get_opt_i64(2)?,
                    username: r.get_opt_string(3)?,
                    recipient: r.get_string(4)?,
                    subject: r.get_string(5)?,
                    status: r.get_string(6)?,
                    error: r.get_opt_string(7)?,
                    updated_at: r.get_i64(8)?,
                })
            },
        )?;
        Ok(MailLogPage { items, total })
    }

    /// Those of a campaign stay as long as it does: its figures come from them.
    pub fn purge_log(&self, before: i64) -> AppResult<usize> {
        let (gone, _) = self.run(
            "DELETE FROM mail_log WHERE campaign_id IS NULL AND created_at < ?1",
            &[SqlValue::from(before)],
        )?;
        Ok(gone)
    }

    // ---- Unsubscribing ----

    /// The token of a user's unsubscribe link, always the same one.
    pub fn unsubscribe_token(&self, user_id: i64) -> AppResult<String> {
        self.run(
            "INSERT INTO mail_subscribers (user_id, token) VALUES (?1, ?2)
             ON CONFLICT(user_id) DO NOTHING",
            &[SqlValue::from(user_id), SqlValue::from(random_id())],
        )?;
        self.row(
            "SELECT token FROM mail_subscribers WHERE user_id = ?1",
            &[SqlValue::from(user_id)],
            |r| r.get_string(0),
        )?
        .ok_or_else(|| AppError::internal("no unsubscribe token was stored"))
    }

    pub fn subscriber(&self, token: &str) -> AppResult<Option<Subscriber>> {
        self.row(
            "SELECT m.user_id, TRIM(u.email), m.opted_out_at
             FROM mail_subscribers m JOIN users u ON u.id = m.user_id WHERE m.token = ?1",
            &[SqlValue::from(token)],
            |r| {
                Ok(Subscriber {
                    user_id: r.get_i64(0)?,
                    email: r.get_string(1)?,
                    opted_out: r.get_opt_i64(2)?.is_some(),
                })
            },
        )
    }

    pub fn set_opted_out(&self, user_id: i64, opted_out: bool) -> AppResult<()> {
        self.run(
            "UPDATE mail_subscribers SET opted_out_at = ?1 WHERE user_id = ?2",
            &[
                SqlValue::from(opted_out.then(|| Utc::now().timestamp())),
                SqlValue::from(user_id),
            ],
        )?;
        Ok(())
    }

    // ---- Choices for the audience ----

    pub fn plans(&self) -> AppResult<Vec<(i64, String)>> {
        self.rows("SELECT id, name FROM sub_plans ORDER BY id", &[], |r| {
            Ok((r.get_i64(0)?, r.get_string(1)?))
        })
    }

    pub fn groups(&self) -> AppResult<Vec<(i64, String)>> {
        self.rows(
            "SELECT id, name FROM permission_groups ORDER BY id",
            &[],
            |r| Ok((r.get_i64(0)?, r.get_string(1)?)),
        )
    }
}

fn audience_json(audience: &Audience) -> AppResult<String> {
    serde_json::to_string(audience).map_err(|e| AppError::internal(e.to_string()))
}
