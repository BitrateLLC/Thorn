//! Mail management: templates, mails to many users, unsubscribing and the log.

mod common;
#[path = "common/db.rs"]
mod db;
#[path = "common/smtp.rs"]
mod smtp;

use http::StatusCode;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use thorn_data::{Database, SqlValue, run_migrations};
use thorn_web::{AppState, build_router};

struct Panel {
    app: axum::Router,
    db: Database,
    admin: String,
    smtp_port: u16,
    mails: Arc<Mutex<Vec<String>>>,
}

impl Panel {
    async fn new() -> Self {
        let db = db::test_db();
        run_migrations(&db).unwrap();
        let state = AppState::with_options(db.clone(), false, true);
        let (smtp_port, mails) = smtp::sink().await;
        let mut panel = Self {
            app: build_router(state, None),
            db,
            admin: String::new(),
            smtp_port,
            mails,
        };
        let admin = json!({ "username": "admin", "password": "admin-password" });
        let (status, setup) = panel.call("POST", "/api/v1/auth/setup", admin).await;
        assert_eq!(status, StatusCode::CREATED, "{setup}");
        panel.admin = setup["token"].as_str().unwrap().into();
        panel.set_mail(true).await;
        panel
    }

    async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call_as(&self.admin, method, uri, body).await
    }

    async fn call_as(
        &self,
        token: &str,
        method: &str,
        uri: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        use tower::ServiceExt;
        let mut req = http::Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if !token.is_empty() {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        let req = req.body(axum::body::Body::from(body.to_string())).unwrap();
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, common::open(status, &bytes))
    }

    async fn ok(&self, method: &str, uri: &str, body: Value) -> Value {
        let (status, body) = self.call(method, uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {status} {body}");
        body
    }

    async fn refused(&self, method: &str, uri: &str, body: Value) -> String {
        let (status, body) = self.call(method, uri, body).await;
        assert!(status.is_client_error(), "{method} {uri}: {status} {body}");
        body["message"].as_str().unwrap().into()
    }

    async fn set_mail(&self, enabled: bool) {
        let mut settings = self
            .ok("GET", "/api/v1/system/notifications", Value::Null)
            .await;
        settings["mail"] = json!({
            "enabled": enabled, "host": "127.0.0.1", "port": self.smtp_port, "security": "none",
            "username": "", "password": "", "from_address": "panel@example.com",
            "from_name": "小站", "verify_register": false,
        });
        self.ok("PUT", "/api/v1/system/notifications", settings)
            .await;
    }

    async fn register(&self, name: &str, email: &str) -> String {
        let user = json!({ "username": name, "password": "password123", "email": email });
        let (status, user) = self
            .call_as("", "POST", "/api/v1/auth/register", user)
            .await;
        assert_eq!(status, StatusCode::CREATED, "{user}");
        user["token"].as_str().unwrap().into()
    }

    fn sql(&self, sql: &str) {
        self.db.execute(sql, &[] as &[SqlValue]).unwrap();
    }

    async fn campaign(&self, id: &Value) -> Value {
        let all = self.ok("GET", "/api/v1/mail/campaigns", Value::Null).await;
        let mut all = all.as_array().unwrap().iter();
        all.find(|c| &c["id"] == id).expect("the campaign").clone()
    }

    async fn wait_until(&self, id: &Value, status: &str) -> Value {
        for _ in 0..200 {
            let campaign = self.campaign(id).await;
            if campaign["status"] == status {
                return campaign;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("not {status}: {}", self.campaign(id).await);
    }

    async fn act(&self, id: &Value, action: &str) -> (StatusCode, Value) {
        let body = json!({ "action": action, "origin": "https://panel.example.com/" });
        self.call(
            "POST",
            &format!("/api/v1/mail/campaigns/{id}/actions"),
            body,
        )
        .await
    }

    async fn log(&self, query: &str) -> Value {
        self.ok("GET", &format!("/api/v1/mail/log?{query}"), Value::Null)
            .await
    }
}

fn campaign(body: &str, format: &str, scope: Value) -> Value {
    json!({
        "subject": "{{name}}，新年特惠", "body": body, "format": format,
        "audience": scope, "per_minute": 600,
    })
}

#[tokio::test]
async fn a_campaign_reaches_everyone_once_and_can_be_unsubscribed_from() {
    let panel = Panel::new().await;
    let alice = panel.register("alice", "alice@example.com").await;
    panel.register("bob", "bob@example.com").await;
    panel.register("carol", "bad@example.com").await;
    panel.register("dave", "").await;
    // Two accounts with one address, and one that is off.
    panel.register("erin", "erin@example.com").await;
    panel.register("frank", "frank@example.com").await;
    panel.sql("UPDATE users SET email = 'BOB@example.com' WHERE username = 'erin'");
    panel.sql("UPDATE users SET enabled = 0 WHERE username = 'frank'");

    let all = json!({ "scope": "all" });
    let count = panel
        .ok("POST", "/api/v1/mail/audience/count", all.clone())
        .await;
    assert_eq!(count["count"], 3);
    let verified = json!({ "scope": "all", "verified_only": true });
    let count = panel
        .ok("POST", "/api/v1/mail/audience/count", verified)
        .await;
    assert_eq!(count["count"], 0);

    let html = "<p>你好 {{name}}</p><a href=\"https://x.y\">去看看</a>";
    let draft = panel
        .ok(
            "POST",
            "/api/v1/mail/campaigns",
            campaign(html, "html", all.clone()),
        )
        .await;
    assert_eq!(draft["status"], "draft");
    let id = &draft["id"];
    let (status, started) = panel.act(id, "send").await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["progress"]["total"], 3);
    assert_eq!(panel.act(id, "send").await.0, StatusCode::CONFLICT);
    let uri = format!("/api/v1/mail/campaigns/{id}");
    panel
        .refused("PUT", &uri, campaign("x", "text", all.clone()))
        .await;

    let done = panel.wait_until(id, "done").await;
    assert_eq!(
        done["progress"],
        json!({ "total": 3, "sent": 2, "failed": 1, "skipped": 0 })
    );
    let failed = panel.log(&format!("campaign_id={id}&status=failed")).await;
    assert_eq!(failed["total"], 1);
    assert_eq!(failed["items"][0]["recipient"], "bad@example.com");
    assert_eq!(failed["items"][0]["username"], "carol");
    assert_eq!(failed["items"][0]["subject"], "carol，新年特惠");
    let error = failed["items"][0]["error"].as_str().unwrap();
    assert!(error.contains("no such mailbox"), "{error}");

    let mail = {
        let mails = panel.mails.lock().unwrap();
        mails
            .iter()
            .find(|m| m.contains("To: alice@example.com"))
            .expect("a mail for alice")
            .clone()
    };
    assert!(mail.contains("List-Unsubscribe-Post: List-Unsubscribe=One-Click"));
    let text = smtp::text(&mail);
    assert!(text.contains("你好 alice"), "{text}");
    let link = text
        .split("https://panel.example.com/unsubscribe/")
        .nth(1)
        .expect("an unsubscribe link");
    let token: String = link.chars().take_while(|c| *c != ')').collect();

    // Whoever has the link may leave, but does not learn the address.
    let uri = format!("/api/v1/public/mail/subscribers/{token}");
    let (_, seen) = panel.call_as("", "GET", &uri, Value::Null).await;
    assert_eq!(
        seen,
        json!({ "email": "a***@example.com", "subscribed": true })
    );
    let one_click = format!("/api/v1/public/mail/unsubscribe/{token}");
    let (status, left) = panel.call_as("", "POST", &one_click, Value::Null).await;
    assert_eq!(
        (status, &left["subscribed"]),
        (StatusCode::OK, &false.into())
    );
    let uri = "/api/v1/public/mail/subscribers/nope";
    let (status, _) = panel.call_as("", "GET", uri, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let count = panel.ok("POST", "/api/v1/mail/audience/count", all).await;
    assert_eq!(count["count"], 2);

    // Only the failed one goes out again.
    let before = panel.mails.lock().unwrap().len();
    panel.sql("UPDATE users SET email = 'carol@example.com' WHERE username = 'carol'");
    assert_eq!(panel.act(id, "retry").await.0, StatusCode::OK);
    for _ in 0..200 {
        if panel.campaign(id).await["progress"]["sent"] == 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(panel.mails.lock().unwrap().len(), before + 1);
    panel.wait_until(id, "done").await;
    assert_eq!(panel.act(id, "retry").await.0, StatusCode::CONFLICT);

    // Ordinary users have no business here.
    let (status, _) = panel
        .call_as(&alice, "GET", "/api/v1/mail/log", Value::Null)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_campaign_pauses_when_nothing_gets_through_and_goes_on_later() {
    let panel = Panel::new().await;
    for n in 0..12 {
        panel
            .register(&format!("user{n}"), &format!("bad{n}@example.com"))
            .await;
    }
    let plans = panel.ok("GET", "/api/v1/mail/audience", Value::Null).await;
    assert!(!plans["groups"].as_array().unwrap().is_empty());
    let group = json!({ "scope": "groups", "ids": [plans["groups"][0]["id"]] });
    panel.ok("POST", "/api/v1/mail/audience/count", group).await;
    panel
        .refused(
            "POST",
            "/api/v1/mail/audience/count",
            json!({ "scope": "plans" }),
        )
        .await;
    let active = json!({ "scope": "active" });
    let none = panel
        .ok(
            "POST",
            "/api/v1/mail/campaigns",
            campaign("x", "text", active),
        )
        .await;
    assert_eq!(
        panel.act(&none["id"], "send").await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(panel.campaign(&none["id"]).await["status"], "draft");

    let draft = panel
        .ok(
            "POST",
            "/api/v1/mail/campaigns",
            campaign("x", "text", json!({ "scope": "inactive" })),
        )
        .await;
    let id = &draft["id"];
    assert_eq!(panel.act(id, "send").await.0, StatusCode::OK);
    let uri = format!("/api/v1/mail/campaigns/{id}");
    panel.refused("DELETE", &uri, Value::Null).await;
    let paused = panel.wait_until(id, "paused").await;
    assert_eq!(paused["progress"]["failed"], 10);
    let why = paused["last_error"].as_str().unwrap();
    assert!(why.contains("已自动暂停"), "{why}");

    panel.sql("UPDATE users SET email = REPLACE(email, 'bad', 'good')");
    assert_eq!(panel.act(id, "resume").await.0, StatusCode::OK);
    let done = panel.wait_until(id, "done").await;
    assert_eq!(done["progress"]["sent"], 2);
    assert_eq!(done["last_error"], Value::Null);

    // Its log stays readable without it.
    panel.ok("DELETE", &uri, Value::Null).await;
    let log = panel.log("kind=campaign&q=GOOD").await;
    assert_eq!(log["total"], 2);
    assert_eq!(log["items"][0]["campaign_id"], Value::Null);
    let last = panel.log("kind=campaign&page=2&page_size=11").await;
    assert_eq!(
        (&last["total"], last["items"].as_array().unwrap().len()),
        (&12.into(), 1)
    );
}

#[tokio::test]
async fn system_mails_use_their_template_and_the_log_keeps_no_codes() {
    let panel = Panel::new().await;
    panel.register("alice", "alice@example.com").await;
    let reset = || async {
        let body = json!({ "purpose": "reset", "account": "alice" });
        let before = panel.mails.lock().unwrap().len();
        let (status, body) = panel
            .call_as("", "POST", "/api/v1/auth/email-code", body)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        smtp::arrived(&panel.mails, before + 1).await;
        panel.sql("UPDATE email_codes SET created_at = created_at - 120");
        smtp::text(panel.mails.lock().unwrap().last().unwrap())
    };
    let built_in = reset().await;
    assert!(built_in.starts_with("你正在重置密码"), "{built_in}");

    let uri = "/api/v1/mail/system-templates/code";
    let content =
        |body: &str| json!({ "subject": "{{code}} / {{site}}", "body": body, "format": "text" });
    let why = panel.refused("PUT", uri, content("没有验证码")).await;
    assert_eq!(why, "正文里要有 {{code}}");
    let why = panel.refused("PUT", uri, content("{{code}}{{plan}}")).await;
    assert_eq!(why, "这封邮件不支持变量 {{plan}}");
    let saved = panel.ok("PUT", uri, content("码：{{ code }}")).await;
    assert_eq!(saved["system"][0]["customized"], true);
    let custom = reset().await;
    assert!(custom.starts_with("码："), "{custom}");
    let code = custom.trim_start_matches("码：").trim().to_string();
    assert_eq!(code.len(), 6);

    let log = panel.log("kind=code").await;
    assert_eq!(log["total"], 2);
    assert_eq!(log["items"][0]["subject"], "•••••• / 小站");
    assert_eq!(log["items"][0]["status"], "sent");
    assert!(!log.to_string().contains(&code));
    let restored = panel.ok("DELETE", uri, Value::Null).await;
    assert_eq!(restored["system"][0]["customized"], false);

    // Templates of the administrators' own.
    let mut mine = content("你好 {{name}}");
    mine["subject"] = "节日".into();
    mine["name"] = "节日问候".into();
    let made = panel
        .ok("POST", "/api/v1/mail/templates", mine.clone())
        .await;
    let uri = format!("/api/v1/mail/templates/{}", made["id"]);
    mine["body"] = "换了".into();
    assert_eq!(panel.ok("PUT", &uri, mine.clone()).await["body"], "换了");
    panel.ok("DELETE", &uri, Value::Null).await;
    panel.refused("PUT", &uri, mine.clone()).await;

    let mut test = content("{{code}} {{action}}");
    test["to"] = "someone@example.com".into();
    test["code"] = "code".into();
    panel.ok("POST", "/api/v1/mail/test", test.clone()).await;
    let sent = smtp::text(panel.mails.lock().unwrap().last().unwrap());
    assert_eq!(sent.trim(), "123456 注册账户");
    panel.set_mail(false).await;
    panel.refused("POST", "/api/v1/mail/test", test).await;
    assert_eq!(panel.log("kind=test").await["total"], 1);
}
