//! Upgrading Rose from the panel, with fake agents and a fake releases page.

mod common;

use futures_util::{SinkExt, StreamExt};
use http::StatusCode;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::time::Duration;
use thorn_data::{Database, run_migrations};
use thorn_web::modules::machines::contracts::CreateMachineReq;
use thorn_web::modules::machines::features::create_machine;
use thorn_web::modules::upgrades::Upgrades;
use thorn_web::{AppState, build_router};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMsg;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

struct Panel {
    state: AppState,
    app: axum::Router,
    addr: SocketAddr,
    admin: String,
}

async fn serve(app: axum::Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let service = app.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });
    addr
}

/// Like github.com: "latest" redirects to the page of the newest release.
async fn releases_page(tag: &'static str) -> String {
    use axum::response::Redirect;
    use axum::routing::get;
    let to = format!("/rose/releases/tag/{tag}");
    let app = axum::Router::new()
        .route(
            "/rose/releases/latest",
            get(move || async move { Redirect::temporary(&to) }),
        )
        .route("/rose/releases/tag/{tag}", get(|| async { "a release" }));
    format!("http://{}/rose/releases/latest", serve(app).await)
}

async fn call(
    panel: &Panel,
    method: &str,
    uri: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value) {
    use tower::ServiceExt;
    let req = http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"))
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let resp = panel.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, common::open(status, &bytes))
}

async fn panel(machines: &[&str]) -> Panel {
    let conn = Database::open_sqlite(":memory:").unwrap();
    run_migrations(&conn).unwrap();
    let mut state = AppState::with_options(conn, false, false);
    state.upgrades = Upgrades::new(&releases_page("v0.2.0").await);
    state.upgrades.answer_timeout = Duration::from_millis(1500);
    for id in machines {
        let req = json!({ "machine_id": id, "name": id, "token": id });
        let req: CreateMachineReq = serde_json::from_value(req).unwrap();
        create_machine(&state, req).await.unwrap();
    }
    let app = build_router(state.clone(), None);
    let addr = serve(app.clone()).await;
    let mut panel = Panel {
        state,
        app,
        addr,
        admin: String::new(),
    };
    let account = json!({ "username": "admin", "password": "admin-password" });
    let (_, reply) = call(&panel, "POST", "/api/v1/auth/setup", "", account).await;
    panel.admin = reply["token"].as_str().unwrap().to_string();
    panel
}

struct Agent {
    ws: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
}

impl Agent {
    async fn connect(panel: &Panel, id: &str, version: &str, self_upgrade: Option<bool>) -> Self {
        let mut hello = json!({ "type": "hello", "machine_id": id, "version": version });
        if let Some(yes) = self_upgrade {
            hello["self_upgrade"] = json!(yes);
        }
        Self::greet(panel, id, hello).await.0
    }

    /// Connects and returns the first state as well.
    async fn greet(panel: &Panel, id: &str, hello: Value) -> (Self, Value) {
        let url = format!("ws://{}/api/v1/agent/ws", panel.addr);
        let mut req = url.into_client_request().unwrap();
        let headers = req.headers_mut();
        headers.insert("Authorization", format!("Bearer {id}").parse().unwrap());
        headers.insert("X-Rose-Machine-Id", id.parse().unwrap());
        let (ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
        let mut agent = Self { ws };
        agent.send(hello).await;
        // Its first state says that the hello has been handled.
        let first = agent.next("sync_nodes").await.expect("first state");
        (agent, first)
    }

    async fn send(&mut self, msg: Value) {
        self.ws
            .send(WsMsg::Text(msg.to_string().into()))
            .await
            .unwrap();
    }

    async fn next(&mut self, kind: &str) -> Option<Value> {
        let next = async {
            loop {
                let text = self.ws.next().await?.ok()?.into_text().ok()?;
                match serde_json::from_str::<Value>(&text) {
                    Ok(msg) if msg["type"] == kind => return Some(msg),
                    _ => {}
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(5), next)
            .await
            .ok()?
    }

    /// Takes the upgrade request and confirms it; returns its id.
    async fn accept(&mut self) -> String {
        let msg = self.next("upgrade").await.expect("an upgrade request");
        assert_eq!(msg["version"], "v0.2.0");
        let id = msg["id"].as_str().unwrap().to_string();
        self.status(&id, "accepted", None).await;
        id
    }

    async fn status(&mut self, id: &str, status: &str, error: Option<&str>) {
        self.send(json!({ "type": "upgrade_status", "id": id, "status": status, "error": error }))
            .await;
    }
}

async fn start(panel: &Panel, ids: &[&str]) -> (StatusCode, Value) {
    let body = json!({ "machine_ids": ids });
    call(panel, "POST", "/api/v1/upgrades", &panel.admin, body).await
}

/// `state` or `state/reason` of the machine's upgrade, once it is `wanted`.
async fn expect_state(panel: &Panel, id: &str, wanted: &str) {
    let mut seen = String::new();
    for _ in 0..100 {
        let (_, view) = call(panel, "GET", "/api/v1/upgrades", &panel.admin, Value::Null).await;
        let machines = view["machines"].as_array().unwrap();
        let job = &machines.iter().find(|m| m["machine_id"] == id).unwrap()["job"];
        seen = job["state"].as_str().unwrap_or("none").to_string();
        if let Some(reason) = job["reason"].as_str() {
            seen = format!("{seen}/{reason}");
        }
        if seen == wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("{id} is {seen}, not {wanted}");
}

#[tokio::test]
async fn one_machine_goes_first_and_the_rest_follow() {
    let panel = panel(&["a", "b", "c", "old", "off", "new"]).await;
    let mut a = Agent::connect(&panel, "a", "0.1.9", Some(true)).await;
    let mut b = Agent::connect(&panel, "b", "0.1.9", Some(true)).await;
    let mut c = Agent::connect(&panel, "c", "0.1.9", Some(true)).await;
    let _old = Agent::connect(&panel, "old", "0.1.8", None).await;
    let _new = Agent::connect(&panel, "new", "0.2.0", Some(true)).await;

    let (status, view) = start(&panel, &["a", "b", "c", "old", "off", "new"]).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["latest"], "v0.2.0");
    let flags = |id: &str| {
        let machines = view["machines"].as_array().unwrap();
        let m = machines.iter().find(|m| m["machine_id"] == id).unwrap();
        (m["supported"] == true, m["outdated"] == true)
    };
    assert_eq!(flags("a"), (true, true));
    assert_eq!(flags("old"), (false, true));
    assert_eq!(flags("new"), (true, false));

    let id = a.accept().await;
    // What an agent says about another request, or in other words, changes nothing.
    a.status("someone-else", "done", None).await;
    a.status(&id, "exploded", None).await;
    expect_state(&panel, "a", "running").await;
    expect_state(&panel, "b", "queued").await;
    // Asking again does not queue a machine twice.
    start(&panel, &["a", "b"]).await;

    // The host restarts its agent and the new one reports.
    drop(a);
    let mut a = Agent::connect(&panel, "a", "0.2.0", Some(true)).await;
    a.status(&id, "done", None).await;
    let (b_id, c_id) = tokio::join!(b.accept(), c.accept());
    b.status(&b_id, "done", None).await;
    c.status(&c_id, "refused", Some("rose-upgrade.path is not running"))
        .await;

    expect_state(&panel, "a", "done").await;
    expect_state(&panel, "b", "done").await;
    expect_state(&panel, "c", "skipped/host").await;
    expect_state(&panel, "old", "skipped/unsupported").await;
    expect_state(&panel, "off", "skipped/offline").await;
    expect_state(&panel, "new", "skipped/current").await;

    let logs = panel.state.logs.list(Some("a"), 20).unwrap();
    let upgrades = logs.iter().filter(|l| l.event_type == "upgrade").count();
    assert_eq!(upgrades, 2, "requested and done, once each");
}

#[tokio::test]
async fn a_failure_stops_the_rollout() {
    let panel = panel(&["a", "b", "c"]).await;
    let mut a = Agent::connect(&panel, "a", "0.1.9", Some(true)).await;
    let mut b = Agent::connect(&panel, "b", "0.1.9", Some(true)).await;

    start(&panel, &["a", "b"]).await;
    let id = a.accept().await;
    a.status(&id, "failed", Some("rolled back to previous binary"))
        .await;
    expect_state(&panel, "a", "failed/host").await;
    expect_state(&panel, "b", "skipped/stopped").await;

    // A new attempt starts over. This time the agent stays silent, and what it says once
    // the panel has given up still counts.
    start(&panel, &["b"]).await;
    let request = b.next("upgrade").await.unwrap();
    expect_state(&panel, "b", "failed/no_answer").await;
    b.status(request["id"].as_str().unwrap(), "done", None)
        .await;
    expect_state(&panel, "b", "done").await;
}

#[tokio::test]
async fn upgrading_needs_the_permission_to_change_the_machine() {
    let panel = panel(&["a"]).await;
    let _a = Agent::connect(&panel, "a", "0.1.9", Some(true)).await;
    let group = json!({ "slug": "watchers", "name": "watchers", "description": "",
        "enabled": true, "grants": [
            { "code": "admin:read", "effect": "allow" },
            { "code": "machines:read", "effect": "allow" },
        ],
        "policies": [] });
    let (status, group) = call(&panel, "POST", "/api/v1/groups", &panel.admin, group).await;
    assert_eq!(status, StatusCode::CREATED, "{group}");
    let user = json!({ "username": "watcher", "password": "watcher-password",
        "display_name": "", "group_id": group["id"], "enabled": true });
    let (status, body) = call(&panel, "POST", "/api/v1/users", &panel.admin, user).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let login = json!({ "username": "watcher", "password": "watcher-password", "target": "admin" });
    let (_, session) = call(&panel, "POST", "/api/v1/auth/login", "", login).await;
    let watcher = session["token"].as_str().expect("signed in");

    let ids = json!({ "machine_ids": ["a"] });
    let (status, _) = call(&panel, "GET", "/api/v1/upgrades", watcher, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    for (uri, body) in [
        ("/api/v1/upgrades", ids),
        ("/api/v1/upgrades/check", Value::Null),
    ] {
        let (status, _) = call(&panel, "POST", uri, watcher, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    let (status, _) = start(&panel, &["nope"]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn allow_rules_wait_until_the_agent_knows_them() {
    let panel = panel(&["m1"]).await;
    let allow = json!({ "host": "203.0.113.5", "port": 443, "action": "allow" });
    let reject = json!({ "cidr": "198.51.100.0/24" });
    let save = async |rules: Value| {
        let body = json!({ "routing": { "rules": rules } });
        let uri = "/api/v1/machines/m1/routing";
        let (status, result) = call(&panel, "PUT", uri, &panel.admin, body).await;
        assert_eq!(status, StatusCode::OK, "{result}");
        result["needs_upgrade"].as_bool().unwrap()
    };
    assert!(!save(json!([allow, reject])).await, "nobody is connected");

    let old = json!({ "type": "hello", "machine_id": "m1", "version": "0.1.9" });
    let (mut agent, first) = Agent::greet(&panel, "m1", old.clone()).await;
    assert_eq!(first["routing"]["rules"], json!([reject]));
    assert!(save(json!([reject, allow])).await);
    let state = agent.next("sync_nodes").await.expect("the new revision");
    assert_eq!(state["routing"]["rules"], json!([reject]));
    assert!(!save(json!([reject])).await);

    // Routing without rules stays as it is: `"rules": null` is an error to every agent.
    let routing = json!({ "block_private": false });
    let uri = "/api/v1/machines/m1/routing";
    let body = json!({ "routing": routing });
    call(&panel, "PUT", uri, &panel.admin, body).await;
    let state = agent.next("sync_nodes").await.expect("the new revision");
    let state = match &state["routing"]["rules"] {
        // The state for the rules saved just before.
        Value::Array(_) => agent.next("sync_nodes").await.expect("the new revision"),
        _ => state,
    };
    assert_eq!(state["routing"], routing);

    // After its upgrade the same machine gets what had to wait.
    save(json!([allow, reject])).await;
    let mut new = old;
    new["allow_rules"] = json!(true);
    let (mut agent, first) = Agent::greet(&panel, "m1", new).await;
    assert_eq!(first["routing"]["rules"], json!([allow, reject]));
    assert!(!save(json!([allow])).await);
    let state = agent.next("sync_nodes").await.expect("the new revision");
    assert_eq!(state["routing"]["rules"], json!([allow]));
}
