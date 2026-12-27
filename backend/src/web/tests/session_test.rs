//! Access and refresh tokens: how a session is renewed, and everything that ends it.

mod common;
#[path = "common/db.rs"]
mod db;

use axum::Router;
use http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use thorn_data::{SqlValue, run_migrations};
use thorn_web::{AppState, build_router};

const ME: &str = "/api/v1/auth/me";
const REFRESH: &str = "/api/v1/auth/refresh";
const LOGOUT: &str = "/api/v1/auth/logout";

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Reply {
    fn access(&self) -> String {
        self.body["token"].as_str().expect("signed in").to_string()
    }

    fn set_cookie(&self) -> &str {
        let mut all = self.headers.get_all("set-cookie").iter();
        let cookie = all.next().expect("a cookie").to_str().unwrap();
        assert!(all.next().is_none());
        cookie
    }

    /// The cookie as the browser sends it back.
    fn cookie(&self) -> String {
        self.set_cookie().split(';').next().unwrap().to_string()
    }
}

async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Value,
) -> Reply {
    use tower::ServiceExt;
    let mut req = http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    let resp = app
        .clone()
        .oneshot(req.body(axum::body::Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let (status, headers) = (resp.status(), resp.headers().clone());
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    Reply {
        status,
        headers,
        body: common::open(status, &bytes),
    }
}

async fn refresh(app: &Router, cookie: &str) -> Reply {
    call(app, "POST", REFRESH, &[("cookie", cookie)], Value::Null).await
}

async fn me(app: &Router, access: &str) -> StatusCode {
    let auth = format!("Bearer {access}");
    call(app, "GET", ME, &[("authorization", &auth)], Value::Null)
        .await
        .status
}

struct Panel {
    app: Router,
    state: AppState,
    admin: Reply,
}

async fn panel() -> Panel {
    let db = db::test_db();
    run_migrations(&db).unwrap();
    let state = AppState::with_options(db, false, true);
    let app = build_router(state.clone(), None);
    let body = json!({ "username": "admin", "password": "admin-password" });
    let admin = call(&app, "POST", "/api/v1/auth/setup", &[], body).await;
    assert_eq!(admin.status, StatusCode::CREATED);
    Panel { app, state, admin }
}

impl Panel {
    async fn register(&self, username: &str) -> Reply {
        let body = json!({ "username": username, "password": "password123" });
        let r = call(&self.app, "POST", "/api/v1/auth/register", &[], body).await;
        assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
        r
    }

    async fn login(&self, username: &str) -> Reply {
        let body = json!({ "username": username, "password": "password123" });
        let r = call(&self.app, "POST", "/api/v1/auth/login", &[], body).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
        r
    }

    /// Lets `secs` pass for every session.
    fn wait(&self, secs: i64) {
        for sql in [
            "UPDATE user_sessions SET rotated_at = rotated_at - ?1, expires_at = expires_at - ?1",
            "UPDATE user_access_tokens SET expires_at = expires_at - ?1",
        ] {
            self.state.db.execute(sql, &[SqlValue::from(secs)]).unwrap();
        }
    }

    fn count(&self, table: &str) -> i64 {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        let row = self.state.db.query_one(&sql, &[]).unwrap().unwrap();
        row.get_i64(0).unwrap()
    }
}

#[tokio::test]
async fn using_the_panel_keeps_a_session_alive() {
    let p = panel().await;
    let first = p.register("alice").await;
    assert_eq!(first.body["expires_in"], 900);
    let shown = first.body.to_string();
    let secret = first.cookie().split('.').nth(1).unwrap().to_string();
    assert!(!shown.contains(&secret), "only the cookie has it: {shown}");
    let cookie = first.set_cookie();
    for part in [
        "HttpOnly",
        "SameSite=Strict",
        "Path=/api/v1/auth",
        "Max-Age=604800",
    ] {
        assert!(cookie.contains(part), "{cookie}");
    }
    assert!(!cookie.contains("Secure"), "plain HTTP: {cookie}");
    assert_eq!(me(&p.app, &first.access()).await, StatusCode::OK);
    // The two kinds of token do not stand in for each other.
    assert_eq!(me(&p.app, &secret).await, StatusCode::UNAUTHORIZED);

    // Right away, a refresh gives another access token and keeps the cookie.
    let again = refresh(&p.app, &first.cookie()).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.cookie(), first.cookie());
    assert_ne!(again.access(), first.access());
    assert_eq!(again.body["user"]["username"], "alice");
    assert_eq!(
        me(&p.app, &first.access()).await,
        StatusCode::OK,
        "other tabs"
    );

    // Access tokens run out by themselves.
    p.wait(901);
    assert_eq!(me(&p.app, &first.access()).await, StatusCode::UNAUTHORIZED);

    // Six days, every time: more than the seven a session lasts unused.
    let mut cookie = first.cookie();
    for _ in 0..3 {
        p.wait(6 * 86_400);
        let next = refresh(&p.app, &cookie).await;
        assert_eq!(next.status, StatusCode::OK);
        assert_ne!(next.cookie(), cookie, "a new one each time");
        assert!(next.set_cookie().contains("Max-Age=604800"));
        assert_eq!(me(&p.app, &next.access()).await, StatusCode::OK);
        cookie = next.cookie();
    }
    p.wait(7 * 86_400);
    let over = refresh(&p.app, &cookie).await;
    assert_eq!(over.status, StatusCode::UNAUTHORIZED);
    assert!(over.set_cookie().contains("Max-Age=0"));

    // Signing in clears away what has expired.
    p.login("alice").await;
    assert_eq!(
        (p.count("user_sessions"), p.count("user_access_tokens")),
        (1, 1)
    );
}

#[tokio::test]
async fn a_copied_refresh_token_ends_the_session() {
    let p = panel().await;
    let first = p.register("alice").await;
    p.wait(100);

    // Tabs that refresh together, or an answer that got lost: both get the same new token.
    let old = first.cookie();
    let (a, b) = tokio::join!(refresh(&p.app, &old), refresh(&p.app, &old));
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK));
    assert_eq!(a.cookie(), b.cookie());
    assert_ne!(a.cookie(), first.cookie());

    // Later the old one can only be a copy, and nobody knows which side is the thief.
    p.wait(100);
    let other = p.login("alice").await;
    let copy = refresh(&p.app, &first.cookie()).await;
    assert_eq!(copy.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        refresh(&p.app, &a.cookie()).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(me(&p.app, &a.access()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        me(&p.app, &other.access()).await,
        StatusCode::OK,
        "another sign-in"
    );

    // The same for one that was replaced several times over.
    let mut cookie = other.cookie();
    for _ in 0..3 {
        p.wait(100);
        cookie = refresh(&p.app, &cookie).await.cookie();
    }
    assert_eq!(
        refresh(&p.app, &other.cookie()).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        refresh(&p.app, &cookie).await.status,
        StatusCode::UNAUTHORIZED
    );

    for bad in [
        "",
        "thorn_refresh=",
        "thorn_refresh=x",
        "thorn_refresh=a.b",
        "other=a.b",
    ] {
        assert_eq!(
            refresh(&p.app, bad).await.status,
            StatusCode::UNAUTHORIZED,
            "{bad}"
        );
    }
}

#[tokio::test]
async fn what_ends_a_session_ends_it_at_once() {
    let p = panel().await;
    let gone = async |r: &Reply| {
        assert_eq!(me(&p.app, &r.access()).await, StatusCode::UNAUTHORIZED);
        assert_eq!(
            refresh(&p.app, &r.cookie()).await.status,
            StatusCode::UNAUTHORIZED
        );
    };
    let as_admin = format!("Bearer {}", p.admin.access());

    // Signing out works with the cookie alone, when the access token has run out.
    let alice = p.register("alice").await;
    let out = call(
        &p.app,
        "POST",
        LOGOUT,
        &[("cookie", &alice.cookie())],
        Value::Null,
    )
    .await;
    assert_eq!(out.status, StatusCode::OK);
    assert!(
        out.set_cookie().starts_with("thorn_refresh=;") && out.set_cookie().contains("Max-Age=0")
    );
    gone(&alice).await;

    // A new password signs out everywhere else.
    let (here, there) = (p.login("alice").await, p.login("alice").await);
    let auth = format!("Bearer {}", here.access());
    let body = json!({ "display_name": "A", "email": "", "current_password": "password123", "new_password": "password456" });
    let r = call(
        &p.app,
        "PUT",
        "/api/v1/auth/profile",
        &[("authorization", &auth)],
        body,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    gone(&there).await;
    assert_eq!(refresh(&p.app, &here.cookie()).await.status, StatusCode::OK);

    // A disabled account.
    let id = here.body["user"]["id"].as_i64().unwrap();
    let body = json!({ "user_ids": [id], "enabled": false });
    let r = call(
        &p.app,
        "POST",
        "/api/v1/users/enabled",
        &[("authorization", &as_admin)],
        body,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    gone(&here).await;

    // A deleted one.
    let bob = p.register("bob").await;
    let uri = format!("/api/v1/users/{}", bob.body["user"]["id"]);
    let r = call(
        &p.app,
        "DELETE",
        &uri,
        &[("authorization", &as_admin)],
        Value::Null,
    )
    .await;
    assert!(r.status.is_success(), "{}", r.body);
    gone(&bob).await;
}

#[tokio::test]
async fn refresh_cookies_stay_on_the_panels_own_pages() {
    let p = panel().await;
    let cookie = p.admin.cookie();
    let from = async |uri: &str, headers: &[(&str, &str)]| {
        let mut all = vec![("cookie", cookie.as_str())];
        all.extend(headers);
        call(&p.app, "POST", uri, &all, Value::Null).await
    };
    for site in ["cross-site", "same-site", "none"] {
        let r = from(REFRESH, &[("sec-fetch-site", site)]).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert!(!r.headers.contains_key("set-cookie"), "still signed in");
        from(LOGOUT, &[("sec-fetch-site", site)]).await;
    }
    let ok = from(
        REFRESH,
        &[
            ("sec-fetch-site", "same-origin"),
            ("origin", "https://panel.example"),
        ],
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK);
    assert!(ok.set_cookie().ends_with("; Secure"), "over HTTPS");
    assert_eq!(ok.body["scope"], "admin");
}

/// serde_json before 1.0.157 could be made to use up the stack, and so end the panel, with
/// one request from anyone (RUSTSEC-2026-0650).
#[tokio::test]
async fn deeply_nested_json_does_not_bring_the_panel_down() {
    let p = panel().await;
    let mut nested = "1".to_string();
    for _ in 0..150 {
        let text = format!("{}{nested}{}", "[".repeat(120), "]".repeat(120))
            .replace('\\', "\\u005c")
            .replace('"', "\\u0022");
        nested = format!(r#"{{"$serde_json::private::RawValue":"{text}"}}"#);
    }
    let body = format!(r#"{{"state":"x","data":{{"id":{nested}}}}}"#);
    assert!(body.len() < 2 * 1024 * 1024, "within the size limit");
    use tower::ServiceExt;
    let req = http::Request::post("/api/v1/auth/external/telegram/widget")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body))
        .unwrap();
    let resp = p.app.clone().oneshot(req).await.unwrap();
    assert!(resp.status().is_client_error());
}

#[tokio::test]
async fn passwords_cannot_be_tried_out_all_at_once() {
    let p = panel().await;
    p.register("alice").await;
    let try_with = async |name: &str, password: &str| {
        let body = json!({ "username": name, "password": password });
        call(&p.app, "POST", "/api/v1/auth/login", &[], body)
            .await
            .status
    };
    let tries = futures_util::future::join_all((0..30).map(|_| try_with("alice", "wrong"))).await;
    let checked = tries.iter().filter(|s| **s == StatusCode::UNAUTHORIZED);
    assert_eq!(checked.count(), 10);
    assert_eq!(
        try_with("alice", "password123").await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(try_with("nobody", "wrong").await, StatusCode::UNAUTHORIZED);
}

/// One address going through many usernames.
#[tokio::test]
async fn an_address_cannot_try_a_password_on_everyone() {
    let mut p = panel().await;
    p.state.trust_proxy = true;
    let app = build_router(p.state.clone(), None);
    let try_from = async |ip: &str, i: usize| {
        let body = json!({ "username": format!("someone-{i}"), "password": "wrong" });
        let headers = [("x-forwarded-for", ip)];
        call(&app, "POST", "/api/v1/auth/login", &headers, body)
            .await
            .status
    };
    let tries = futures_util::future::join_all((0..110).map(|i| try_from("203.0.113.9", i))).await;
    let refused = tries
        .iter()
        .filter(|s| **s == StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.count(), 10);
    assert_eq!(try_from("203.0.113.10", 0).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn hashes_from_before_are_renewed_at_sign_in() {
    let p = panel().await;
    p.register("alice").await;
    // "password123" with 1000 rounds.
    let old = "$pbkdf2-sha256$1000$00112233445566778899aabbccddeeff$2d0ecae1ac97559c5afd87c3ac9138f3f688335d9f9f878f0985efbef3f08068";
    let sql = "UPDATE users SET password_hash = ?1 WHERE username = 'alice'";
    p.state.db.execute(sql, &[SqlValue::from(old)]).unwrap();
    p.login("alice").await;
    let sql = "SELECT password_hash FROM users WHERE username = 'alice'";
    let row = p.state.db.query_one(sql, &[]).unwrap().unwrap();
    let new = row.get_string(0).unwrap();
    assert!(new.starts_with("$pbkdf2-sha256$600000$"), "{new}");
    p.login("alice").await;
}

#[tokio::test]
async fn strangers_cannot_fill_the_log_and_pages_cannot_be_framed() {
    use tower::ServiceExt;
    let p = panel().await;
    let before = p.count("sync_logs");
    let addr: std::net::SocketAddr = "127.0.0.1:9".parse().unwrap();
    for id in ["nobody", "nobody-2"] {
        for token in ["", "Bearer x"] {
            let refused = thorn_web::modules::agent::features::authenticate_agent(
                &p.state,
                id,
                token.strip_prefix("Bearer "),
                &addr.to_string(),
            );
            assert!(refused.is_err());
        }
    }
    assert_eq!(p.count("sync_logs"), before);

    let dir = std::env::temp_dir().join(format!("thorn-page-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<title>x</title>").unwrap();
    let app = build_router(p.state.clone(), Some(dir.clone()));
    let get = async |uri: &str| {
        let req = http::Request::get(uri)
            .body(axum::body::Body::empty())
            .unwrap();
        app.clone().oneshot(req).await.unwrap().headers().clone()
    };
    let page = get("/login").await;
    std::fs::remove_dir_all(&dir).unwrap();
    let policy = page["content-security-policy"].to_str().unwrap();
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    assert_eq!(page["x-content-type-options"], "nosniff");
    assert!(
        !get("/api/v1/health")
            .await
            .contains_key("content-security-policy")
    );
}
