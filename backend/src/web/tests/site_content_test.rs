//! Home page questions and announcements: who may read and write them, and what readers get.

use http::StatusCode;
use serde_json::{Value, json};
use thorn_data::{Database, run_migrations};
use thorn_web::{AppState, build_router};

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    use tower::ServiceExt;
    let mut req = http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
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
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// The app with an administrator and an ordinary user signed in.
async fn setup() -> (axum::Router, String, String) {
    let conn = Database::open_sqlite(":memory:").unwrap();
    run_migrations(&conn).unwrap();
    let app = build_router(AppState::with_options(conn, false, true), None);
    let (status, admin) = call(
        &app,
        "POST",
        "/api/v1/auth/setup",
        None,
        json!({ "username": "admin", "password": "admin-password" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{admin}");
    let (_, user) = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        None,
        json!({ "username": "alice", "password": "password123", "email": "" }),
    )
    .await;
    let token = |v: &Value| v["token"].as_str().unwrap().to_string();
    (app, token(&admin), token(&user))
}

fn texts(list: &Value, field: &str) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| v[field].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn questions_are_managed_in_the_console_and_shown_on_the_home_page() {
    let (app, admin, user) = setup().await;
    let admin = Some(admin.as_str());
    let public = async || {
        call(&app, "GET", "/api/v1/public/faqs", None, Value::Null)
            .await
            .1
    };
    // The questions the page always had are there from the start.
    assert_eq!(public().await.as_array().unwrap().len(), 4);

    let new = json!({ "question": " 怎么退款？ ", "answer": "提交工单。", "enabled": true });
    let (status, created) = call(&app, "POST", "/api/v1/faqs", admin, new.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["question"], "怎么退款？");
    assert_eq!(texts(&public().await, "question")[4], "怎么退款？");

    // Last goes first; a list that no longer matches is refused.
    let (_, all) = call(&app, "GET", "/api/v1/faqs", admin, Value::Null).await;
    let mut ids: Vec<i64> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_i64().unwrap())
        .collect();
    ids.rotate_right(1);
    let order = |ids: &[i64]| json!({ "ids": ids });
    let (status, _) = call(&app, "PUT", "/api/v1/faqs/order", admin, order(&ids)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(texts(&public().await, "question")[0], "怎么退款？");
    let (status, _) = call(&app, "PUT", "/api/v1/faqs/order", admin, order(&ids[1..])).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Off means gone from the home page only.
    let uri = format!("/api/v1/faqs/{}", created["id"]);
    let off = json!({ "question": "怎么退款？", "answer": "提交工单。", "enabled": false });
    assert_eq!(call(&app, "PUT", &uri, admin, off).await.0, StatusCode::OK);
    assert_eq!(public().await.as_array().unwrap().len(), 4);
    assert_eq!(
        call(&app, "DELETE", &uri, admin, Value::Null).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, "DELETE", &uri, admin, Value::Null).await.0,
        StatusCode::NOT_FOUND
    );

    let blank = json!({ "question": "  ", "answer": "x", "enabled": true });
    assert_eq!(
        call(&app, "POST", "/api/v1/faqs", admin, blank).await.0,
        StatusCode::BAD_REQUEST
    );
    let (status, _) = call(&app, "POST", "/api/v1/faqs", Some(&user), new.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        call(&app, "POST", "/api/v1/faqs", None, new).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn announcements_reach_the_people_they_are_meant_for() {
    let (app, admin, user) = setup().await;
    let admin = Some(admin.as_str());
    let notice = |title: &str, audience: &str, enabled: bool| {
        json!({
            "title": title, "body": "正文", "audience": audience,
            "display": "popup", "enabled": enabled
        })
    };
    let uri = "/api/v1/announcements";
    for (title, audience, enabled) in [
        ("全站", "all", true),
        ("用户", "users", true),
        ("草稿", "all", false),
    ] {
        let (status, body) = call(&app, "POST", uri, admin, notice(title, audience, enabled)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    let (_, visitors) = call(
        &app,
        "GET",
        "/api/v1/public/announcements",
        None,
        Value::Null,
    )
    .await;
    assert_eq!(texts(&visitors, "title"), ["全站"]);
    assert!(visitors[0].get("audience").is_none());
    let portal = "/api/v1/portal/announcements";
    let (_, users) = call(&app, "GET", portal, Some(&user), Value::Null).await;
    assert_eq!(texts(&users, "title"), ["用户", "全站"]);
    assert_eq!(
        call(&app, "GET", portal, None, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );

    // A draft has no publish time until it is turned on; edits after that keep it.
    let (_, all) = call(&app, "GET", uri, admin, Value::Null).await;
    assert_eq!(texts(&all, "title"), ["草稿", "用户", "全站"]);
    assert!(all[0]["published_at"].is_null());
    let draft = format!("{uri}/{}", all[0]["id"]);
    let (_, on) = call(&app, "PUT", &draft, admin, notice("上线", "all", true)).await;
    assert!(on["published_at"].is_i64(), "{on}");
    let (_, edited) = call(&app, "PUT", &draft, admin, notice("改字", "all", true)).await;
    assert_eq!(edited["published_at"], on["published_at"]);
    // Pushing it again gives it a new publish time.
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let mut again = notice("改字", "all", true);
    again["republish"] = json!(true);
    let (_, pushed) = call(&app, "PUT", &draft, admin, again).await;
    assert!(pushed["published_at"].as_i64() > on["published_at"].as_i64());

    let bad = json!({
        "title": "x", "body": "y", "audience": "nobody", "display": "popup", "enabled": true
    });
    assert!(
        call(&app, "POST", uri, admin, bad)
            .await
            .0
            .is_client_error()
    );
    let (status, _) = call(&app, "POST", uri, Some(&user), notice("x", "all", true)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        call(&app, "GET", uri, Some(&user), Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, "DELETE", &draft, admin, Value::Null).await.0,
        StatusCode::OK
    );
    let (_, left) = call(&app, "GET", uri, admin, Value::Null).await;
    assert_eq!(left.as_array().unwrap().len(), 2);
}
