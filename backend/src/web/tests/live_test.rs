//! What open admin pages are told while something changes.

mod common;
#[path = "common/db.rs"]
mod db;

use axum::body::Body;
use futures_util::StreamExt;
use http::StatusCode;
use serde_json::{Value, json};
use std::time::Duration;
use thorn_data::run_migrations;
use thorn_web::shared::rose_protocol::SystemStats;
use thorn_web::{AppState, build_router};
use tower::ServiceExt;

const EVENTS: &str = "/api/v1/events";

struct Panel {
    state: AppState,
    app: axum::Router,
    admin: String,
}

async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    body: Value,
) -> http::Response<Body> {
    let req = http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    app.clone().oneshot(req).await.unwrap()
}

async fn call(app: &axum::Router, method: &str, uri: &str, token: &str, body: Value) -> Value {
    let resp = send(app, method, uri, token, body).await;
    let status = resp.status();
    assert!(status.is_success(), "{method} {uri}: {status}");
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    common::open(status, &bytes)
}

async fn panel() -> Panel {
    let db = db::test_db();
    run_migrations(&db).unwrap();
    let state = AppState::with_options(db, false, true);
    let app = build_router(state.clone(), None);
    let account = json!({ "username": "admin", "password": "admin-password" });
    let admin = call(&app, "POST", "/api/v1/auth/setup", "", account).await;
    let admin = admin["token"].as_str().unwrap().to_string();
    Panel { state, app, admin }
}

/// An open page.
struct Page(axum::body::BodyDataStream);

impl Page {
    async fn open(panel: &Panel) -> Self {
        let resp = send(&panel.app, "GET", EVENTS, &panel.admin, Value::Null).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers()["content-type"], "text/event-stream");
        assert_eq!(resp.headers()["x-accel-buffering"], "no");
        let mut page = Self(resp.into_body().into_data_stream());
        assert_eq!(page.next().await.unwrap(), "event: open\ndata: open\n\n");
        page
    }

    async fn next(&mut self) -> Option<String> {
        let chunk = self.0.next().await?.unwrap();
        Some(String::from_utf8(chunk.to_vec()).unwrap())
    }

    /// Waits until it is told that `topic` changed.
    async fn hears(&mut self, topic: &str) {
        let told = async {
            while let Some(text) = self.next().await {
                let Some(data) = text.strip_prefix("data: ") else {
                    continue;
                };
                let topics: Vec<String> = serde_json::from_str(data.trim()).unwrap();
                if topics.iter().any(|t| t == topic) {
                    return;
                }
            }
            panic!("the stream ended");
        };
        let limit = Duration::from_secs(8);
        let heard = tokio::time::timeout(limit, told).await;
        assert!(heard.is_ok(), "nothing about {topic}");
    }

    async fn is_quiet(&mut self) {
        let next = tokio::time::timeout(Duration::from_millis(1500), self.next()).await;
        assert!(next.is_err(), "{next:?}");
    }
}

#[tokio::test]
async fn pages_hear_of_every_kind_of_change() {
    let p = panel().await;
    let mut page = Page::open(&p).await;
    page.is_quiet().await;

    let machine = json!({ "machine_id": "m1", "name": "m1", "token": "t" });
    call(&p.app, "POST", "/api/v1/machines", &p.admin, machine).await;
    page.hears("machines").await;
    // Connecting and leaving, which the database does not know of.
    let (session, _outbox, _shutdown) = p.state.hub.register("m1".into()).await;
    page.hears("machines").await;
    p.state.hub.unregister("m1", session).await;
    page.hears("machines").await;

    let node = json!({ "machine_id": "m1", "name": "n", "protocol": "socks", "port": 1080,
                       "config": {}, "users": [] });
    let node = call(&p.app, "POST", "/api/v1/nodes", &p.admin, node).await;
    page.hears("nodes").await;
    let uri = format!("/api/v1/nodes/{}", node["node"]["id"]);
    call(&p.app, "DELETE", &uri, &p.admin, Value::Null).await;
    page.hears("nodes").await;

    p.state.logs.append("m1", "test", None, "something");
    page.hears("logs").await;
    let stats = SystemStats::default();
    p.state
        .machines
        .record_metrics_batch("m1", "boot", 1, 0, &stats, &[], &[], "[]")
        .unwrap();
    page.hears("metrics").await;
    p.state
        .upgrades
        .start(&p.state, vec!["m1".into()], "v9.9.9");
    page.hears("upgrades").await;
    // Asking does not count as a change.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let mut page = Page::open(&p).await;
    for uri in ["machines", "nodes", "logs", "overview"] {
        call(
            &p.app,
            "GET",
            &format!("/api/v1/{uri}"),
            &p.admin,
            Value::Null,
        )
        .await;
    }
    page.is_quiet().await;
}

#[tokio::test]
async fn only_admins_listen_and_not_for_longer_than_their_token_lasts() {
    let p = panel().await;
    let anyone = send(&p.app, "GET", EVENTS, "", Value::Null).await;
    assert_eq!(anyone.status(), StatusCode::UNAUTHORIZED);
    let account = json!({ "username": "alice", "display_name": "Alice", "email": "",
                          "password": "password123" });
    let alice = call(&p.app, "POST", "/api/v1/auth/register", "", account).await;
    let token = alice["token"].as_str().unwrap();
    let user = send(&p.app, "GET", EVENTS, token, Value::Null).await;
    assert_eq!(user.status(), StatusCode::FORBIDDEN);

    let mut page = Page::open(&p).await;
    tokio::time::pause();
    let opened = tokio::time::Instant::now();
    let mut beats = 0;
    while let Some(text) = page.next().await {
        assert!(text.starts_with(':'), "{text}");
        beats += 1;
    }
    assert_eq!(opened.elapsed().as_secs() / 60, 15);
    assert!(beats >= 55, "{beats} signs of life");
}
