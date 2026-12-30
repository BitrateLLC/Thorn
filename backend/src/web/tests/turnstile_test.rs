//! Cloudflare Turnstile end to end, against a local stand-in for Cloudflare.

mod common;

use axum::Json;
use http::StatusCode;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use thorn_data::{Database, run_migrations};
use thorn_web::{AppState, build_router};
use tokio::net::TcpListener;

const GOOD_SECRET: &str = "secret-1";

/// Accepts tokens starting with `ok`, each one once, for the right secret.
async fn cloudflare() -> String {
    let seen = Arc::new(Mutex::new(HashSet::new()));
    let router = axum::Router::new().route(
        "/siteverify",
        axum::routing::post(move |Json(req): Json<Value>| async move {
            let error = if req["secret"] != GOOD_SECRET {
                "invalid-input-secret"
            } else if !req["response"].as_str().unwrap().starts_with("ok") {
                "invalid-input-response"
            } else if !seen.lock().unwrap().insert(req["response"].to_string()) {
                "timeout-or-duplicate"
            } else {
                return Json(json!({ "success": true, "error-codes": [] }));
            };
            Json(json!({ "success": false, "error-codes": [error] }))
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}/siteverify")
}

async fn state() -> AppState {
    let conn = Database::open_sqlite(":memory:").expect("sqlite");
    run_migrations(&conn).expect("migrations");
    let mut state = AppState::with_options(conn, false, true);
    state.turnstile.verify_url = cloudflare().await;
    state
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    auth: Option<&str>,
    captcha: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    use tower::ServiceExt;
    let mut req = http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = auth {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    if let Some(t) = captcha {
        req = req.header("x-turnstile-token", t);
    }
    let resp = app
        .clone()
        .oneshot(req.body(axum::body::Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, common::open(status, &bytes))
}

async fn setup_admin(app: &axum::Router) -> String {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/auth/setup",
        None,
        None,
        json!({ "username": "admin", "password": "admin-password" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["token"].as_str().unwrap().to_string()
}

async fn save(app: &axum::Router, admin: &str, body: Value) -> (StatusCode, Value) {
    call(
        app,
        "PUT",
        "/api/v1/system/turnstile",
        Some(admin),
        None,
        body,
    )
    .await
}

async fn login(app: &axum::Router, captcha: Option<&str>) -> StatusCode {
    let body = json!({ "username": "admin", "password": "admin-password", "target": "admin" });
    call(app, "POST", "/api/v1/auth/login", None, captcha, body)
        .await
        .0
}

async fn site_key(app: &axum::Router) -> Value {
    call(app, "GET", "/api/v1/auth/config", None, None, Value::Null)
        .await
        .1["turnstile_site_key"]
        .clone()
}

fn keys(secret: &str, token: &str) -> Value {
    json!({ "enabled": true, "site_key": "site-1", "secret_key": secret, "token": token })
}

#[tokio::test]
async fn public_forms_need_a_fresh_token_once_it_is_on() {
    let app = build_router(state().await, None);
    let admin = setup_admin(&app).await;
    assert_eq!(login(&app, None).await, StatusCode::OK);
    assert_eq!(site_key(&app).await, "");

    let (status, view) = save(&app, &admin, keys(GOOD_SECRET, "ok-setup")).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(
        view,
        json!({ "enabled": true, "site_key": "site-1", "secret_set": true })
    );
    assert_eq!(site_key(&app).await, "site-1");

    assert_eq!(login(&app, None).await, StatusCode::BAD_REQUEST);
    assert_eq!(login(&app, Some("forged")).await, StatusCode::BAD_REQUEST);
    assert_eq!(login(&app, Some("ok-1")).await, StatusCode::OK);
    assert_eq!(login(&app, Some("ok-1")).await, StatusCode::BAD_REQUEST);

    let public = [
        (
            "/api/v1/auth/register",
            json!({ "username": "alice", "password": "password123" }),
        ),
        (
            "/api/v1/auth/email-code",
            json!({ "purpose": "reset", "account": "admin" }),
        ),
        (
            "/api/v1/auth/email-login/code",
            json!({ "account": "admin" }),
        ),
    ];
    for (uri, body) in public {
        let (status, reply) = call(&app, "POST", uri, None, None, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(reply["message"], "请先完成人机验证", "{uri}");
    }
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        None,
        Some("ok-2"),
        json!({ "username": "alice", "password": "password123" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn a_third_party_sign_in_starts_with_the_check() {
    let app = build_router(state().await, None);
    let admin = setup_admin(&app).await;
    let telegram = json!({ "public_url": "https://panel.example.com", "providers": [{
        "code": "tg", "kind": "telegram", "name": "Telegram", "enabled": true,
        "config": { "bot_token": "123:abc" } }] });
    let uri = "/api/v1/system/signin";
    let (status, body) = call(&app, "PUT", uri, Some(&admin), None, telegram).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let start = |captcha: Option<&'static str>| {
        let uri = "/api/v1/auth/external/tg/start";
        call(&app, "POST", uri, None, captcha, json!({}))
    };
    assert_eq!(start(None).await.0, StatusCode::OK, "the check is off");

    save(&app, &admin, keys(GOOD_SECRET, "ok-setup")).await;
    let (status, reply) = start(None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(reply["message"], "请先完成人机验证");
    assert_eq!(start(Some("forged")).await.0, StatusCode::BAD_REQUEST);
    let (status, reply) = start(Some("ok-1")).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert!(reply["state"].is_string(), "{reply}");
    assert_eq!(start(Some("ok-1")).await.0, StatusCode::BAD_REQUEST);

    // Adding the account from inside the portal: whoever is signed in passed the check.
    let uri = "/api/v1/auth/security/identities/tg/start";
    let (status, body) = call(&app, "POST", uri, Some(&admin), None, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn keys_that_do_not_work_are_not_saved() {
    let app = build_router(state().await, None);
    let admin = setup_admin(&app).await;
    for bad in [
        keys("", "ok-1"),
        keys("wrong", "ok-2"),
        keys(GOOD_SECRET, ""),
        keys(GOOD_SECRET, "forged"),
    ] {
        let (status, body) = save(&app, &admin, bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert_eq!(login(&app, None).await, StatusCode::OK);

    // Saving again without changes keeps the secret and needs no token.
    save(&app, &admin, keys(GOOD_SECRET, "ok-3")).await;
    let (status, view) = save(&app, &admin, keys("", "")).await;
    assert_eq!(
        (status, &view["secret_set"]),
        (StatusCode::OK, &json!(true))
    );
    // A new site key has to prove itself; turning the check off does not.
    let mut other = keys("", "");
    other["site_key"] = json!("site-2");
    assert_eq!(save(&app, &admin, other).await.0, StatusCode::BAD_REQUEST);
    let off = json!({ "enabled": false, "site_key": "site-1" });
    assert_eq!(save(&app, &admin, off).await.0, StatusCode::OK);
    assert_eq!(login(&app, None).await, StatusCode::OK);
}

#[tokio::test]
async fn an_unreachable_cloudflare_blocks_logins_until_the_check_is_overridden() {
    let mut state = state().await;
    let app = build_router(state.clone(), None);
    let admin = setup_admin(&app).await;
    save(&app, &admin, keys(GOOD_SECRET, "ok-setup")).await;

    state.turnstile.verify_url = "http://127.0.0.1:1/siteverify".into();
    let app = build_router(state.clone(), None);
    assert_eq!(
        login(&app, Some("ok-1")).await,
        StatusCode::INTERNAL_SERVER_ERROR
    );

    // THORN_TURNSTILE=false
    state.turnstile.allowed = false;
    let app = build_router(state, None);
    assert_eq!(login(&app, None).await, StatusCode::OK);
    assert_eq!(site_key(&app).await, "");
}
