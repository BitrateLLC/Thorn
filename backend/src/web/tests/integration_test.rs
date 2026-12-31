mod common;
#[path = "common/db.rs"]
mod db;

use db::{test_db, test_pg};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::net::SocketAddr;
use thorn_data::migrations::migrations_for;
use thorn_data::{Database, SqlValue, run_migrations};
use thorn_web::modules::machines::contracts::CreateMachineReq;
use thorn_web::modules::machines::features as machine_features;
use thorn_web::modules::nodes::contracts::CreateNodeReq;
use thorn_web::modules::nodes::features as node_features;
use thorn_web::{AppState, build_router};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMsg;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

/// The nodes a machine should run, once changed relays have caught up.
fn desired_nodes(state: &AppState, machine_id: &str) -> Vec<Value> {
    thorn_web::modules::subscriptions::forward::reconcile(state).unwrap();
    thorn_web::modules::delivery::build_desired_state(state, machine_id)
        .unwrap()
        .nodes
}

#[test]
fn migrations_are_idempotent_and_persist_schema() {
    let conn = test_db();
    let expected = migrations_for(conn.kind());
    let first = run_migrations(&conn).expect("first migration run");
    assert_eq!(first.len(), expected.len());
    assert_eq!(first.last().unwrap().version, 37);

    let second = run_migrations(&conn).expect("second migration run");
    assert_eq!(second.len(), expected.len());

    let stale: i64 = conn
        .query_one(
            "SELECT COUNT(*) FROM permissions WHERE name LIKE '%发布线路%' OR description LIKE '%发布线路%'",
            &[],
        )
        .unwrap()
        .unwrap()
        .get_i64(0)
        .unwrap();
    assert_eq!(stale, 0, "permission texts say 线路");
}

async fn json_call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Value,
) -> (http::StatusCode, Value) {
    use tower::ServiceExt;
    let resp = app
        .clone()
        .oneshot(
            http::Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, common::open(status, &bytes))
}

/// Runs first-run setup as user `admin` and returns its admin-scope session token.
async fn setup_first_admin(app: &axum::Router, password: &str) -> String {
    let (status, body) = json_call(
        app,
        "POST",
        "/api/v1/auth/setup",
        json!({ "username": "admin", "password": password }),
    )
    .await;
    assert_eq!(status, http::StatusCode::CREATED, "setup failed: {body}");
    body["token"].as_str().unwrap().to_string()
}

/// `common::open` checks the shape of every answer in these tests; here are the ones no
/// handler gives.
#[tokio::test]
async fn answers_without_a_handler_have_the_common_shape_too() {
    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let root = setup_first_admin(&app, "first-admin-pw").await;

    let (status, body) = json_call(&app, "GET", "/api/v1/nowhere", Value::Null).await;
    assert_eq!((status.as_u16(), &body["code"]), (404, &json!(404)));
    assert_eq!(body["message"], "接口不存在");
    let (status, _) = json_call(&app, "DELETE", "/api/v1/auth/login", Value::Null).await;
    assert_eq!(status.as_u16(), 405);
    let (status, body) = json_call(&app, "POST", "/api/v1/auth/login", json!({ "x": 1 })).await;
    assert_eq!(status.as_u16(), 422);
    assert!(body["message"].as_str().unwrap().contains("username"));
    let (status, _) = authed_call(&app, "PUT", "/api/v1/faqs/abc", &root, json!({})).await;
    assert_eq!(status.as_u16(), 400);
}

#[tokio::test]
async fn first_run_setup_creates_the_only_administrator() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);

    let (_, cfg) = json_call(&app, "GET", "/api/v1/auth/config", Value::Null).await;
    assert_eq!(cfg["needs_setup"], true);

    // Nobody can grab the panel through public registration before setup.
    let (status, _) = json_call(
        &app,
        "POST",
        "/api/v1/auth/register",
        json!({ "username": "early", "password": "password123" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = json_call(
        &app,
        "POST",
        "/api/v1/auth/setup",
        json!({ "username": "root", "password": "short" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) = json_call(
        &app,
        "POST",
        "/api/v1/auth/setup",
        json!({ "username": "Root", "display_name": "Owner", "password": "correct-horse" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["scope"], "admin");
    assert_eq!(body["user"]["username"], "root");
    assert_eq!(body["user"]["group_slug"], "administrators");
    assert_eq!(body["user"]["can_access_admin"], true);

    let (_, cfg) = json_call(&app, "GET", "/api/v1/auth/config", Value::Null).await;
    assert_eq!(cfg["needs_setup"], false);

    // Setup is one-shot.
    let (status, _) = json_call(
        &app,
        "POST",
        "/api/v1/auth/setup",
        json!({ "username": "intruder", "password": "intruder-pw" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, _) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "root", "password": "correct-horse", "target": "admin" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn pbac_auth_admin_gate_and_policy_enforcement() {
    use http::{Request, StatusCode};
    use tower::ServiceExt;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");

    // 0. Public registration disabled by default
    let locked_state = AppState::with_options(conn.clone(), false, false);
    let locked_app = build_router(locked_state.clone(), None);
    let reg_disabled = locked_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({ "username": "blocked", "password": "password123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("register disabled");
    assert_eq!(reg_disabled.status(), StatusCode::FORBIDDEN);

    let state = AppState::with_options(conn, false, true);
    assert_eq!(
        thorn_web::modules::iam::features::bootstrap_default_admin(&state).unwrap(),
        None,
        "without THORN_ADMIN_PASSWORD no administrator is created at startup"
    );
    let app = build_router(state.clone(), None);
    let initial_pw = "first-admin-pw";
    let _ = setup_first_admin(&app, initial_pw).await;

    // 1. Unauthenticated request to admin API is rejected with 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/machines")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("unauth resp");
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // 2. Register a normal member -> succeeds for portal, denied admin login and admin APIs
    let reg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "alice",
                        "display_name": "Alice Member",
                        "password": "password123"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("register resp");
    assert_eq!(reg_resp.status(), StatusCode::CREATED);
    let reg_body = axum::body::to_bytes(reg_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let reg_json: Value = common::open(http::StatusCode::OK, &reg_body);
    let member_token = reg_json["token"].as_str().unwrap().to_string();
    assert_eq!(reg_json["user"]["group_slug"], "members");
    assert_eq!(reg_json["user"]["can_access_admin"], false);
    assert_eq!(reg_json["user"]["can_access_portal"], true);

    // Member can access portal summary
    let portal_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/portal/summary")
                .header("authorization", format!("Bearer {member_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("portal summary");
    assert_eq!(portal_resp.status(), StatusCode::OK);

    // Member cannot log in to admin console (403)
    let member_admin_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "alice",
                        "password": "password123",
                        "target": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("member admin login");
    assert_eq!(member_admin_login.status(), StatusCode::FORBIDDEN);

    // Member portal token cannot call admin APIs (403)
    let member_machines = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/machines")
                .header("authorization", format!("Bearer {member_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("member machines");
    assert_eq!(member_machines.status(), StatusCode::FORBIDDEN);

    // 3. Admin logged into PORTAL scope cannot call admin APIs (strict session scope isolation)
    let admin_portal_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "admin",
                        "password": initial_pw,
                        "target": "portal"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("admin portal login");
    assert_eq!(admin_portal_login.status(), StatusCode::OK);
    let admin_portal_body = axum::body::to_bytes(admin_portal_login.into_body(), usize::MAX)
        .await
        .unwrap();
    let admin_portal_token = common::open(http::StatusCode::OK, &admin_portal_body)["token"]
        .as_str()
        .unwrap()
        .to_string();
    let portal_token_to_admin_api = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/machines")
                .header("authorization", format!("Bearer {admin_portal_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("portal token to admin api");
    assert_eq!(portal_token_to_admin_api.status(), StatusCode::FORBIDDEN);

    // 4. Bootstrap admin logs in with target=admin -> succeeds and can manage users & groups
    let admin_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "admin",
                        "password": initial_pw,
                        "target": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("admin login");
    assert_eq!(admin_login.status(), StatusCode::OK);
    let admin_body = axum::body::to_bytes(admin_login.into_body(), usize::MAX)
        .await
        .unwrap();
    let admin_json: Value = common::open(http::StatusCode::OK, &admin_body);
    let admin_token = admin_json["token"].as_str().unwrap().to_string();
    let admin_user_id = admin_json["user"]["id"].as_i64().unwrap();
    let admin_group_id = admin_json["user"]["group_id"].as_i64().unwrap();
    assert_eq!(admin_json["user"]["can_access_admin"], true);
    assert_eq!(admin_json["user"]["session_scope"], "admin");

    // 5. Super-admin group self-lockout is blocked
    let lockout_attempt = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/groups/{admin_group_id}"))
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "name": "超级管理员组",
                        "description": "try lock out",
                        "is_admin": true,
                        "enabled": true,
                        "grants": [],
                        "policies": []
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("lockout attempt");
    assert_eq!(lockout_attempt.status(), StatusCode::BAD_REQUEST);

    // 6. Privilege escalation prevention: user-manager with `users:*` (no `groups:update`)
    let um_group_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/groups")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "slug": "user-managers",
                        "name": "用户管理员组",
                        "is_admin": true,
                        "enabled": true,
                        "grants": [
                            { "code": "admin:read", "effect": "allow" },
                            { "code": "users:read", "effect": "allow" },
                            { "code": "users:create", "effect": "allow" },
                            { "code": "users:update", "effect": "allow" },
                            { "code": "users:delete", "effect": "allow" }
                        ],
                        "policies": []
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("create user-managers group");
    assert_eq!(um_group_resp.status(), StatusCode::CREATED);
    let um_group_id = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(um_group_resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )["id"]
        .as_i64()
        .unwrap();

    let create_um_user = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/users")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "umanager",
                        "display_name": "User Manager",
                        "password": "password123",
                        "group_id": um_group_id
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("create um user");
    assert_eq!(create_um_user.status(), StatusCode::CREATED);
    let um_user_id = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(create_um_user.into_body(), usize::MAX)
            .await
            .unwrap(),
    )["id"]
        .as_i64()
        .unwrap();

    let um_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "umanager",
                        "password": "password123",
                        "target": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("um login");
    assert_eq!(um_login.status(), StatusCode::OK);
    let um_token = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(um_login.into_body(), usize::MAX)
            .await
            .unwrap(),
    )["token"]
        .as_str()
        .unwrap()
        .to_string();

    // Cannot elevate self to administrators
    let self_elevate = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/users/{um_user_id}"))
                .header("authorization", format!("Bearer {um_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "display_name": "Escalated",
                        "group_id": admin_group_id,
                        "enabled": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("self elevate");
    assert_eq!(self_elevate.status(), StatusCode::FORBIDDEN);

    // Cannot reset super-admin password
    let hijack_superadmin = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/users/{admin_user_id}"))
                .header("authorization", format!("Bearer {um_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "display_name": "Pwned",
                        "group_id": admin_group_id,
                        "enabled": true,
                        "password": "hackedpassword"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("hijack superadmin");
    assert_eq!(hijack_superadmin.status(), StatusCode::FORBIDDEN);

    // 7. Region PBAC boundary: cannot hijack US machine by passing region=HK in PUT body
    let hk_group_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/groups")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "slug": "hk-only-ops",
                        "name": "香港运维组",
                        "is_admin": true,
                        "enabled": true,
                        "grants": [
                            { "code": "admin:read", "effect": "allow" }
                        ],
                        "policies": [
                            {
                                "effect": "allow",
                                "actions": ["machines:*", "nodes:*"],
                                "resources": ["machines", "nodes"],
                                "conditions": { "scopes": ["admin"], "regions": ["HK"] }
                            }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("create hk group");
    assert_eq!(hk_group_resp.status(), StatusCode::CREATED);
    let hk_group_id = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(hk_group_resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )["id"]
        .as_i64()
        .unwrap();

    // Seed US and HK machines as super-admin
    let _ = machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "us-01".to_string(),
            name: "US Node".to_string(),
            token: None,
            remark: String::new(),
            region: Some("US".to_string()),
            public_host: None,
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .expect("create us-01");
    let _ = machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "hk-01".to_string(),
            name: "HK Node".to_string(),
            token: None,
            remark: String::new(),
            region: Some("HK".to_string()),
            public_host: None,
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .expect("create hk-01");

    let create_hk_op = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/users")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "hkops",
                        "display_name": "HK Ops",
                        "password": "password123",
                        "group_id": hk_group_id
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("create hkops");
    assert_eq!(create_hk_op.status(), StatusCode::CREATED);

    let hk_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "hkops",
                        "password": "password123",
                        "target": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("hk login");
    assert_eq!(hk_login.status(), StatusCode::OK);
    let hk_token = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(hk_login.into_body(), usize::MAX)
            .await
            .unwrap(),
    )["token"]
        .as_str()
        .unwrap()
        .to_string();

    // Trying to hijack us-01 by sending region=HK must fail with 403
    let hijack_us = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/machines/us-01")
                .header("authorization", format!("Bearer {hk_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "name": "Hijacked US",
                        "remark": "",
                        "region": "HK"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("hijack us");
    assert_eq!(hijack_us.status(), StatusCode::FORBIDDEN);

    // Deleting us-01 must fail with 403
    let delete_us = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/v1/machines/us-01")
                .header("authorization", format!("Bearer {hk_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("delete us");
    assert_eq!(delete_us.status(), StatusCode::FORBIDDEN);

    // Updating & syncing hk-01 succeeds with 200
    let update_hk = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/machines/hk-01")
                .header("authorization", format!("Bearer {hk_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "name": "HK Node Updated",
                        "remark": "ok",
                        "region": "HK"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("update hk");
    assert_eq!(update_hk.status(), StatusCode::OK);

    // Row-level PBAC filtering: hkops sees ONLY hk-01 in list and overview (never us-01)
    let hk_list = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/machines")
                .header("authorization", format!("Bearer {hk_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("hk list");
    assert_eq!(hk_list.status(), StatusCode::OK);
    let hk_list_json: Value = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(hk_list.into_body(), usize::MAX)
            .await
            .unwrap(),
    );
    let arr = hk_list_json.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["machine_id"], "hk-01");

    let hk_overview = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/overview")
                .header("authorization", format!("Bearer {hk_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("hk overview");
    assert_eq!(hk_overview.status(), StatusCode::OK);
    let hk_ov_json: Value = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(hk_overview.into_body(), usize::MAX)
            .await
            .unwrap(),
    );
    assert_eq!(hk_ov_json["machines_total"], 1);

    // User manager without any machines:read policy still gets 403 on GET /api/v1/machines
    let um_list = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/machines")
                .header("authorization", format!("Bearer {um_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("um list");
    assert_eq!(um_list.status(), StatusCode::FORBIDDEN);

    // 8. Global Allow + Region Deny (Allow machines:read + Deny machines:* where regions: ["US"])
    // Both /api/v1/machines and /api/v1/overview must exclude us-01 consistently
    let no_us_group_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/groups")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "slug": "no-us-ops",
                        "name": "非美区运维组",
                        "is_admin": true,
                        "enabled": true,
                        "grants": [
                            { "code": "admin:read", "effect": "allow" },
                            { "code": "machines:read", "effect": "allow" }
                        ],
                        "policies": [
                            {
                                "effect": "deny",
                                "actions": ["machines:*"],
                                "resources": ["machines"],
                                "conditions": { "regions": ["US"] }
                            }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("create no-us group");
    assert_eq!(no_us_group_resp.status(), StatusCode::CREATED);
    let no_us_group_id = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(no_us_group_resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )["id"]
        .as_i64()
        .unwrap();

    let create_no_us_user = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/users")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "nousops",
                        "display_name": "No US Ops",
                        "password": "password123",
                        "group_id": no_us_group_id
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("create nousops");
    assert_eq!(create_no_us_user.status(), StatusCode::CREATED);

    let no_us_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "nousops",
                        "password": "password123",
                        "target": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("nous login");
    assert_eq!(no_us_login.status(), StatusCode::OK);
    let no_us_token = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(no_us_login.into_body(), usize::MAX)
            .await
            .unwrap(),
    )["token"]
        .as_str()
        .unwrap()
        .to_string();

    let no_us_overview = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/overview")
                .header("authorization", format!("Bearer {no_us_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("no us overview");
    assert_eq!(no_us_overview.status(), StatusCode::OK);
    let no_us_ov_json: Value = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(no_us_overview.into_body(), usize::MAX)
            .await
            .unwrap(),
    );
    assert_eq!(no_us_ov_json["machines_total"], 1);
}

#[tokio::test]
async fn agent_ws_handshake_sync_nodes_and_metrics_ack() {
    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::from_connection(conn);

    let machine = machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "hk-test-01".to_string(),
            name: "Hong Kong Test".to_string(),
            token: Some("secret-test-token".to_string()),
            remark: "unit test".to_string(),
            region: Some("hk".to_string()),
            public_host: None,
            traffic_limit_bytes: Some(1_000_000_000_000),
            expires_at: Some(1_900_000_000),
        },
    )
    .await
    .expect("create machine");
    assert_eq!(machine.region.as_deref(), Some("HK"));
    assert_eq!(machine.traffic_limit_bytes, Some(1_000_000_000_000));
    assert_eq!(machine.expires_at, Some(1_900_000_000));

    let created_node1 = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: machine.machine_id.clone(),
            name: "SOCKS5 Node".to_string(),
            tag: Some("socks-1080".to_string()),
            protocol: "socks".to_string(),
            listen: "127.0.0.1".to_string(),
            port: 1080,
            enabled: true,
            config: json!({}),
            users: vec![json!({ "username": "alice", "password": "pw1" })],
        },
    )
    .await
    .expect("create node");
    assert_eq!(created_node1.dispatch.revision, 1);

    let app = build_router(state.clone(), None);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });

    // 1. Wrong token rejected
    let mut bad_req = format!("ws://{addr}/api/v1/agent/ws")
        .into_client_request()
        .expect("bad req");
    bad_req
        .headers_mut()
        .insert("Authorization", "Bearer wrong-token".parse().unwrap());
    bad_req
        .headers_mut()
        .insert("X-Rose-Machine-Id", "hk-test-01".parse().unwrap());
    assert!(tokio_tungstenite::connect_async(bad_req).await.is_err());

    // 2. Valid credentials connect
    let mut req = format!("ws://{addr}/api/v1/agent/ws")
        .into_client_request()
        .expect("valid req");
    req.headers_mut()
        .insert("Authorization", "Bearer secret-test-token".parse().unwrap());
    req.headers_mut()
        .insert("X-Rose-Machine-Id", "hk-test-01".parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(req)
        .await
        .expect("ws connect");

    // 3. Agent sends hello -> panel immediately pushes sync_nodes
    let hello = json!({
        "type": "hello",
        "machine_id": "hk-test-01",
        "version": "0.1.0",
        "current_revision": 0,
        "os": "linux",
        "arch": "x86_64",
        "host_info": {
            "os": "linux",
            "arch": "x86_64",
            "os_name": "Debian GNU/Linux 12",
            "kernel_version": "6.1.0-26-amd64",
            "cpu_model": "AMD EPYC 7B13",
            "cpu_cores": 4,
            "virtualization": "kvm",
            "tcp_cc": "bbr",
            "ipv4": "203.0.113.10",
            "ipv6": "2001:db8::10",
            "mem_total_bytes": 4294967296u64,
            "swap_total_bytes": 1073741824u64,
            "disk_total_bytes": 42949672960u64
        },
        "protocols": ["vless", "socks"],
        "transports": ["tcp", "ws"]
    });
    ws.send(WsMsg::Text(hello.to_string().into()))
        .await
        .expect("send hello");

    let first_msg = ws
        .next()
        .await
        .expect("frame")
        .expect("ok")
        .into_text()
        .expect("text");
    let sync_val: Value = serde_json::from_str(&first_msg).expect("json");
    assert_eq!(sync_val["type"], "sync_nodes");
    assert_eq!(sync_val["revision"], 1);
    assert_eq!(sync_val["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(sync_val["nodes"][0]["node_id"], created_node1.node.id);
    assert_eq!(sync_val["nodes"][0]["type"], "socks");

    // 4. Agent reports metrics -> panel persists & responds with ack
    let report = json!({
        "type": "report_metrics",
        "batch_id": 42,
        "boot_id": "boot-test-1",
        "timestamp": 1730000000,
        "current_revision": 1,
        "system": {
            "uptime_secs": 99,
            "host_uptime_secs": 86400,
            "os": "linux",
            "arch": "x86_64",
            "cpu_percent": 18.5,
            "load_1m": 0.25,
            "load_5m": 0.20,
            "load_15m": 0.15,
            "processes": 128,
            "mem_total_kb": 4194304,
            "mem_avail_kb": 2097152,
            "mem_total_bytes": 4294967296u64,
            "mem_used_bytes": 2147483648u64,
            "swap_total_bytes": 1073741824u64,
            "swap_used_bytes": 134217728u64,
            "disk_total_bytes": 42949672960u64,
            "disk_used_bytes": 10737418240u64,
            "net_rx_bps": 125000,
            "net_tx_bps": 250000,
            "net_total_rx_bytes": 50000000,
            "net_total_tx_bytes": 80000000,
            "tcp_conns": 320,
            "udp_conns": 24
        },
        "nodes": [{
            "node_id": created_node1.node.id,
            "tag": "socks-1080",
            "status": "running",
            "total_up": 1000,
            "total_down": 2500,
            "active_conns": 3,
            "total_conns": 12,
            "users": [{ "user": "alice", "up": 1000, "down": 2500, "active_conns": 3, "online_ips": ["1.2.3.4"] }]
        }]
    });
    ws.send(WsMsg::Text(report.to_string().into()))
        .await
        .expect("send report");

    let ack_msg = ws
        .next()
        .await
        .expect("ack frame")
        .expect("ok")
        .into_text()
        .expect("text");
    let ack_val: Value = serde_json::from_str(&ack_msg).expect("json");
    assert_eq!(ack_val["type"], "ack");
    assert_eq!(ack_val["batch_id"], 42);

    // 4b. Duplicate replay of (boot-test-1, batch 42) must NOT double-count traffic, still returns ACK
    ws.send(WsMsg::Text(report.to_string().into()))
        .await
        .expect("send duplicate report");
    let dup_ack = ws
        .next()
        .await
        .expect("dup ack frame")
        .expect("ok")
        .into_text()
        .expect("text");
    let dup_ack_val: Value = serde_json::from_str(&dup_ack).expect("json");
    assert_eq!(dup_ack_val["type"], "ack");
    assert_eq!(dup_ack_val["batch_id"], 42);

    let updated_node = state.nodes.require(created_node1.node.id).expect("node");
    assert_eq!(updated_node.runtime_status, "running");
    assert_eq!(updated_node.total_up, 1000);
    assert_eq!(updated_node.total_down, 2500);
    assert_eq!(updated_node.active_conns, 3);

    // 4c. Duplicate enable on an already-enabled running node is a no-op (keeps running & revision)
    let idemp = node_features::toggle_node(&state, created_node1.node.id, Some(true))
        .await
        .expect("idempotent toggle");
    assert_eq!(idemp.dispatch.revision, 1);
    assert_eq!(idemp.node.runtime_status, "running");

    // 4d. Conflicting listen/port on same machine is rejected with conflict
    assert!(
        node_features::create_node(
            &state,
            CreateNodeReq {
                machine_id: "hk-test-01".to_string(),
                name: "Conflict SOCKS".to_string(),
                tag: Some("socks-conflict".to_string()),
                protocol: "socks".to_string(),
                listen: "0.0.0.0".to_string(),
                port: 1080,
                enabled: true,
                config: json!({}),
                users: vec![],
            },
        )
        .await
        .is_err()
    );

    // 4e. Clearing routing dispatches explicit empty rules object so Rose clears old rules
    let clear_res = machine_features::update_routing(
        &state,
        "hk-test-01",
        thorn_web::modules::machines::contracts::UpdateRoutingReq { routing: None },
    )
    .await
    .expect("clear routing");
    assert_eq!(clear_res.revision, 2);
    let clear_sync = ws
        .next()
        .await
        .expect("clear routing frame")
        .expect("ok")
        .into_text()
        .expect("text");
    let clear_val: Value = serde_json::from_str(&clear_sync).expect("json");
    assert_eq!(clear_val["type"], "sync_nodes");
    assert_eq!(clear_val["routing"], json!({ "rules": [] }));

    // 4f. Deleting node1 archives its 1000/2500 bytes onto machine totals AND global overview totals
    let _ = node_features::delete_node(&state, created_node1.node.id)
        .await
        .expect("delete node1");
    let _del_sync = ws.next().await.expect("del sync").expect("ok");
    let after_del_machine = machine_features::get_machine(&state, "hk-test-01")
        .await
        .expect("machine after node delete");
    assert_eq!(after_del_machine.total_up, 1000);
    assert_eq!(after_del_machine.total_down, 2500);
    let after_del_overview = thorn_web::modules::system::features::get_overview(&state)
        .await
        .expect("overview after node delete");
    assert_eq!(after_del_overview.total_up, 1000);
    assert_eq!(after_del_overview.total_down, 2500);

    let view = machine_features::get_machine(&state, "hk-test-01")
        .await
        .expect("machine view");
    assert_eq!(view.os_name.as_deref(), Some("Debian GNU/Linux 12"));
    assert_eq!(view.kernel_version.as_deref(), Some("6.1.0-26-amd64"));
    assert_eq!(view.cpu_model.as_deref(), Some("AMD EPYC 7B13"));
    assert_eq!(view.cpu_cores, Some(4));
    assert_eq!(view.virtualization.as_deref(), Some("kvm"));
    assert_eq!(view.tcp_cc.as_deref(), Some("bbr"));
    assert_eq!(view.ipv4.as_deref(), Some("203.0.113.10"));
    assert_eq!(view.ipv6.as_deref(), Some("2001:db8::10"));
    assert_eq!(view.host_uptime_secs, Some(86400));
    assert_eq!(view.cpu_percent, Some(18.5));
    assert_eq!(view.cpu_pct, Some(18.5));
    assert_eq!(view.load_5m, Some(0.20));
    assert_eq!(view.load_15m, Some(0.15));
    assert_eq!(view.processes, Some(128));
    assert_eq!(view.disk_total_kb, Some(42949672960 / 1024));
    assert_eq!(view.disk_used_kb, Some(10737418240 / 1024));
    assert_eq!(view.net_rx_bps, Some(125000));
    assert_eq!(view.net_tx_bps, Some(250000));
    assert_eq!(view.tcp_conns, Some(320));
    assert_eq!(view.udp_conns, Some(24));

    // 5. Creating a second node auto-dispatches revision 4 live (after routing clear + node1 delete)
    let created_node2 = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "hk-test-01".to_string(),
            name: "VMess WS".to_string(),
            tag: Some("vmess-ws".to_string()),
            protocol: "vmess".to_string(),
            listen: "0.0.0.0".to_string(),
            port: 8443,
            enabled: true,
            config: json!({ "transport": { "type": "ws", "path": "/ray" } }),
            users: vec![json!({ "uuid": "11111111-1111-1111-1111-111111111111", "name": "bob" })],
        },
    )
    .await
    .expect("create node2");
    assert!(created_node2.dispatch.pushed);
    assert_eq!(created_node2.dispatch.revision, 4);

    let second_sync = ws
        .next()
        .await
        .expect("frame")
        .expect("ok")
        .into_text()
        .expect("text");
    let sync2: Value = serde_json::from_str(&second_sync).expect("json");
    assert_eq!(sync2["type"], "sync_nodes");
    assert_eq!(sync2["revision"], 4);
    assert_eq!(sync2["nodes"].as_array().unwrap().len(), 1);

    // 5b. Rotating machine token immediately disconnects the active WebSocket session
    let rotated = machine_features::rotate_token(&state, "hk-test-01")
        .await
        .expect("rotate token");
    assert_ne!(rotated.token.as_deref(), Some("secret-test-token"));
    let mut went_offline = false;
    for _ in 0..40 {
        let m = machine_features::get_machine(&state, "hk-test-01")
            .await
            .expect("machine view");
        if !m.online {
            assert_eq!(m.net_rx_bps, None);
            assert_eq!(m.net_tx_bps, None);
            assert_eq!(m.net_total_rx_bytes, Some(50000000));
            assert_eq!(m.net_total_tx_bytes, Some(80000000));
            went_offline = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(
        went_offline,
        "rotating token must immediately disconnect active agent session"
    );
    drop(ws);

    // 5c. Reconnect with rotated token (new session_id) + Hello boot_id: replaying batch 42 still deduplicates!
    let mut reconn_req = format!("ws://{addr}/api/v1/agent/ws")
        .into_client_request()
        .expect("reconn ws req");
    reconn_req
        .headers_mut()
        .insert("X-Rose-Machine-Id", "hk-test-01".parse().unwrap());
    reconn_req.headers_mut().insert(
        "Authorization",
        format!("Bearer {}", rotated.token.as_deref().unwrap())
            .parse()
            .unwrap(),
    );
    let (mut ws2, _) = tokio_tungstenite::connect_async(reconn_req)
        .await
        .expect("reconnect ws with rotated token");
    let hello2 = json!({
        "type": "hello",
        "machine_id": "hk-test-01",
        "boot_id": "boot-test-1",
        "version": "0.1.0",
        "current_revision": 4,
        "os": "linux",
        "arch": "x86_64",
        "protocols": ["vless", "vmess"],
        "transports": ["tcp", "ws", "quic"]
    });
    ws2.send(WsMsg::Text(hello2.to_string().into()))
        .await
        .expect("send hello2");
    let _sync_after_reconn = ws2.next().await.expect("sync after reconn").expect("ok");

    // Replay batch 42 WITHOUT boot_id on report_metrics (relies on Hello.boot_id across sessions)
    let replay_no_boot = json!({
        "type": "report_metrics",
        "batch_id": 42,
        "timestamp": 1700000020,
        "current_revision": 4,
        "system": { "uptime_secs": 120, "os": "linux", "arch": "x86_64" },
        "nodes": [{
            "node_id": created_node1.node.id,
            "tag": "socks-1080",
            "status": "running",
            "total_up": 1000,
            "total_down": 2500,
            "active_conns": 0,
            "total_conns": 12,
            "users": []
        }]
    });
    ws2.send(WsMsg::Text(replay_no_boot.to_string().into()))
        .await
        .expect("send cross-session replay");
    let replay_ack = ws2
        .next()
        .await
        .expect("replay ack")
        .expect("ok")
        .into_text()
        .expect("text");
    let replay_ack_val: Value = serde_json::from_str(&replay_ack).expect("json");
    assert_eq!(replay_ack_val["type"], "ack");
    assert_eq!(replay_ack_val["batch_id"], 42);
    let reconn_overview = thorn_web::modules::system::features::get_overview(&state)
        .await
        .expect("overview after cross-session replay");
    assert_eq!(reconn_overview.total_up, 1000);
    assert_eq!(reconn_overview.total_down, 2500);
    drop(ws2);

    // 5d. Case-insensitive transport.type ("QUIC" = UDP) can share port 8443 with TCP node2,
    //     while a second UDP/mKCP node on port 8443 is rejected as a conflict.
    let quic_node = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "hk-test-01".to_string(),
            name: "VLESS QUIC Upper".to_string(),
            tag: Some("vless-quic-8443".to_string()),
            protocol: "vless".to_string(),
            listen: "0.0.0.0".to_string(),
            port: 8443,
            enabled: true,
            config: json!({
                "transport": { "type": "QUIC" },
                "tls": { "cert_path": "/cert.pem", "key_path": "/key.pem" }
            }),
            users: vec![],
        },
    )
    .await
    .expect("QUIC (UDP) should not conflict with VMess WS (TCP) on 8443");
    assert_eq!(quic_node.node.port, 8443);
    assert!(
        node_features::create_node(
            &state,
            CreateNodeReq {
                machine_id: "hk-test-01".to_string(),
                name: "Conflict mKCP".to_string(),
                tag: Some("vless-mkcp-8443".to_string()),
                protocol: "vless".to_string(),
                listen: "0.0.0.0".to_string(),
                port: 8443,
                enabled: true,
                config: json!({ "transport": { "type": "mKCP" } }),
                users: vec![],
            },
        )
        .await
        .is_err()
    );

    // 7. Rejects invalid region or out-of-range traffic_limit_bytes
    assert!(
        machine_features::create_machine(
            &state,
            CreateMachineReq {
                machine_id: "bad-region".to_string(),
                name: "Bad Region".to_string(),
                token: None,
                remark: String::new(),
                region: Some("TOO_LONG_REGION".to_string()),
                public_host: None,
                traffic_limit_bytes: None,
                expires_at: None,
            },
        )
        .await
        .is_err()
    );
    assert!(
        machine_features::create_machine(
            &state,
            CreateMachineReq {
                machine_id: "bad-limit".to_string(),
                name: "Bad Limit".to_string(),
                token: None,
                remark: String::new(),
                region: None,
                public_host: None,
                traffic_limit_bytes: Some(u64::MAX),
                expires_at: None,
            },
        )
        .await
        .is_err()
    );

    server.abort();
}

#[cfg(feature = "embed-frontend")]
#[tokio::test]
async fn embedded_frontend_serves_index_and_rejects_unknown_api() {
    use http::{Request, StatusCode};
    use tower::ServiceExt;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::from_connection(conn);
    let mut site = state.site.load().unwrap();
    site.site_name = "A & B".into();
    state.site.save(&site).unwrap();
    let app = build_router(state, None);

    let root_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/login")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("root response");
    assert_eq!(root_resp.status(), StatusCode::OK);
    let ct = root_resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(ct.contains("text/html"), "expected text/html, got {ct}");
    let page = axum::body::to_bytes(root_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let page = String::from_utf8(page.to_vec()).unwrap();
    assert!(page.contains("<title>A &amp; B</title>"), "{page}");

    let missing_api = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/does-not-exist")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .expect("missing api response");
    assert_eq!(missing_api.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn subscriptions_relay_chain_rendering_and_mode_a_projection() {
    use http::{Request, StatusCode};
    use thorn_web::modules::subscriptions::contracts::{
        ConfirmOrderReq, CreateOrderReq, UpsertEndpointReq, UpsertPlanReq,
    };
    use thorn_web::modules::subscriptions::features as sub_features;
    use tower::ServiceExt;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let _ = setup_first_admin(&app, "first-admin-pw").await;

    // Register a normal portal customer
    let reg = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "username": "buyer1",
                        "display_name": "Buyer One",
                        "password": "password123"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("register buyer");
    assert_eq!(reg.status(), StatusCode::CREATED);
    let buyer_id = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(reg.into_body(), usize::MAX)
            .await
            .unwrap(),
    )["user"]["id"]
        .as_i64()
        .unwrap();

    // 1. Seed good entry machine (HK) and exit landing machine (JP)
    let _ = machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "hk-good".into(),
            name: "HK Entry".into(),
            token: None,
            remark: String::new(),
            region: Some("HK".into()),
            public_host: Some("hk.example.com".into()),
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .unwrap();
    let _ = machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "jp-exit".into(),
            name: "JP Landing".into(),
            token: None,
            remark: String::new(),
            region: Some("JP".into()),
            public_host: Some("jp.example.com".into()),
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .unwrap();

    // Entry node: SS-2022 with a static manual user (tests Mode-A coexistence)
    let entry_node = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "hk-good".into(),
            name: "HK SS2022".into(),
            tag: Some("hk-ss".into()),
            protocol: "shadowsocks".into(),
            listen: "0.0.0.0".into(),
            port: 8388,
            enabled: true,
            config: json!({
                "method": "2022-blake3-aes-128-gcm",
                "password": "AAAAAAAAAAAAAAAAAAAAAA==",
                "udp": true
            }),
            users: vec![json!({ "name": "static-tester", "password": "BBBBBBBBBBBBBBBBBBBBBA==" })],
        },
    )
    .await
    .unwrap();

    // Exit node: Trojan (supported by all 5 clients incl. Surge) + VLESS Reality exit node
    let trojan_exit = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "jp-exit".into(),
            name: "JP Trojan".into(),
            tag: Some("jp-trojan".into()),
            protocol: "trojan".into(),
            listen: "0.0.0.0".into(),
            port: 443,
            enabled: true,
            config: json!({
                "tls": { "cert_path": "/cert.pem", "key_path": "/key.pem", "server_names": ["jp.example.com"] }
            }),
            users: vec![json!({ "name": "static-trojan", "password": "static-password" })],
        },
    )
    .await
    .unwrap();

    let vless_exit = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "jp-exit".into(),
            name: "JP VLESS Reality".into(),
            tag: Some("jp-vless".into()),
            protocol: "vless".into(),
            listen: "0.0.0.0".into(),
            port: 8443,
            enabled: true,
            config: json!({
                "reality": {
                    "private_key": "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqwXf7pR25LCo",
                    "dest": "www.microsoft.com:443",
                    "server_names": ["www.microsoft.com"],
                    "short_ids": ["0123456789abcdef"]
                }
            }),
            users: vec![],
        },
    )
    .await
    .unwrap();

    // 2. Create Direct endpoint (VLESS Reality) and 2-hop Relay Chain endpoint (HK SS2022 -> JP Trojan)
    let ep_direct = sub_features::create_endpoint(
        &state,
        UpsertEndpointReq {
            name: "日本直连 VLESS".into(),
            mode: "direct".into(),
            node_id: Some(vless_exit.node.id as i64),
            chain_node_ids: vec![],
            relay_machine_id: None,
            relay_port: None,
            relay_proxy_protocol: true,
            relay_external: false,
            relay_trusted_ips: vec![],
            plan_ids: None,
            host_override: None,
            port_override: None,
            sni_override: None,
            fingerprint: Some("chrome".into()),
            skip_cert_verify: false,
            rate_multiplier: 1.0,
            sort_order: Some(1),
            enabled: true,
            client_overrides: json!({}),
            remark: String::new(),
        },
    )
    .await
    .unwrap();

    let ep_chain = sub_features::create_endpoint(
        &state,
        UpsertEndpointReq {
            name: "香港中转日本".into(),
            mode: "chain".into(),
            node_id: None,
            chain_node_ids: vec![entry_node.node.id as i64, trojan_exit.node.id as i64],
            relay_machine_id: None,
            relay_port: None,
            relay_proxy_protocol: true,
            relay_external: false,
            relay_trusted_ips: vec![],
            plan_ids: None,
            host_override: None,
            port_override: None,
            sni_override: Some("jp.example.com".into()),
            fingerprint: Some("safari".into()),
            skip_cert_verify: false,
            rate_multiplier: 1.5,
            sort_order: Some(2),
            enabled: true,
            client_overrides: json!({
                "mihomo": { "tfo": true },
                "singbox": { "tcp_fast_open": true },
                "surge": { "tfo": true }
            }),
            remark: "good HK -> bad JP".into(),
        },
    )
    .await
    .unwrap();

    // 3. Create Plan & purchase via Order + Payment Hook confirmation
    let plan = sub_features::create_plan(
        &state,
        UpsertPlanReq {
            slug: "pro-monthly".into(),
            name: "Pro 月付".into(),
            description: "含香港中转落地线路".into(),
            price_cents: 2900,
            currency: "CNY".into(),
            duration_days: 30,
            traffic_limit_bytes: Some(100_000),
            speed_limit_bps: Some(12_500_000),
            device_limit: Some(3),
            endpoint_ids: vec![ep_direct.id, ep_chain.id],
            visible: true,
            enabled: true,
            sort_order: 1,
            billing: Default::default(),
        },
    )
    .await
    .unwrap();

    let order = sub_features::create_order(
        &state,
        buyer_id,
        CreateOrderReq {
            plan_id: plan.id,
            months: None,
            payment_provider: "manual".into(),
            coupon_code: None,
            card_id: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(order.status, "pending");

    let paid = sub_features::confirm_order_paid(
        &state,
        &order.order_no,
        ConfirmOrderReq {
            provider_trade_no: Some("MANUAL-001".into()),
        },
    )
    .await
    .unwrap();
    assert_eq!(paid.status, "paid");

    let sub = state
        .subscriptions
        .get_subscription_by_user(buyer_id)
        .unwrap()
        .expect("buyer subscription activated");

    // 4. Verify Mode-A coexistence: BOTH static users and projected `sub:<buyer_id>` exist on BOTH hops
    let hk_specs = desired_nodes(&state, "hk-good");
    let hk_users = hk_specs[0]["users"].as_array().unwrap();
    assert_eq!(hk_users.len(), 2);
    assert!(hk_users.iter().any(|u| u["name"] == "static-tester"));
    assert!(
        hk_users
            .iter()
            .any(|u| u["name"] == format!("sub:{buyer_id}") && u["password"] == sub.ss2022_key_16)
    );

    let jp_specs = desired_nodes(&state, "jp-exit");
    let jp_trojan_spec = jp_specs.iter().find(|s| s["tag"] == "jp-trojan").unwrap();
    let jp_trojan_users = jp_trojan_spec["users"].as_array().unwrap();
    assert_eq!(jp_trojan_users.len(), 2);
    assert!(jp_trojan_users.iter().any(|u| u["name"] == "static-trojan"));
    assert!(
        jp_trojan_users
            .iter()
            .any(|u| u["name"] == format!("sub:{buyer_id}") && u["device_limit"] == 3)
    );

    // 5. Verify Multi-Client Subscription Rendering via public `/sub/:token`
    // 5a. Mihomo YAML (`dialer-proxy` + custom `tfo: true` + `reality-opts`)
    let mihomo_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sub/{}?target=mihomo", sub.sub_token))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mihomo_resp.status(), StatusCode::OK);
    let userinfo = mihomo_resp
        .headers()
        .get("subscription-userinfo")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(userinfo.contains("total=100000"));
    let mihomo_body = String::from_utf8(
        axum::body::to_bytes(mihomo_resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(mihomo_body.contains("dialer-proxy: \"[中转] 香港中转日本 #1\""));
    assert!(mihomo_body.contains("tfo: true"));
    assert!(mihomo_body.contains("public-key: \"KVPpfcoSKfl8YAvsLBf-6qs1zkvt9msdQvFqRJ3FwF8\""));
    assert!(mihomo_body.contains(&format!("AAAAAAAAAAAAAAAAAAAAAA==:{}", sub.ss2022_key_16)));

    // 5b. sing-box JSON (`detour` + custom `tcp_fast_open: true`)
    let sb_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sub/{}?target=singbox", sub.sub_token))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sb_resp.status(), StatusCode::OK);
    let sb_json: Value = serde_json::from_slice(
        &axum::body::to_bytes(sb_resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .expect("sing-box output must be valid JSON");
    // sing-box 1.13 removed the `block` outbound and 1.14 the `address` DNS servers; either one
    // makes the client refuse the whole profile.
    let dns_servers = sb_json["dns"]["servers"].as_array().unwrap();
    assert!(
        dns_servers
            .iter()
            .all(|s| s["type"] == "https" && s.get("address").is_none())
    );
    assert_eq!(sb_json["route"]["default_domain_resolver"], "dns-local");
    let outbounds = sb_json["outbounds"].as_array().unwrap();
    assert!(outbounds.iter().all(|o| o["type"] != "block"));
    let chained_ob = outbounds
        .iter()
        .find(|o| o["tag"] == "香港中转日本")
        .expect("chained outbound");
    assert_eq!(
        chained_ob["detour"].as_str(),
        Some(format!("relay-{}-hop-1", ep_chain.id).as_str())
    );
    assert_eq!(chained_ob["tcp_fast_open"], true);

    // 5c. Surge INI (`underlying-proxy=`) + newline-injection protection on query `target`
    let surge_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/sub/{}?target=surge%0A%5BRule%5D%0AFINAL,DIRECT",
                    sub.sub_token
                ))
                .header("user-agent", "Surge/5.0")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(surge_resp.status(), StatusCode::OK);
    let surge_body = String::from_utf8(
        axum::body::to_bytes(surge_resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(surge_body.contains("underlying-proxy=[中转] 香港中转日本 #1"));
    assert!(surge_body.contains("tfo=true"));
    assert!(
        surge_body
            .lines()
            .next()
            .unwrap_or("")
            .contains("?target=surge interval=43200"),
        "Surge MANAGED-CONFIG header must use normalized target without raw query injection"
    );
    assert!(!surge_body.contains("FINAL,DIRECT"));

    // 5d. Shadowrocket (`chain=`) & Generic URI
    let sr_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sub/{}?target=shadowrocket&raw=1", sub.sub_token))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sr_resp.status(), StatusCode::OK);
    let sr_body = String::from_utf8(
        axum::body::to_bytes(sr_resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(sr_body.contains("chain="));
    assert!(sr_body.contains("vless://"));
    assert!(sr_body.contains("pbk=KVPpfcoSKfl8YAvsLBf-6qs1zkvt9msdQvFqRJ3FwF8"));

    // 5d-provider. Provider (pure-nodes) mode for Mihomo, sing-box, and Surge
    let mihomo_prov = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/sub/{}?target=mihomo&mode=provider",
                    sub.sub_token
                ))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mihomo_prov.status(), StatusCode::OK);
    assert!(
        mihomo_prov
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .contains("thorn-mihomo-provider.yaml")
    );
    let mihomo_prov_body = String::from_utf8(
        axum::body::to_bytes(mihomo_prov.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(mihomo_prov_body.starts_with("proxies:\n"));
    assert!(mihomo_prov_body.contains("dialer-proxy: \"[中转] 香港中转日本 #1\""));
    assert!(!mihomo_prov_body.contains("proxy-groups:"));
    assert!(!mihomo_prov_body.contains("rules:"));

    let sb_prov = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/sub/{}?target=singbox&mode=provider",
                    sub.sub_token
                ))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sb_prov.status(), StatusCode::OK);
    let sb_prov_json: Value = serde_json::from_slice(
        &axum::body::to_bytes(sb_prov.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .expect("sing-box provider must be valid JSON");
    assert!(sb_prov_json.get("inbounds").is_none());
    assert!(sb_prov_json.get("route").is_none());
    let sb_prov_obs = sb_prov_json["outbounds"].as_array().unwrap();
    assert!(
        sb_prov_obs
            .iter()
            .any(|o| o["tag"] == "香港中转日本" && o["detour"].is_string())
    );

    let surge_prov = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sub/{}?target=surge&mode=provider", sub.sub_token))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(surge_prov.status(), StatusCode::OK);
    let surge_prov_body = String::from_utf8(
        axum::body::to_bytes(surge_prov.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(surge_prov_body.contains("underlying-proxy=[中转] 香港中转日本 #1"));
    assert!(!surge_prov_body.contains("[General]"));
    assert!(!surge_prov_body.contains("[Proxy Group]"));
    assert!(!surge_prov_body.contains("[Rule]"));

    // Non-provider targets (uri / shadowrocket) must NOT get `-provider` filename suffix
    let uri_prov = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sub/{}?target=uri&mode=provider", sub.sub_token))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(uri_prov.status(), StatusCode::OK);
    assert!(
        uri_prov
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .contains("thorn-uri.txt")
    );

    // 5e. Multi-hop Relay BillingWeightMap: evenly splits 1.5x across 2 hops -> 0.75x each
    //     (full chain sums to 1.5x, AND direct entry-node bypass is never 0.0x free!)
    let weights =
        thorn_web::modules::subscriptions::projection::BillingWeightMap::build(&state).unwrap();
    assert_eq!(
        weights.multiplier(buyer_id, entry_node.node.id as i64),
        0.75
    );
    assert_eq!(
        weights.multiplier(buyer_id, trojan_exit.node.id as i64),
        0.75
    );
    assert_eq!(weights.multiplier(buyer_id, vless_exit.node.id as i64), 1.0);

    // 5f. Free 0-cost plan cannot overwrite an active paid subscription
    let free_plan = sub_features::create_plan(
        &state,
        UpsertPlanReq {
            slug: "free-trial".into(),
            name: "免费试用".into(),
            description: "试用".into(),
            price_cents: 0,
            currency: "CNY".into(),
            duration_days: 7,
            traffic_limit_bytes: Some(50_000),
            speed_limit_bps: None,
            device_limit: None,
            endpoint_ids: vec![ep_direct.id],
            visible: true,
            enabled: true,
            sort_order: 2,
            billing: Default::default(),
        },
    )
    .await
    .unwrap();
    assert!(
        sub_features::create_order(
            &state,
            buyer_id,
            CreateOrderReq {
                plan_id: free_plan.id,
                months: None,
                payment_provider: "manual".into(),
                coupon_code: None,
                card_id: None,
            },
        )
        .await
        .is_err(),
        "active subscriber must not be allowed to self-claim a free plan"
    );

    // 5g. Disabling user in IAM immediately excludes them from node user projection (no auth escape)
    let buyer_entity = state.iam.require_user(buyer_id).unwrap();
    state
        .iam
        .update_user(
            buyer_id,
            &buyer_entity.display_name,
            &buyer_entity.email,
            buyer_entity.group_id,
            false,
            &buyer_entity.remark,
            None,
        )
        .unwrap();
    let hk_specs_disabled = desired_nodes(&state, "hk-good");
    let hk_users_disabled = hk_specs_disabled[0]["users"].as_array().unwrap();
    assert_eq!(
        hk_users_disabled.len(),
        1,
        "disabled user must be evicted from node projection"
    );
    assert_eq!(hk_users_disabled[0]["name"], "static-tester");
    // Re-enable user for remaining tests
    state
        .iam
        .update_user(
            buyer_id,
            &buyer_entity.display_name,
            &buyer_entity.email,
            buyer_entity.group_id,
            true,
            &buyer_entity.remark,
            None,
        )
        .unwrap();

    // 5h. Deleting an endpoint cascades out of sub_plans.endpoint_ids_json so editing the plan never 404s;
    //     also verify empty-endpoint Mihomo & Surge rendering produces valid config (no duplicate DIRECT / empty url-test)
    // A saved template in the removed syntax overrides the default, so the preview points it out.
    let current =
        sub_features::preview_for_user(&state, buyer_id, Some("singbox"), None, false).unwrap();
    assert!(current.issues.is_empty(), "{:?}", current.issues);
    state
        .subscriptions
        .upsert_template(
            "singbox",
            "old",
            r#"{ "dns": { "servers": [{ "address": "https://1.1.1.1/dns-query" }] } }"#,
        )
        .unwrap();
    let outdated =
        sub_features::preview_for_user(&state, buyer_id, Some("singbox"), None, false).unwrap();
    assert_eq!(outdated.issues.len(), 1);
    sub_features::reset_template(&state, "singbox").unwrap();

    // A core older than 1.12 does not know the new DNS syntax and still gets the old one.
    let legacy = sub_features::render_for_token(
        &state,
        &sub.sub_token,
        None,
        None,
        Some("SFI/1.11.4 (Build 1; sing-box 1.11.4; language zh_CN)"),
        "",
        false,
    )
    .unwrap();
    let legacy_json: Value = serde_json::from_str(&legacy.body).expect("legacy sing-box JSON");
    assert!(legacy_json["dns"]["servers"][0]["address"].is_string());
    assert_eq!(legacy.node_count, 2);
    assert!(legacy.issues.is_empty());

    sub_features::delete_endpoint(&state, ep_direct.id)
        .await
        .unwrap();
    sub_features::delete_endpoint(&state, ep_chain.id)
        .await
        .unwrap();
    let refreshed_plan = state.subscriptions.require_plan(plan.id).unwrap();
    assert_eq!(refreshed_plan.endpoint_ids_json, "[]");
    let empty_mihomo =
        sub_features::preview_for_user(&state, buyer_id, Some("mihomo"), None, false).unwrap();
    assert_eq!(
        empty_mihomo.body.matches("- DIRECT").count(),
        1,
        "DIRECT stays a manual choice; automatic selection must not silently go direct"
    );
    assert!(empty_mihomo.body.contains("⚠️ 套餐里还没有线路"));
    assert_eq!(empty_mihomo.node_count, 0);
    assert_eq!(
        empty_mihomo.issues.len(),
        1,
        "an empty result must say why: {:?}",
        empty_mihomo.issues
    );
    let empty_mihomo_prov =
        sub_features::preview_for_user(&state, buyer_id, Some("mihomo"), Some("provider"), false)
            .unwrap();
    assert!(empty_mihomo_prov.body.contains("⚠️ 套餐里还没有线路"));
    let empty_surge =
        sub_features::preview_for_user(&state, buyer_id, Some("surge"), None, false).unwrap();
    assert!(empty_surge.body.contains("⚠️ 套餐里还没有线路"));
    assert!(!empty_surge.body.contains("url-test, DIRECT, url="));
    let empty_singbox =
        sub_features::preview_for_user(&state, buyer_id, Some("singbox"), None, false).unwrap();
    let empty_singbox: Value = serde_json::from_str(&empty_singbox.body).unwrap();
    assert_eq!(
        empty_singbox["outbounds"][1]["outbounds"],
        json!(["⚠️ 套餐里还没有线路，请联系管理员"])
    );

    // 5i. Snell v4/v5 nodes never put the node PSK into client subscriptions
    let snell_node = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "hk-good".into(),
            name: "HK Snell".into(),
            tag: Some("hk-snell".into()),
            protocol: "snell".into(),
            listen: "0.0.0.0".into(),
            port: 6160,
            enabled: true,
            config: json!({ "psk": "TOP_SECRET_NODE_MASTER_PSK" }),
            users: vec![],
        },
    )
    .await
    .unwrap();
    let ep_snell = sub_features::create_endpoint(
        &state,
        UpsertEndpointReq {
            name: "香港 Snell".into(),
            mode: "direct".into(),
            node_id: Some(snell_node.node.id as i64),
            chain_node_ids: vec![],
            relay_machine_id: None,
            relay_port: None,
            relay_proxy_protocol: true,
            relay_external: false,
            relay_trusted_ips: vec![],
            plan_ids: None,
            host_override: None,
            port_override: None,
            sni_override: None,
            fingerprint: None,
            skip_cert_verify: false,
            rate_multiplier: 1.0,
            sort_order: Some(1),
            enabled: true,
            client_overrides: json!({}),
            remark: String::new(),
        },
    )
    .await
    .unwrap();
    let _ = sub_features::update_plan(
        &state,
        plan.id,
        UpsertPlanReq {
            slug: "pro-monthly".into(),
            name: "Pro 月付".into(),
            description: "含 Snell".into(),
            price_cents: 2900,
            currency: "CNY".into(),
            duration_days: 30,
            traffic_limit_bytes: Some(100_000),
            speed_limit_bps: Some(12_500_000),
            device_limit: Some(3),
            endpoint_ids: vec![ep_snell.id],
            visible: true,
            enabled: true,
            sort_order: 1,
            billing: Default::default(),
        },
    )
    .await
    .unwrap();
    let snell_surge =
        sub_features::preview_for_user(&state, buyer_id, Some("surge"), None, false).unwrap();
    assert!(!snell_surge.body.contains("TOP_SECRET_NODE_MASTER_PSK"));
    assert!(
        snell_surge
            .body
            .contains(&format!("psk={}", sub.proxy_password))
    );
    assert!(snell_surge.body.contains("version=5"));
    let snell_mihomo =
        sub_features::preview_for_user(&state, buyer_id, Some("mihomo"), None, false).unwrap();
    assert!(!snell_mihomo.body.contains("TOP_SECRET_NODE_MASTER_PSK"));
    assert!(snell_mihomo.body.contains("version: 4"));

    // 5i-2. Snell v6 reaches Mihomo and sing-box with the node PSK plus the subscriber's own userkey
    let snell_v6 = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "hk-good".into(),
            name: "HK Snell v6".into(),
            tag: Some("hk-snell-v6".into()),
            protocol: "snell-v6".into(),
            listen: "0.0.0.0".into(),
            port: 6161,
            enabled: true,
            config: json!({ "psk": "SHARED_V6_NODE_PSK", "mode": "unshaped" }),
            users: vec![],
        },
    )
    .await
    .unwrap();
    sub_features::update_endpoint(
        &state,
        ep_snell.id,
        UpsertEndpointReq {
            name: "香港 Snell".into(),
            mode: "direct".into(),
            node_id: Some(snell_v6.node.id as i64),
            chain_node_ids: vec![],
            relay_machine_id: None,
            relay_port: None,
            relay_proxy_protocol: true,
            relay_external: false,
            relay_trusted_ips: vec![],
            plan_ids: None,
            host_override: None,
            port_override: None,
            sni_override: None,
            fingerprint: None,
            skip_cert_verify: false,
            rate_multiplier: 1.0,
            sort_order: Some(1),
            enabled: true,
            client_overrides: json!({}),
            remark: String::new(),
        },
    )
    .await
    .unwrap();
    let preview = |target: &str| {
        sub_features::preview_for_user(&state, buyer_id, Some(target), None, false).unwrap()
    };
    let singbox: Value = serde_json::from_str(&preview("singbox").body).unwrap();
    let line = singbox["outbounds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["type"] == "snell")
        .expect("sing-box gets the Snell v6 line");
    assert_eq!(line["server_port"], 6161);
    assert_eq!(line["version"], 6);
    assert_eq!(line["psk"], "SHARED_V6_NODE_PSK");
    assert_eq!(line["userkey"], json!(sub.proxy_password));
    assert_eq!(line["mode"], "unshaped");
    let mihomo = preview("mihomo");
    assert_eq!(mihomo.node_count, 1);
    let mihomo_body = mihomo.body.replace(['"', '\''], "");
    assert!(mihomo_body.contains("version: 6"));
    assert!(mihomo_body.contains("psk: SHARED_V6_NODE_PSK"));
    assert!(mihomo_body.contains(&format!("userkey: {}", sub.proxy_password)));
    // Surge cannot send a userkey, so handing it the PSK would gain nothing.
    assert!(!preview("surge").body.contains("SHARED_V6_NODE_PSK"));
    // A core that does not know Snell v6 would refuse the whole profile.
    let old_core = sub_features::render_for_token(
        &state,
        &sub.sub_token,
        None,
        None,
        Some("SFA (sing-box 1.13.2; language zh_CN)"),
        "",
        false,
    )
    .unwrap();
    assert_eq!(old_core.node_count, 0);
    assert_eq!(old_core.issues.len(), 1);
    assert!(!old_core.body.contains("SHARED_V6_NODE_PSK"));
    assert!(old_core.body.contains("请升级到 sing-box 1.14 以上"));

    // 5j. Deleting ANY hop in a 3-hop chain disables the chain endpoint instead of silently collapsing it
    let ep_three_hop = sub_features::create_endpoint(
        &state,
        UpsertEndpointReq {
            name: "三跳链".into(),
            mode: "chain".into(),
            node_id: None,
            chain_node_ids: vec![
                entry_node.node.id as i64,
                trojan_exit.node.id as i64,
                vless_exit.node.id as i64,
            ],
            relay_machine_id: None,
            relay_port: None,
            relay_proxy_protocol: true,
            relay_external: false,
            relay_trusted_ips: vec![],
            plan_ids: None,
            host_override: None,
            port_override: None,
            sni_override: None,
            fingerprint: None,
            skip_cert_verify: false,
            rate_multiplier: 1.5,
            sort_order: Some(3),
            enabled: true,
            client_overrides: json!({}),
            remark: String::new(),
        },
    )
    .await
    .unwrap();
    let _ = node_features::delete_node(&state, vless_exit.node.id)
        .await
        .unwrap();
    let after_hop_del = state
        .subscriptions
        .require_endpoint(ep_three_hop.id)
        .unwrap();
    assert!(
        !after_hop_del.enabled,
        "deleting any hop in a 3-hop chain must disable the endpoint"
    );

    // 6. Quota exhaustion automatically evicts projected user while preserving static manual users
    let evicted = state
        .subscriptions
        .record_user_usage(&[(buyer_id, 60_000, 50_000)])
        .unwrap();
    assert_eq!(evicted, vec![buyer_id]);
    // Self-healing eviction: even after status is already quota_exceeded, any further traffic still returns buyer_id!
    let self_heal = state
        .subscriptions
        .record_user_usage(&[(buyer_id, 100, 100)])
        .unwrap();
    assert_eq!(self_heal, vec![buyer_id]);
    let hk_specs_after = desired_nodes(&state, "hk-good");
    let hk_ss_spec = hk_specs_after.iter().find(|s| s["tag"] == "hk-ss").unwrap();
    let hk_users_after = hk_ss_spec["users"].as_array().unwrap();
    assert_eq!(hk_users_after.len(), 1);
    assert_eq!(hk_users_after[0]["name"], "static-tester");

    // Exhausted subscription cannot pull `/sub/:token`
    let blocked_sub = app
        .oneshot(
            Request::builder()
                .uri(format!("/sub/{}?target=mihomo", sub.sub_token))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked_sub.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn invalid_rose_config_is_rejected_before_dispatch() {
    use thorn_web::modules::machines::contracts::UpdateRoutingReq;
    use thorn_web::modules::nodes::contracts::UpdateNodeUsersReq;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::from_connection(conn);
    machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "val-01".to_string(),
            name: "Validation".to_string(),
            token: None,
            remark: String::new(),
            region: None,
            public_host: None,
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .expect("create machine");
    let node_req = |protocol: &str, config: Value, users: Vec<Value>| CreateNodeReq {
        machine_id: "val-01".to_string(),
        name: format!("{protocol} node"),
        tag: None,
        protocol: protocol.to_string(),
        listen: "0.0.0.0".to_string(),
        port: 443,
        enabled: true,
        config,
        users,
    };
    let revision = |state: &AppState| state.machines.require("val-01").unwrap().desired_revision;

    // Node configs the agent would refuse never reach the database or bump the revision.
    for (protocol, config, users) in [
        ("hysteria2", json!({}), vec![json!({ "password": "p" })]),
        ("vless", json!({}), vec![json!({ "uuid": "nope" })]),
        (
            "shadowsocks",
            json!({ "method": "2022-blake3-aes-256-gcm", "password": "short" }),
            vec![],
        ),
    ] {
        let err = node_features::create_node(&state, node_req(protocol, config, users))
            .await
            .expect_err(protocol);
        assert!(
            format!("{err:?}").contains("BadRequest"),
            "{protocol}: {err:?}"
        );
    }
    assert_eq!(revision(&state), 0);
    assert!(state.nodes.list(Some("val-01")).unwrap().is_empty());

    let node = node_features::create_node(
        &state,
        node_req(
            "vless",
            json!({}),
            vec![json!({ "uuid": "11111111-1111-1111-1111-111111111111" })],
        ),
    )
    .await
    .expect("valid vless node");
    let rev_after_create = revision(&state);

    // A user list for `update_users` is checked against the node's protocol.
    assert!(
        node_features::update_node_users(
            &state,
            node.node.id,
            UpdateNodeUsersReq {
                users: vec![json!({ "password": "vless-needs-uuid" })]
            },
        )
        .await
        .is_err()
    );
    // A routing object `build_router` would refuse would block every later sync.
    assert!(
        machine_features::update_routing(
            &state,
            "val-01",
            UpdateRoutingReq {
                routing: Some(json!({ "rules": [{ "action": "direct", "cidr": "10.0.0.0/8" }] }))
            },
        )
        .await
        .is_err()
    );
    assert_eq!(revision(&state), rev_after_create);
    assert!(
        state
            .machines
            .require("val-01")
            .unwrap()
            .routing_json
            .is_none()
    );
}

#[tokio::test]
async fn agent_sync_errors_are_stored_logged_and_cleared() {
    use thorn_web::modules::agent::features::handle_agent_message;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::from_connection(conn);
    machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "err-01".to_string(),
            name: "Errors".to_string(),
            token: None,
            remark: String::new(),
            region: None,
            public_host: None,
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .expect("create machine");

    let mut boot = None;
    let report = |batch: u64, errors: Value| {
        json!({
            "type": "report_metrics", "batch_id": batch, "boot_id": "b1",
            "current_revision": 1, "system": {}, "nodes": [], "sync_errors": errors
        })
        .to_string()
    };
    let refused = json!([{
        "kind": "sync_nodes", "revision": 2, "at": 1_700_000_000u64,
        "error": "configuration error: routing.rules[0].action: unsupported action 'direct'"
    }]);
    let failures = |state: &AppState| {
        state
            .logs
            .list(Some("err-01"), 50)
            .unwrap()
            .into_iter()
            .filter(|l| l.event_type == "sync_failed" || l.event_type == "sync_recovered")
            .map(|l| (l.event_type, l.revision))
            .collect::<Vec<_>>()
    };

    handle_agent_message(
        &state,
        "err-01",
        1,
        &mut boot,
        "127.0.0.1:1",
        &report(1, refused.clone()),
    )
    .await;
    let view = machine_features::get_machine(&state, "err-01")
        .await
        .expect("machine");
    assert_eq!(view.sync_errors.len(), 1);
    assert_eq!(view.sync_errors[0].kind, "sync_nodes");
    assert_eq!(view.sync_errors[0].revision, Some(2));
    assert_eq!(failures(&state), vec![("sync_failed".to_string(), Some(2))]);

    // The agent repeats the same failure in every report; it is logged only once.
    handle_agent_message(
        &state,
        "err-01",
        1,
        &mut boot,
        "127.0.0.1:1",
        &report(2, refused),
    )
    .await;
    assert_eq!(failures(&state).len(), 1);

    // An empty list (or none, from an older agent) clears it.
    handle_agent_message(
        &state,
        "err-01",
        1,
        &mut boot,
        "127.0.0.1:1",
        &report(3, json!([])),
    )
    .await;
    let view = machine_features::get_machine(&state, "err-01")
        .await
        .expect("machine");
    assert!(view.sync_errors.is_empty());
    assert_eq!(failures(&state)[0], ("sync_recovered".to_string(), None));
}

#[tokio::test]
async fn admin_dashboard_aggregates_orders_users_and_traffic() {
    use http::{Request, StatusCode};
    use thorn_web::modules::subscriptions::contracts::{
        ConfirmOrderReq, CreateOrderReq, UpsertPlanReq,
    };
    use thorn_web::modules::subscriptions::features as sub_features;
    use thorn_web::shared::rose_protocol::{NodeMetricsDelta, SystemStats};
    use tower::ServiceExt;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin_token = setup_first_admin(&app, "first-admin-pw").await;

    let mut buyers = Vec::new();
    for name in ["buyer-a", "buyer-b"] {
        let (status, body) = json_call(
            &app,
            "POST",
            "/api/v1/auth/register",
            json!({ "username": name, "password": "password123" }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        buyers.push(body["user"]["id"].as_i64().unwrap());
    }

    let plan = sub_features::create_plan(
        &state,
        UpsertPlanReq {
            slug: "basic".into(),
            name: "Basic".into(),
            description: String::new(),
            price_cents: 2900,
            currency: "CNY".into(),
            duration_days: 30,
            traffic_limit_bytes: None,
            speed_limit_bps: None,
            device_limit: None,
            endpoint_ids: vec![],
            visible: true,
            enabled: true,
            sort_order: 0,
            billing: Default::default(),
        },
    )
    .await
    .unwrap();
    let mut orders = Vec::new();
    for &buyer in &buyers {
        let order = sub_features::create_order(
            &state,
            buyer,
            CreateOrderReq {
                plan_id: plan.id,
                months: None,
                payment_provider: "manual".into(),
                coupon_code: None,
                card_id: None,
            },
        )
        .await
        .unwrap();
        orders.push(order.order_no);
    }
    // Only the first order is paid; the pending one must not count as revenue.
    sub_features::confirm_order_paid(
        &state,
        &orders[0],
        ConfirmOrderReq {
            provider_trade_no: None,
        },
    )
    .await
    .unwrap();

    machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "dash-01".into(),
            name: "Dash".into(),
            token: None,
            remark: String::new(),
            region: None,
            public_host: None,
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .unwrap();
    let delta = NodeMetricsDelta {
        node_id: 4242,
        total_up: 100,
        total_down: 250,
        ..Default::default()
    };
    for _ in 0..2 {
        // The second call replays the same batch and must not be counted again.
        state
            .machines
            .record_metrics_batch(
                "dash-01",
                "boot-1",
                1,
                0,
                &SystemStats::default(),
                &[delta.clone()],
                &[],
                "[]",
            )
            .unwrap();
    }

    let get = |uri: &str, token: &str| {
        Request::builder()
            .uri(uri)
            .header("authorization", format!("Bearer {token}"))
            .body(axum::body::Body::empty())
            .unwrap()
    };
    let resp = app
        .clone()
        .oneshot(get("/api/v1/dashboard", &admin_token))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let d: Value = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    );
    assert_eq!(d["today_revenue_cents"], 2900);
    assert_eq!(d["month_revenue_cents"], 2900);
    assert_eq!(d["total_revenue_cents"], 2900);
    assert_eq!(d["revenue_orders"], 1);
    assert_eq!(d["avg_order_cents"], 2900);
    let daily = d["daily_revenue"].as_array().unwrap();
    assert_eq!(daily.len(), 30, "default range is the last 30 days");
    assert_eq!(daily.last().unwrap()["cents"], 2900);
    assert_eq!(daily.last().unwrap()["orders"], 1);
    assert_eq!(d["total_users"], 2, "the administrator is not a customer");
    assert_eq!(d["month_new_users"], 2);
    assert_eq!(d["active_users"], 1);
    assert_eq!(d["today_upload_bytes"], 100);
    assert_eq!(d["today_download_bytes"], 250);
    assert_eq!(d["month_upload_bytes"], 100);
    assert_eq!(d["month_download_bytes"], 250);
    assert_eq!(d["pending_tickets"], 0);

    let resp = app
        .clone()
        .oneshot(get(
            "/api/v1/dashboard?start=2026-01-01&end=2026-01-03",
            &admin_token,
        ))
        .await
        .unwrap();
    let d: Value = common::open(
        http::StatusCode::OK,
        &axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    );
    assert_eq!(d["daily_revenue"].as_array().unwrap().len(), 3);
    assert_eq!(d["daily_revenue"][0]["date"], "2026-01-01");

    let resp = app
        .clone()
        .oneshot(get("/api/v1/dashboard?start=yesterday", &admin_token))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // Support staff: the dashboard's own permission shows all aggregates, revenue
    // included, without access to the customer records behind them.
    let (status, group) = authed_call(
        &app,
        "POST",
        "/api/v1/groups",
        &admin_token,
        json!({
            "slug": "support",
            "name": "客服",
            "is_admin": true,
            "enabled": true,
            "grants": [
                { "code": "admin:read", "effect": "allow" },
                { "code": "dashboard:read", "effect": "allow" }
            ],
            "policies": []
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{group}");
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/users",
        &admin_token,
        json!({
            "username": "support-a",
            "display_name": "Support",
            "password": "password123",
            "group_id": group["id"]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, login) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "support-a", "password": "password123", "target": "admin" }),
    )
    .await;
    let support_token = login["token"].as_str().unwrap().to_string();
    let (status, d) = authed_call(
        &app,
        "GET",
        "/api/v1/dashboard",
        &support_token,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(d["total_users"], 2);
    assert_eq!(d["today_download_bytes"], 250);
    assert_eq!(
        d["today_revenue_cents"], 2900,
        "opening the dashboard shows revenue too"
    );
    let (status, _) = authed_call(&app, "GET", "/api/v1/users", &support_token, Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = authed_call(
        &app,
        "GET",
        "/api/v1/subscriptions/orders",
        &support_token,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A portal session has no admin access.
    let (_, login) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "buyer-a", "password": "password123" }),
    )
    .await;
    let resp = app
        .clone()
        .oneshot(get("/api/v1/dashboard", login["token"].as_str().unwrap()))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

async fn authed_call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    body: Value,
) -> (http::StatusCode, Value) {
    use tower::ServiceExt;
    let resp = app
        .clone()
        .oneshot(
            http::Request::builder()
                .method(method)
                .uri(uri)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, common::open(status, &bytes))
}

#[tokio::test]
async fn only_the_super_admin_group_is_builtin() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let token = setup_first_admin(&app, "first-admin-pw").await;

    let (status, groups) = authed_call(&app, "GET", "/api/v1/groups", &token, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let id_of = |slug: &str| {
        groups
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["slug"] == slug)
            .unwrap_or_else(|| panic!("group {slug} missing"))["id"]
            .as_i64()
            .unwrap()
    };
    for g in groups.as_array().unwrap() {
        assert_eq!(
            g["is_system"],
            g["slug"] == "administrators",
            "is_system of {}",
            g["slug"]
        );
    }
    let (admins, operators, members) = (
        id_of("administrators"),
        id_of("operators"),
        id_of("members"),
    );

    let (status, body) = authed_call(
        &app,
        "DELETE",
        &format!("/api/v1/groups/{admins}"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // Every other group can go, once new users no longer join it.
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/groups",
        &token,
        json!({
            "slug": "customers",
            "name": "Customers",
            "grants": [
                { "code": "portal:read", "effect": "allow" },
                { "code": "profile:update", "effect": "allow" }
            ]
        }),
    )
    .await;
    assert!(status.is_success(), "create group: {status} {body}");
    assert_eq!(body["is_system"], false);
    let uri = format!("/api/v1/groups/{}/register-default", body["id"]);
    let (status, body) = authed_call(&app, "PUT", &uri, &token, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for id in [operators, members] {
        let (status, body) = authed_call(
            &app,
            "DELETE",
            &format!("/api/v1/groups/{id}"),
            &token,
            Value::Null,
        )
        .await;
        assert!(status.is_success(), "delete group #{id}: {status} {body}");
    }

    let (status, body) = json_call(
        &app,
        "POST",
        "/api/v1/auth/register",
        json!({ "username": "late", "password": "password123" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["group_slug"], "customers");
    assert_eq!(body["user"]["can_access_portal"], true);
}

#[tokio::test]
async fn admins_choose_the_group_new_users_join() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn.clone(), false, true), None);
    let token = setup_first_admin(&app, "first-admin-pw").await;

    let group = |enabled: bool, code: &str| {
        json!({
            "slug": "trial",
            "name": "Trial",
            "enabled": enabled,
            "grants": [
                { "code": "portal:read", "effect": "allow" },
                { "code": code, "effect": "allow" }
            ]
        })
    };
    let (status, trial) = authed_call(
        &app,
        "POST",
        "/api/v1/groups",
        &token,
        group(true, "profile:update"),
    )
    .await;
    assert!(status.is_success(), "{trial}");
    assert_eq!(trial["register_default"], false);
    let trial_uri = format!("/api/v1/groups/{}", trial["id"]);

    // Exactly one group is marked, and it is the one a new user ends up in.
    let default_group = async || {
        let (status, groups) =
            authed_call(&app, "GET", "/api/v1/groups", &token, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{groups}");
        let marked: Vec<_> = groups
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["register_default"] == true)
            .cloned()
            .collect();
        assert_eq!(marked.len(), 1, "{marked:?}");
        marked[0].clone()
    };
    let joined = async |username: &str| {
        let (status, body) = json_call(
            &app,
            "POST",
            "/api/v1/auth/register",
            json!({ "username": username, "password": "password123" }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["user"]["group_slug"].as_str().unwrap().to_string()
    };
    let members = default_group().await;
    assert_eq!(members["slug"], "members");
    assert_eq!(joined("first").await, "members");
    let members_uri = format!("/api/v1/groups/{}", members["id"]);

    // Neither an admin group nor a disabled one can be chosen.
    let (_, groups) = authed_call(&app, "GET", "/api/v1/groups", &token, Value::Null).await;
    let operators = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["slug"] == "operators")
        .unwrap();
    let uri = format!("/api/v1/groups/{}/register-default", operators["id"]);
    let (status, body) = authed_call(&app, "PUT", &uri, &token, Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let choose_trial = format!("{trial_uri}/register-default");
    let (status, body) = authed_call(
        &app,
        "PUT",
        &trial_uri,
        &token,
        group(false, "profile:update"),
    )
    .await;
    assert!(status.is_success(), "{body}");
    let (status, body) = authed_call(&app, "PUT", &choose_trial, &token, Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = authed_call(
        &app,
        "PUT",
        &trial_uri,
        &token,
        group(true, "profile:update"),
    )
    .await;
    assert!(status.is_success(), "{body}");

    let (status, body) = authed_call(&app, "PUT", &choose_trial, &token, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["register_default"], true);
    assert_eq!(default_group().await["slug"], "trial");
    assert_eq!(joined("second").await, "trial");

    // The chosen group cannot be disabled or made an admin group.
    for change in [group(false, "profile:update"), group(true, "admin:read")] {
        let (status, body) = authed_call(&app, "PUT", &trial_uri, &token, change).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
    }

    // Back to members, which then cannot be deleted; the empty trial group can.
    let choose_members = format!("{members_uri}/register-default");
    let (status, body) = authed_call(&app, "PUT", &choose_members, &token, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, users) = authed_call(&app, "GET", "/api/v1/users", &token, Value::Null).await;
    for user in users.as_array().unwrap() {
        if user["group_is_admin"] == false {
            let uri = format!("/api/v1/users/{}", user["id"]);
            let (status, body) = authed_call(&app, "DELETE", &uri, &token, Value::Null).await;
            assert!(status.is_success(), "{body}");
        }
    }
    let (status, body) = authed_call(&app, "DELETE", &members_uri, &token, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = authed_call(&app, "DELETE", &trial_uri, &token, Value::Null).await;
    assert!(status.is_success(), "{body}");
    assert_eq!(joined("third").await, "members");

    // Without any default group, registration is refused rather than guessing one.
    conn.execute("UPDATE permission_groups SET register_default = 0", &[])
        .unwrap();
    let (status, body) = json_call(
        &app,
        "POST",
        "/api/v1/auth/register",
        json!({ "username": "fourth", "password": "password123" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

#[tokio::test]
async fn notification_settings_keep_secrets_and_send_test_messages() {
    use axum::extract::{Path, State};
    use http::StatusCode;
    use std::sync::{Arc, Mutex};

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let token = setup_first_admin(&app, "first-admin-pw").await;
    let uri = "/api/v1/system/notifications";

    // Defaults: everything off, reminders three days ahead.
    let (status, view) = authed_call(&app, "GET", uri, &token, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["mail"]["enabled"], false);
    assert_eq!(view["mail"]["port"], 465);
    assert_eq!(view["events"]["expiry_reminder_days"], 3);

    // Enabling Telegram without a token is refused.
    let (status, body) = authed_call(
        &app,
        "PUT",
        uri,
        &token,
        json!({ "telegram": { "enabled": true, "chat_id": "42" } }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.to_string().contains("Bot Token"), "{body}");

    // A mock Bot API that records what it is sent.
    /// (bot path segment, request body) of every sendMessage call.
    type Seen = Arc<Mutex<Vec<(String, Value)>>>;
    let seen: Seen = Arc::default();
    let mock = axum::Router::new()
        .route(
            "/{bot}/sendMessage",
            axum::routing::post(
                |State(seen): State<Seen>,
                 Path(bot): Path<String>,
                 axum::Json(body): axum::Json<Value>| async move {
                    seen.lock().unwrap().push((bot.clone(), body));
                    if bot == "botgood-token" {
                        axum::Json(json!({ "ok": true, "result": {} }))
                    } else {
                        axum::Json(json!({ "ok": false, "description": "Unauthorized" }))
                    }
                },
            ),
        )
        .with_state(seen.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

    let (status, view) = authed_call(
        &app,
        "PUT",
        uri,
        &token,
        json!({
            "mail": {
                "enabled": true, "host": "smtp.example.com", "port": 587, "security": "starttls",
                "username": "mailer", "password": "smtp-secret", "from_address": "noreply@example.com"
            },
            "telegram": { "enabled": true, "bot_token": "good-token", "chat_id": " 42 ", "api_base": api_base },
            "events": { "machine_offline": true, "sync_failed": false, "order_paid": true,
                        "expiry_reminder": true, "expiry_reminder_days": 5 }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    // Secrets never come back; only whether they are set.
    assert_eq!(view["mail"]["password_set"], true);
    assert_eq!(view["telegram"]["bot_token_set"], true);
    assert!(!view.to_string().contains("smtp-secret"));
    assert!(!view.to_string().contains("good-token"));
    assert_eq!(view["telegram"]["chat_id"], "42");
    assert_eq!(view["mail"]["security"], "starttls");

    // Saving again with empty secrets keeps the stored ones.
    let mut resend = view.clone();
    resend["mail"]["password"] = json!("");
    resend["telegram"]["bot_token"] = json!("");
    resend["mail"]["port"] = json!(465);
    let (status, view) = authed_call(&app, "PUT", uri, &token, resend).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["mail"]["password_set"], true);
    assert_eq!(view["mail"]["port"], 465);

    // The test message uses the stored token when the page leaves it empty.
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/system/notifications/test-telegram",
        &token,
        json!({ "telegram": { "chat_id": "42", "api_base": api_base } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, "botgood-token");
        assert_eq!(seen[0].1["chat_id"], "42");
        assert_eq!(seen[0].1["parse_mode"], "HTML");
    }

    // A token the Bot API rejects reports Telegram's reason.
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/system/notifications/test-telegram",
        &token,
        json!({ "telegram": { "bot_token": "bad", "chat_id": "42", "api_base": api_base } }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.to_string().contains("Unauthorized"), "{body}");

    // A bad recipient is caught before any connection is made.
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/system/notifications/test-mail",
        &token,
        json!({ "mail": view["mail"], "to": "not-an-address" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.to_string().contains("收件地址"), "{body}");

    // Reading needs system:read; a portal user has none.
    let (_, user) = authed_call(
        &app,
        "POST",
        "/api/v1/users",
        &token,
        json!({ "username": "plain", "display_name": "Plain", "password": "password123", "group_id": 2 }),
    )
    .await;
    let (_, login) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "plain", "password": "password123" }),
    )
    .await;
    if let Some(user_token) = login["token"].as_str() {
        let (status, _) = authed_call(&app, "GET", uri, user_token, Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{user}");
    }
}

#[tokio::test]
async fn admin_group_follows_the_admin_entry_permission() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn.clone(), false, true);
    let app = build_router(state.clone(), None);
    let token = setup_first_admin(&app, "first-admin-pw").await;

    // No checkbox any more: granting "进入管理后台" is what makes an admin group.
    let (status, group) = authed_call(
        &app,
        "POST",
        "/api/v1/groups",
        &token,
        json!({
            "slug": "support",
            "name": "客服",
            "grants": [
                { "code": "admin:read", "effect": "allow" },
                { "code": "dashboard:read", "effect": "allow" }
            ]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{group}");
    assert_eq!(group["is_admin"], true);
    let id = group["id"].as_i64().unwrap();

    // A member of it can sign in to the admin console.
    let (status, user) = authed_call(
        &app,
        "POST",
        "/api/v1/users",
        &token,
        json!({ "username": "agent", "display_name": "Agent", "password": "password123", "group_id": id }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{user}");
    let login = |target: &'static str| {
        json_call(
            &app,
            "POST",
            "/api/v1/auth/login",
            json!({ "username": "agent", "password": "password123", "target": target }),
        )
    };
    let (status, body) = login("admin").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Taking the permission away demotes the group, whatever an old client still sends.
    let (status, group) = authed_call(
        &app,
        "PUT",
        &format!("/api/v1/groups/{id}"),
        &token,
        json!({
            "name": "客服",
            "is_admin": true,
            "enabled": true,
            "grants": [{ "code": "dashboard:read", "effect": "allow" }]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{group}");
    assert_eq!(group["is_admin"], false);
    let (status, _) = login("admin").await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Groups saved before this rule existed are brought in line at startup.
    conn.execute(
        "UPDATE permission_groups SET is_admin = 1 WHERE slug = 'support'",
        &[],
    )
    .unwrap();
    assert_eq!(
        thorn_web::modules::iam::features::sync_admin_groups(&state).unwrap(),
        1
    );
    assert_eq!(
        thorn_web::modules::iam::features::sync_admin_groups(&state).unwrap(),
        0
    );
}

/// Decodes standard base64 (as lettre uses for non-ASCII text bodies).
fn decode_base64(input: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in input.bytes() {
        let Some(v) = ALPHABET.iter().position(|&a| a == c) else {
            continue;
        };
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    out
}

/// A local SMTP sink: accepts every message and keeps its decoded body.
async fn spawn_smtp_sink() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let mails: Arc<Mutex<Vec<String>>> = Arc::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let store = mails.clone();
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            let store = store.clone();
            tokio::spawn(async move {
                let (read, mut write) = stream.into_split();
                let mut lines = BufReader::new(read).lines();
                write.write_all(b"220 sink ESMTP\r\n").await.unwrap();
                let (mut in_data, mut in_body, mut body) = (false, false, String::new());
                while let Ok(Some(line)) = lines.next_line().await {
                    if in_data {
                        if line == "." {
                            in_data = false;
                            let text = String::from_utf8(decode_base64(&body)).unwrap_or_default();
                            store.lock().unwrap().push(text);
                            write.write_all(b"250 queued\r\n").await.unwrap();
                        } else if in_body {
                            body.push_str(&line);
                        } else if line.is_empty() {
                            in_body = true;
                        }
                        continue;
                    }
                    let reply: &[u8] =
                        match line.get(..4).unwrap_or("").to_ascii_uppercase().as_str() {
                            "EHLO" | "HELO" => b"250-sink\r\n250 8BITMIME\r\n",
                            "DATA" => {
                                (in_data, in_body) = (true, false);
                                body.clear();
                                b"354 go ahead\r\n"
                            }
                            "QUIT" => {
                                write.write_all(b"221 bye\r\n").await.unwrap();
                                break;
                            }
                            _ => b"250 ok\r\n",
                        };
                    write.write_all(reply).await.unwrap();
                }
            });
        }
    });
    (port, mails)
}

/// The six-digit code in the newest mail.
fn last_code(mails: &std::sync::Mutex<Vec<String>>) -> String {
    let mails = mails.lock().unwrap();
    let body = mails.last().expect("a mail was sent");
    let digits: String = body
        .split("验证码是：")
        .nth(1)
        .expect("code line")
        .chars()
        .filter(char::is_ascii_digit)
        .take(6)
        .collect();
    assert_eq!(digits.len(), 6, "{body}");
    digits
}

#[tokio::test]
async fn email_codes_guard_register_reset_and_email_change() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let token = setup_first_admin(&app, "first-admin-pw").await;
    let (port, mails) = spawn_smtp_sink().await;

    // Without site mail nothing changes: registering needs no code.
    let (_, config) = json_call(&app, "GET", "/api/v1/auth/config", Value::Null).await;
    assert_eq!(config["email_enabled"], false);
    assert_eq!(config["register_email_required"], false);

    let (status, body) = authed_call(
        &app,
        "PUT",
        "/api/v1/system/notifications",
        &token,
        json!({ "mail": {
            "enabled": true, "host": "127.0.0.1", "port": port, "security": "none",
            "from_address": "noreply@thorn.test", "verify_register": true
        } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, config) = json_call(&app, "GET", "/api/v1/auth/config", Value::Null).await;
    assert_eq!(config["email_enabled"], true);
    assert_eq!(config["register_email_required"], true);

    // ---- Register ----
    let register = |code: &str, username: &str| {
        json_call(
            &app,
            "POST",
            "/api/v1/auth/register",
            json!({ "username": username, "email": "New@Example.com", "password": "password123", "email_code": code }),
        )
    };
    let (status, body) = register("", "newbie").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.to_string().contains("请填写邮箱验证码"), "{body}");

    let send_register = || {
        json_call(
            &app,
            "POST",
            "/api/v1/auth/email-code",
            json!({ "purpose": "register", "email": "new@example.com" }),
        )
    };
    let (status, body) = send_register().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["message"], "验证码已发送到 n***@example.com");
    assert_eq!(body["cooldown"], 60);
    // Asking again right away is refused.
    let (status, body) = send_register().await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");

    let code = last_code(&mails);
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let (status, body) = register(wrong, "newbie").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.to_string().contains("还可以再试 4 次"), "{body}");

    let (status, body) = register(&code, "newbie").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["email"], "new@example.com");
    let session = body["token"].as_str().unwrap().to_string();
    let newbie = || async {
        let (_, users) = authed_call(&app, "GET", "/api/v1/users", &token, Value::Null).await;
        let mut users = users.as_array().unwrap().iter();
        users.find(|u| u["username"] == "newbie").unwrap().clone()
    };
    assert_eq!(newbie().await["email_verified"], true);
    // The code is used up, and the address is now taken.
    let (status, _) = register(&code, "other").await;
    assert_eq!(status, StatusCode::CONFLICT);

    // ---- Change email ----
    let profile = |email: &str, code: Option<&str>| {
        authed_call(
            &app,
            "PUT",
            "/api/v1/auth/profile",
            &session,
            json!({ "display_name": "Newbie", "email": email, "email_code": code }),
        )
    };
    let (status, body) = profile("moved@example.com", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/auth/profile/email-code",
        &session,
        json!({ "email": "moved@example.com" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let code = last_code(&mails);
    let (status, body) = profile("moved@example.com", Some(&code)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["email"], "moved@example.com");
    // An address typed in by an admin is not confirmed; the confirmed one still is.
    for (email, verified) in [("typo@example.com", false), ("moved@example.com", true)] {
        let mut user = newbie().await;
        user["email"] = json!(email);
        let uri = format!("/api/v1/users/{}", user["id"]);
        let (status, body) = authed_call(&app, "PUT", &uri, &token, user).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["email_verified"], verified, "{email}");
    }
    // Keeping the same address needs no code.
    let (status, body) = profile("moved@example.com", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // ---- Reset password ----
    let sent_before = mails.lock().unwrap().len();
    let (status, unknown) = json_call(
        &app,
        "POST",
        "/api/v1/auth/email-code",
        json!({ "purpose": "reset", "account": "nobody" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{unknown}");
    assert_eq!(
        mails.lock().unwrap().len(),
        sent_before,
        "no mail for an unknown account"
    );

    let (status, body) = json_call(
        &app,
        "POST",
        "/api/v1/auth/email-code",
        json!({ "purpose": "reset", "account": "moved@example.com" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // It is sent after the answer.
    for _ in 0..500 {
        if mails.lock().unwrap().len() > sent_before {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let code = last_code(&mails);
    let (status, body) = json_call(
        &app,
        "POST",
        "/api/v1/auth/reset-password",
        json!({ "account": "newbie", "code": code, "password": "brand-new-pw" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Signed out everywhere; the new password works.
    let (status, _) = authed_call(&app, "GET", "/api/v1/auth/me", &session, Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "newbie", "password": "brand-new-pw" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // And the code cannot be used twice.
    let (status, _) = json_call(
        &app,
        "POST",
        "/api/v1/auth/reset-password",
        json!({ "account": "newbie", "code": code, "password": "another-pw" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn setup_needs_a_token_even_when_none_was_configured() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let mut state = AppState::with_options(conn.clone(), false, true);
    state.guard_setup().unwrap();
    let token = state.setup_token.clone().expect("a token of its own");
    assert!(token.len() >= 32);
    let app = build_router(state, None);
    let (_, cfg) = json_call(&app, "GET", "/api/v1/auth/config", Value::Null).await;
    assert_eq!(cfg["setup_token_required"], true);
    assert!(!cfg.to_string().contains(&token));

    let setup = |token: &str| {
        json_call(
            &app,
            "POST",
            "/api/v1/auth/setup",
            json!({ "username": "root", "password": "correct-horse", "setup_token": token }),
        )
    };
    assert_eq!(setup("").await.0, StatusCode::FORBIDDEN);
    assert_eq!(setup("guess").await.0, StatusCode::FORBIDDEN);
    let (status, body) = setup(&token).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // A panel that is set up starts as before.
    let mut state = AppState::with_options(conn, false, true);
    state.guard_setup().unwrap();
    assert_eq!(state.setup_token, None);
}

#[tokio::test]
async fn registrations_are_limited_per_address() {
    use axum::extract::ConnectInfo;
    use http::StatusCode;
    use std::net::SocketAddr;
    use tower::ServiceExt;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    setup_first_admin(&app, "first-admin-pw").await;
    let register = async |ip: &str, username: &str| {
        let peer: SocketAddr = ip.parse().unwrap();
        let body = json!({ "username": username, "password": "password123" });
        let req = http::Request::builder()
            .method("POST")
            .uri("/api/v1/auth/register")
            .header("content-type", "application/json")
            .extension(ConnectInfo(peer))
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        app.clone().oneshot(req).await.unwrap().status()
    };

    let first = "[2001:db8:1:2::1]:1";
    assert_eq!(register(first, "user1").await, StatusCode::CREATED);
    // A name that is taken makes no account and does not count.
    assert_eq!(register(first, "user1").await, StatusCode::CONFLICT);
    for _ in 0..8 {
        assert!(state.register_limiter.attempt("2001:db8:1:2::/64"));
    }
    // One visitor has a whole /64 to pick addresses from.
    let second = "[2001:db8:1:2:ffff::9]:1";
    assert_eq!(register(second, "user2").await, StatusCode::CREATED);
    let refused = register(second, "user3").await;
    assert_eq!(refused, StatusCode::TOO_MANY_REQUESTS);
    let other = register("203.0.113.9:1", "user4").await;
    assert_eq!(other, StatusCode::CREATED);

    // Behind a proxy the panel does not trust, everyone has the same address.
    for _ in 0..99 {
        assert!(state.register_proxied_limiter.attempt(""));
    }
    let proxied = register("172.17.0.1:1", "user5").await;
    assert_eq!(proxied, StatusCode::CREATED);
    let refused = register("10.0.0.1:1", "user6").await;
    assert_eq!(refused, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn nodes_say_whose_client_addresses_they_believe() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    add_machine(&state, "m1").await;
    let node = |transport: Value| {
        json!({
            "machine_id": "m1", "name": "n", "tag": "n", "protocol": "vmess", "listen": "0.0.0.0",
            "port": 8443, "enabled": true, "users": [], "config": { "transport": transport },
        })
    };
    let open = json!({ "type": "tcp", "accept_proxy_protocol": true });
    let (status, body) =
        authed_call(&app, "POST", "/api/v1/nodes", &admin, node(open.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.to_string().contains("trusted_proxies"), "{body}");

    let closed =
        json!({ "type": "tcp", "accept_proxy_protocol": true, "trusted_proxies": ["10.0.0.0/8"] });
    let (status, body) = authed_call(&app, "POST", "/api/v1/nodes", &admin, node(closed)).await;
    assert!(status.is_success(), "{body}");
    let uri = format!("/api/v1/nodes/{}", body["node"]["id"]);
    let (status, _) = authed_call(&app, "PUT", &uri, &admin, node(open.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // One saved before this was checked can still be edited.
    let stored = json!({ "transport": open }).to_string();
    state
        .db
        .execute(
            "UPDATE nodes SET config_json = ?1",
            &[thorn_data::SqlValue::from(stored)],
        )
        .unwrap();
    let (status, body) = authed_call(&app, "PUT", &uri, &admin, node(open)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Registers a portal user and returns (user id, portal token).
async fn register_user(app: &axum::Router, username: &str) -> (i64, String) {
    let (status, body) = json_call(
        app,
        "POST",
        "/api/v1/auth/register",
        json!({ "username": username, "password": "password123" }),
    )
    .await;
    assert_eq!(status, http::StatusCode::CREATED, "{body}");
    let (status, login) = json_call(
        app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": username, "password": "password123" }),
    )
    .await;
    assert_eq!(status, http::StatusCode::OK, "{login}");
    (
        body["user"]["id"].as_i64().unwrap(),
        login["token"].as_str().unwrap().to_string(),
    )
}

#[tokio::test]
async fn shared_discounts_stay_within_their_limits() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;

    let plan = |slug: &str, price: i64| {
        json!({
            "slug": slug, "name": slug, "description": "", "price_cents": price,
            "currency": "CNY", "duration_days": 30, "endpoint_ids": [],
            "visible": true, "enabled": true, "sort_order": 0
        })
    };
    let (status, pro) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/plans",
        &admin,
        plan("pro", 9900),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{pro}");
    let (_, lite) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/plans",
        &admin,
        plan("lite", 1000),
    )
    .await;

    // Codes are normalized; a bad percentage is refused; duplicates conflict.
    let (status, card) = authed_call(
        &app,
        "POST",
        "/api/v1/gifts",
        &admin,
        common::shared_discount(
            json!({ "code": " spring20 ", "unit": "percent", "value": 20,
                "plan_ids": [pro["id"]], "max_uses": 2, "per_user_limit": 1 }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{card}");
    assert_eq!(card["gift"]["code"], "SPRING20");
    assert_eq!(card["codes"], json!([]));
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/gifts",
        &admin,
        common::shared_discount(json!({ "code": "BAD", "unit": "percent", "value": 120 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/gifts",
        &admin,
        common::shared_discount(json!({ "code": "spring20", "unit": "amount", "value": 100 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (_, alice) = register_user(&app, "alice").await;
    let (_, bob) = register_user(&app, "bob").await;
    let (_, carol) = register_user(&app, "carol").await;

    // Quote: 20% off 99.00, only on the pro plan.
    let (status, quote) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/gifts/quote",
        &alice,
        json!({ "code": "spring20", "plan_id": pro["id"] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{quote}");
    assert_eq!(quote["discount_cents"], 1980);
    assert_eq!(quote["amount_cents"], 7920);
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/gifts/quote",
        &alice,
        json!({ "code": "SPRING20", "plan_id": lite["id"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not valid for this plan");

    let order = |token: String| {
        let app = app.clone();
        let plan_id = pro["id"].clone();
        async move {
            authed_call(
                &app,
                "POST",
                "/api/v1/portal/orders",
                &token,
                json!({ "plan_id": plan_id, "payment_provider": "manual", "coupon_code": "spring20" }),
            )
            .await
        }
    };
    let (status, first) = order(alice.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    assert_eq!(first["amount_cents"], 7920);
    assert_eq!(first["discount_cents"], 1980);
    assert_eq!(first["coupon_code"], "SPRING20");
    // Once per user.
    let (status, _) = order(alice.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Two uses in total.
    let (status, _) = order(bob.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = order(carol.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "used up");

    // Cancelling an order gives the use back.
    let no = first["order_no"].as_str().unwrap();
    let (status, _) = authed_call(
        &app,
        "POST",
        &format!("/api/v1/portal/orders/{no}/cancel"),
        &alice,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = order(carol.clone()).await;
    assert_eq!(status, StatusCode::CREATED);

    let (_, list) = authed_call(&app, "GET", "/api/v1/gifts", &admin, Value::Null).await;
    assert_eq!(list[0]["used"], 2);

    // A card that takes the whole price makes a paid plan free, which activates it.
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/gifts",
        &admin,
        common::shared_discount(json!({ "code": "GIFT", "unit": "percent", "value": 100 })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, dave) = register_user(&app, "dave").await;
    let (status, gift) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/orders",
        &dave,
        json!({ "plan_id": lite["id"], "payment_provider": "manual", "coupon_code": "gift" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{gift}");
    assert_eq!(gift["amount_cents"], 0);
    assert_eq!(gift["status"], "paid");

    // Disabled or deleted codes stop working; orders keep the code they used.
    let id = list[0]["id"].as_i64().unwrap();
    let (status, _) = authed_call(
        &app,
        "DELETE",
        &format!("/api/v1/gifts/{id}"),
        &admin,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, orders) = authed_call(
        &app,
        "GET",
        "/api/v1/subscriptions/orders",
        &admin,
        Value::Null,
    )
    .await;
    assert!(
        orders
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["coupon_code"] == "SPRING20")
    );
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/gifts/quote",
        &dave,
        json!({ "code": "spring20", "plan_id": pro["id"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn tickets_go_back_and_forth_between_user_and_staff() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    let (_, alice) = register_user(&app, "alice").await;
    let (_, bob) = register_user(&app, "bob").await;

    let (status, created) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/tickets",
        &alice,
        json!({ "subject": "  节点连不上 ", "body": "香港节点一直超时" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["ticket"]["id"].as_i64().unwrap();
    assert_eq!(created["ticket"]["subject"], "节点连不上");
    assert_eq!(created["ticket"]["status"], "open");
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/tickets",
        &alice,
        json!({ "subject": "x", "body": "  " }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Another user cannot see it; a portal session cannot use the admin API.
    let (status, _) = authed_call(
        &app,
        "GET",
        &format!("/api/v1/portal/tickets/{id}"),
        &bob,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, mine) = authed_call(&app, "GET", "/api/v1/portal/tickets", &bob, Value::Null).await;
    assert_eq!(mine.as_array().unwrap().len(), 0);
    let (status, _) = authed_call(&app, "GET", "/api/v1/tickets", &alice, Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Waiting for staff shows on the dashboard.
    let (_, dash) = authed_call(&app, "GET", "/api/v1/dashboard", &admin, Value::Null).await;
    assert_eq!(dash["pending_tickets"], 1);

    let (status, open) = authed_call(
        &app,
        "GET",
        "/api/v1/tickets?status=open",
        &admin,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(open[0]["username"], "alice");
    let (status, answered) = authed_call(
        &app,
        "POST",
        &format!("/api/v1/tickets/{id}/reply"),
        &admin,
        json!({ "body": "已重启，请再试一下" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    assert_eq!(answered["ticket"]["status"], "answered");
    assert_eq!(answered["messages"].as_array().unwrap().len(), 2);
    assert_eq!(answered["messages"][1]["is_staff"], true);
    let (_, dash) = authed_call(&app, "GET", "/api/v1/dashboard", &admin, Value::Null).await;
    assert_eq!(dash["pending_tickets"], 0);

    // The user replies (back to open), then closes it; replying again reopens it.
    let (_, back) = authed_call(
        &app,
        "POST",
        &format!("/api/v1/portal/tickets/{id}/reply"),
        &alice,
        json!({ "body": "还是不行" }),
    )
    .await;
    assert_eq!(back["ticket"]["status"], "open");
    let (_, closed) = authed_call(
        &app,
        "POST",
        &format!("/api/v1/portal/tickets/{id}/close"),
        &alice,
        Value::Null,
    )
    .await;
    assert_eq!(closed["ticket"]["status"], "closed");
    let (_, reopened) = authed_call(
        &app,
        "POST",
        &format!("/api/v1/portal/tickets/{id}/reply"),
        &alice,
        json!({ "body": "又断了" }),
    )
    .await;
    assert_eq!(reopened["ticket"]["status"], "open");

    // Staff can close and delete.
    let (status, _) = authed_call(
        &app,
        "POST",
        &format!("/api/v1/tickets/{id}/status"),
        &admin,
        json!({ "status": "closed" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = authed_call(
        &app,
        "DELETE",
        &format!("/api/v1/tickets/{id}"),
        &admin,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, all) = authed_call(&app, "GET", "/api/v1/tickets", &admin, Value::Null).await;
    assert_eq!(all.as_array().unwrap().len(), 0);

    // At most five unclosed tickets per user.
    for n in 0..5 {
        let (status, _) = authed_call(
            &app,
            "POST",
            "/api/v1/portal/tickets",
            &bob,
            json!({ "subject": format!("q{n}"), "body": "?" }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/tickets",
        &bob,
        json!({ "subject": "q5", "body": "?" }),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

/// Raw request for webhook endpoints, which answer in each provider's own format.
async fn raw_call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: &str,
) -> (http::StatusCode, String) {
    use tower::ServiceExt;
    let resp = app
        .clone()
        .oneshot(
            http::Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(axum::body::Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn payment_channels_settle_orders_from_signed_callbacks() {
    use http::StatusCode;
    use std::collections::BTreeMap;
    use thorn_web::modules::payments::crypto::form_encode;
    use thorn_web::modules::payments::providers::epay;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;

    // Out of the box only manual confirmation is offered.
    let (status, settings) =
        authed_call(&app, "GET", "/api/v1/system/payments", &admin, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["channels"][0]["code"], "manual");
    let kinds: Vec<&str> = settings["gateways"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["manual", "stripe", "epay", "btcpay", "nowpayments"]);

    // Online channels need the public address for their callbacks.
    let epay_channel = |enabled: bool| {
        json!({ "code": "alipay", "kind": "epay", "name": "支付宝", "enabled": enabled,
                "config": { "api_url": "https://pay.example.com/", "pid": "1001", "key": "s3cret", "pay_type": "alipay" } })
    };
    let (status, err) = authed_call(
        &app,
        "PUT",
        "/api/v1/system/payments",
        &admin,
        json!({ "public_url": "", "channels": [epay_channel(true)] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{err}");
    let (status, saved) = authed_call(
        &app,
        "PUT",
        "/api/v1/system/payments",
        &admin,
        json!({
            "public_url": "https://panel.example.com/",
            "channels": [
                { "code": "manual", "kind": "manual", "name": "银行转账", "enabled": true,
                  "config": { "instructions": "请转账 {amount}，备注 {order_no}" } },
                epay_channel(true),
            ]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let alipay = &saved["channels"][1];
    assert!(
        alipay["config"].get("key").is_none(),
        "secrets stay on the server: {alipay}"
    );
    assert_eq!(alipay["secrets_set"], json!(["key"]));
    assert_eq!(
        alipay["webhook_url"],
        "https://panel.example.com/api/v1/payments/webhook/alipay"
    );

    let (status, plan) = authed_call(&app, "POST", "/api/v1/subscriptions/plans", &admin, json!({
        "slug": "pro", "name": "Pro", "description": "", "price_cents": 3500, "currency": "CNY",
        "duration_days": 30, "endpoint_ids": [], "visible": true, "enabled": true, "sort_order": 0
    })).await;
    assert_eq!(status, StatusCode::CREATED, "{plan}");
    let (_, user) = register_user(&app, "payer").await;

    let (_, providers) = authed_call(
        &app,
        "GET",
        "/api/v1/portal/payment-providers",
        &user,
        Value::Null,
    )
    .await;
    let codes: Vec<&str> = providers
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["manual", "alipay"]);
    assert_eq!(providers[1]["kind"], "epay");

    // Manual orders show the admin's own instructions.
    let (status, manual) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/orders",
        &user,
        json!({ "plan_id": plan["id"], "payment_provider": "manual" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{manual}");
    let manual_no = manual["order_no"].as_str().unwrap().to_string();
    assert_eq!(
        manual["payment_instructions"],
        format!("请转账 CNY 35.00，备注 {manual_no}")
    );
    authed_call(
        &app,
        "POST",
        &format!("/api/v1/portal/orders/{manual_no}/cancel"),
        &user,
        Value::Null,
    )
    .await;

    // EPay orders redirect to the signed submit URL.
    let (status, order) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/orders",
        &user,
        json!({ "plan_id": plan["id"], "payment_provider": "alipay" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_no = order["order_no"].as_str().unwrap().to_string();
    let checkout = order["checkout_url"].as_str().unwrap();
    assert!(
        checkout.starts_with("https://pay.example.com/submit.php?"),
        "{checkout}"
    );
    assert!(
        checkout.contains(&format!("out_trade_no={order_no}")),
        "{checkout}"
    );
    assert!(checkout.contains(
        "notify_url=https%3A%2F%2Fpanel.example.com%2Fapi%2Fv1%2Fpayments%2Fwebhook%2Falipay"
    ));

    let notify = |order_no: &str, money: &str, key: &str| {
        let mut p: BTreeMap<String, String> = [
            ("pid", "1001"),
            ("trade_no", "EP123"),
            ("out_trade_no", order_no),
            ("type", "alipay"),
            ("name", "Pro"),
            ("money", money),
            ("trade_status", "TRADE_SUCCESS"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let sign = epay::sign(&p, key);
        p.insert("sign".into(), sign);
        p.insert("sign_type".into(), "MD5".into());
        let pairs: Vec<_> = p.iter().collect();
        form_encode(&pairs)
    };
    let order_status = |no: String| {
        let app = app.clone();
        let user = user.clone();
        async move {
            let (_, orders) =
                authed_call(&app, "GET", "/api/v1/portal/orders", &user, Value::Null).await;
            orders
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["order_no"] == no.as_str())
                .unwrap()["status"]
                .as_str()
                .unwrap()
                .to_string()
        }
    };

    // Forged or wrong-amount callbacks change nothing.
    let hook = "/api/v1/payments/webhook/alipay";
    let (status, _) = raw_call(
        &app,
        "GET",
        &format!("{hook}?{}", notify(&order_no, "35.00", "wrong")),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = raw_call(
        &app,
        "GET",
        &format!("{hook}?{}", notify(&order_no, "0.01", "s3cret")),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // A callback for the manual order through this channel is refused.
    let (status, _) = raw_call(
        &app,
        "GET",
        &format!("{hook}?{}", notify(&manual_no, "35.00", "s3cret")),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(order_status(order_no.clone()).await, "pending");

    // The genuine one settles the order; a redelivery (as a POST form) is acknowledged.
    let (status, reply) = raw_call(
        &app,
        "GET",
        &format!("{hook}?{}", notify(&order_no, "35.00", "s3cret")),
        "",
    )
    .await;
    assert_eq!((status, reply.as_str()), (StatusCode::OK, "success"));
    assert_eq!(order_status(order_no.clone()).await, "paid");
    let (status, reply) = raw_call(&app, "POST", hook, &notify(&order_no, "35.00", "s3cret")).await;
    assert_eq!((status, reply.as_str()), (StatusCode::OK, "success"));
    let (_, sub) = authed_call(
        &app,
        "GET",
        "/api/v1/portal/subscription",
        &user,
        Value::Null,
    )
    .await;
    assert_eq!(sub["subscription"]["status"], "active", "{sub}");

    // Paying an order the user had cancelled still activates it.
    let (_, second) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/orders",
        &user,
        json!({ "plan_id": plan["id"], "payment_provider": "alipay" }),
    )
    .await;
    let second_no = second["order_no"].as_str().unwrap().to_string();
    authed_call(
        &app,
        "POST",
        &format!("/api/v1/portal/orders/{second_no}/cancel"),
        &user,
        Value::Null,
    )
    .await;
    assert_eq!(order_status(second_no.clone()).await, "cancelled");
    let (status, _) = raw_call(&app, "POST", hook, &notify(&second_no, "35.00", "s3cret")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(order_status(second_no).await, "paid");

    // Orders outlive the account of their buyer: the open one is cancelled, and a payment that
    // still comes in is noted without opening anything up.
    let (gone, gone_token) = register_user(&app, "gone").await;
    let mut numbers = Vec::new();
    for _ in 0..2 {
        let (_, order) = authed_call(
            &app,
            "POST",
            "/api/v1/portal/orders",
            &gone_token,
            json!({ "plan_id": plan["id"], "payment_provider": "alipay" }),
        )
        .await;
        numbers.push(order["order_no"].as_str().unwrap().to_string());
    }
    raw_call(&app, "POST", hook, &notify(&numbers[0], "35.00", "s3cret")).await;
    let uri = format!("/api/v1/users/{gone}");
    let (status, body) = authed_call(&app, "DELETE", &uri, &admin, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let orders = async || {
        let uri = "/api/v1/subscriptions/orders";
        let (_, all) = authed_call(&app, "GET", uri, &admin, Value::Null).await;
        let find = |no: &String| {
            let order = all
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["order_no"] == **no);
            let o = order.expect("the order is still there");
            assert_eq!(
                (&o["user_id"], &o["username"]),
                (&Value::Null, &json!("gone"))
            );
            o["status"].as_str().unwrap().to_string()
        };
        numbers.iter().map(find).collect::<Vec<_>>()
    };
    assert_eq!(orders().await, ["paid", "cancelled"]);
    for _ in 0..2 {
        let (status, _) =
            raw_call(&app, "POST", hook, &notify(&numbers[1], "35.00", "s3cret")).await;
        assert_eq!(status, StatusCode::OK);
    }
    assert_eq!(orders().await, ["paid", "paid"]);
    let uri = format!("/api/v1/subscriptions/plans/{}", plan["id"]);
    let (status, body) = authed_call(&app, "DELETE", &uri, &admin, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    // The name is free again, and the new account does not get the old orders.
    let (_, again) = register_user(&app, "gone").await;
    let (_, own) = authed_call(&app, "GET", "/api/v1/portal/orders", &again, Value::Null).await;
    assert_eq!(own, json!([]));

    // A disabled channel cannot take new orders but still accepts callbacks.
    let (status, _) = authed_call(&app, "PUT", "/api/v1/system/payments", &admin, json!({
        "public_url": "https://panel.example.com",
        "channels": [ { "code": "manual", "kind": "manual", "name": "银行转账", "enabled": true }, epay_channel(false) ]
    })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, err) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/orders",
        &user,
        json!({ "plan_id": plan["id"], "payment_provider": "alipay" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{err}");
    let (status, _) = raw_call(
        &app,
        "GET",
        &format!("{hook}?{}", notify(&order_no, "35.00", "s3cret")),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = raw_call(&app, "POST", "/api/v1/payments/webhook/nope", "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn forward_routes_keep_an_entry_relay_in_step_with_the_landing() {
    use thorn_web::modules::machines::contracts::UpdateMachineReq;
    use thorn_web::modules::nodes::contracts::UpdateNodeReq;
    use thorn_web::modules::subscriptions::contracts::UpsertEndpointReq;
    use thorn_web::modules::subscriptions::features as sub_features;
    use thorn_web::modules::subscriptions::renderer::resolve_endpoint;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);

    for (id, host) in [("cn-entry", "203.0.113.10"), ("us-land", "us.example.com")] {
        machine_features::create_machine(
            &state,
            CreateMachineReq {
                machine_id: id.into(),
                name: id.to_uppercase(),
                token: None,
                remark: String::new(),
                region: None,
                public_host: Some(host.into()),
                traffic_limit_bytes: None,
                expires_at: None,
            },
        )
        .await
        .unwrap();
    }
    let node = |machine: &str, tag: &str, protocol: &str, port: u16, config: Value| CreateNodeReq {
        machine_id: machine.into(),
        name: tag.into(),
        tag: Some(tag.into()),
        protocol: protocol.into(),
        listen: "0.0.0.0".into(),
        port,
        enabled: true,
        config,
        users: vec![],
    };
    let tls = json!({ "cert_path": "/cert.pem", "key_path": "/key.pem" });
    let trojan = node_features::create_node(
        &state,
        node("us-land", "us-trojan", "trojan", 443, json!({ "tls": tls })),
    )
    .await
    .unwrap()
    .node;
    let hy2 = node_features::create_node(
        &state,
        node(
            "us-land",
            "us-hy2",
            "hysteria2",
            8443,
            json!({ "tls": tls }),
        ),
    )
    .await
    .unwrap()
    .node;
    let vision = node_features::create_node(
        &state,
        node(
            "us-land",
            "us-vision",
            "vless",
            9443,
            json!({ "reality": {
                "private_key": "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqwXf7pR25LCo",
                "dest": "www.microsoft.com:443",
                "server_names": ["www.microsoft.com"],
                "short_ids": ["0123456789abcdef"]
            } }),
        ),
    )
    .await
    .unwrap()
    .node;
    // Port 443 on the entry is already taken, so the relay cannot reuse the landing's port.
    node_features::create_node(
        &state,
        node("cn-entry", "cn-socks", "socks", 443, json!({})),
    )
    .await
    .unwrap();

    let route = |name: &str, landing: u64, port: Option<u16>| UpsertEndpointReq {
        name: name.into(),
        mode: "forward".into(),
        node_id: Some(landing as i64),
        chain_node_ids: vec![],
        relay_machine_id: Some("cn-entry".into()),
        relay_port: port,
        relay_proxy_protocol: true,
        relay_external: false,
        relay_trusted_ips: vec![],
        plan_ids: None,
        host_override: None,
        port_override: None,
        sni_override: None,
        fingerprint: None,
        skip_cert_verify: false,
        rate_multiplier: 1.0,
        sort_order: Some(0),
        enabled: true,
        client_overrides: json!({}),
        remark: String::new(),
    };
    let spec_of = |specs: &[Value], tag: &str| specs.iter().find(|s| s["tag"] == tag).cloned();

    // 1. Trojan landing: auto port, TCP only, real client IP passed on.
    let ep = sub_features::create_endpoint(&state, route("美国中转", trojan.id, None))
        .await
        .unwrap();
    let relay = ep.relay.clone().expect("relay listener");
    assert_eq!(
        (relay.machine_id.as_str(), relay.port, relay.target.as_str()),
        ("cn-entry", 20000, "us.example.com:443")
    );
    assert!(!relay.udp && relay.proxy_protocol);
    let relay_tag = format!("relay-{}", ep.id);
    let entry_specs = desired_nodes(&state, "cn-entry");
    let spec = spec_of(&entry_specs, &relay_tag).unwrap();
    assert_eq!(spec["type"], "dokodemo");
    assert_eq!(spec["port"], 20000);
    assert_eq!(spec["send_proxy_protocol"], true);
    let land_specs = desired_nodes(&state, "us-land");
    assert_eq!(
        spec_of(&land_specs, "us-trojan").unwrap()["transport"],
        json!({ "type": "tcp", "detect_proxy_protocol": true, "trusted_proxies": ["203.0.113.10"] })
    );

    // Clients dial the entry relay, with the landing's own settings.
    let resolve = |id: i64| {
        let ep = state.subscriptions.require_endpoint(id).unwrap();
        let nodes = state
            .nodes
            .list(None)
            .unwrap()
            .into_iter()
            .map(|n| (n.id, n))
            .collect();
        let machines = state
            .machines
            .list()
            .unwrap()
            .into_iter()
            .map(|m| (m.machine_id.clone(), m))
            .collect();
        resolve_endpoint(&ep, &nodes, &machines)
    };
    let hop = &resolve(ep.id).unwrap().hops[0];
    assert_eq!((hop.server.as_str(), hop.port), ("203.0.113.10", 20000));
    assert_eq!(hop.node.id, trojan.id as i64);

    // 2. A requested port that is taken is refused; Hysteria2 needs UDP and cannot carry headers.
    let taken = sub_features::create_endpoint(&state, route("HY2", hy2.id, Some(20000))).await;
    assert!(format!("{:?}", taken.unwrap_err()).contains("Conflict"));
    let hy_ep = sub_features::create_endpoint(&state, route("HY2", hy2.id, Some(30000)))
        .await
        .unwrap();
    let hy_relay = hy_ep.relay.unwrap();
    assert!(hy_relay.udp && !hy_relay.proxy_protocol);
    assert_eq!(hy_relay.target, "us.example.com:8443");

    // Vision keeps Vision: no PROXY header on that landing.
    let vision_ep = sub_features::create_endpoint(&state, route("Vision", vision.id, None))
        .await
        .unwrap();
    assert!(!vision_ep.relay.as_ref().unwrap().proxy_protocol);
    assert_eq!(vision_ep.relay.as_ref().unwrap().port, 9443);
    let land_specs = desired_nodes(&state, "us-land");
    assert!(
        spec_of(&land_specs, "us-vision")
            .unwrap()
            .get("transport")
            .is_none()
    );
    assert!(
        spec_of(&land_specs, "us-hy2")
            .unwrap()
            .get("transport")
            .is_none()
    );

    // 3. The relay belongs to its route: direct edits are refused.
    let relay_id = relay.node_id as u64;
    let err = node_features::toggle_node(&state, relay_id, Some(false))
        .await
        .unwrap_err();
    assert!(format!("{err:?}").contains("线路管理"));
    assert!(node_features::delete_node(&state, relay_id).await.is_err());
    let listed = node_features::list_nodes(&state, Some("cn-entry"))
        .await
        .unwrap();
    let managed = listed.iter().find(|n| n.id == relay_id).unwrap();
    assert_eq!(managed.managed_by.as_ref().unwrap().endpoint_id, ep.id);

    // 4. The relay follows the landing's port and address.
    node_features::update_node(
        &state,
        trojan.id,
        UpdateNodeReq {
            name: trojan.name.clone(),
            tag: trojan.tag.clone(),
            protocol: "trojan".into(),
            listen: "0.0.0.0".into(),
            port: 10443,
            enabled: true,
            config: json!({ "tls": tls }),
            users: vec![],
        },
    )
    .await
    .unwrap();
    machine_features::update_machine(
        &state,
        "us-land",
        UpdateMachineReq {
            name: "US-LAND".into(),
            remark: String::new(),
            token: None,
            region: None,
            public_host: Some("us2.example.com".into()),
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .unwrap();
    let entry_specs = desired_nodes(&state, "cn-entry");
    assert_eq!(
        spec_of(&entry_specs, &relay_tag).unwrap()["target"],
        "us2.example.com:10443"
    );

    // 5. A disabled route stops forwarding and the landing stops expecting headers.
    let mut off = route("美国中转", trojan.id, None);
    off.enabled = false;
    sub_features::update_endpoint(&state, ep.id, off)
        .await
        .unwrap();
    let entry_specs = desired_nodes(&state, "cn-entry");
    assert!(spec_of(&entry_specs, &relay_tag).is_none());
    let land_specs = desired_nodes(&state, "us-land");
    assert!(
        spec_of(&land_specs, "us-trojan")
            .unwrap()
            .get("transport")
            .is_none()
    );
    assert!(resolve(ep.id).is_err());

    // 6. Turning it into a direct route, or deleting it, removes the relay listener.
    let mut direct = route("美国直连", trojan.id, None);
    direct.mode = "direct".into();
    let back = sub_features::update_endpoint(&state, ep.id, direct)
        .await
        .unwrap();
    assert!(back.relay.is_none());
    assert!(state.nodes.get(relay_id).unwrap().is_none());
    sub_features::delete_endpoint(&state, hy_ep.id)
        .await
        .unwrap();
    assert!(state.nodes.get(hy_relay.node_id as u64).unwrap().is_none());

    // 7. Forwarding inside one machine, or onto another relay, is refused.
    let mut same = route("同机", vision.id, None);
    same.relay_machine_id = Some("us-land".into());
    assert!(sub_features::create_endpoint(&state, same).await.is_err());
    let vision_relay = vision_ep.relay.unwrap().node_id as u64;
    assert!(
        sub_features::create_endpoint(&state, route("套娃", vision_relay, None))
            .await
            .is_err()
    );

    // 8. An external forwarder (no Rose on the entry): clients dial its address, the landing
    //    trusts its sources to announce clients, and no listener is created anywhere.
    let external = |name: &str, landing: u64, pp: bool, ips: &[&str]| {
        let mut req = route(name, landing, None);
        req.relay_external = true;
        req.relay_machine_id = None;
        req.host_override = Some("relay.thirdparty.net".into());
        req.port_override = Some(31000);
        req.relay_proxy_protocol = pp;
        req.relay_trusted_ips = ips.iter().map(|s| s.to_string()).collect();
        req
    };
    let nodes_before = state.nodes.list(None).unwrap().len();
    let ext = sub_features::create_endpoint(
        &state,
        external(
            "第三方中转",
            trojan.id,
            true,
            &["198.51.100.0/24", " ", "198.51.100.0/24"],
        ),
    )
    .await
    .unwrap();
    assert!(ext.relay_external && ext.relay.is_none());
    assert_eq!(ext.relay_trusted_ips, vec!["198.51.100.0/24".to_string()]);
    assert_eq!(state.nodes.list(None).unwrap().len(), nodes_before);
    let land_specs = desired_nodes(&state, "us-land");
    assert_eq!(
        spec_of(&land_specs, "us-trojan").unwrap()["transport"],
        json!({ "type": "tcp", "detect_proxy_protocol": true, "trusted_proxies": ["198.51.100.0/24"] })
    );
    let hop = &resolve(ext.id).unwrap().hops[0];
    assert_eq!(
        (hop.server.as_str(), hop.port),
        ("relay.thirdparty.net", 31000)
    );

    // The address is required, and real IPs need sources and a landing that can take headers.
    let mut no_port = external("x", trojan.id, false, &[]);
    no_port.port_override = None;
    assert!(
        sub_features::create_endpoint(&state, no_port)
            .await
            .is_err()
    );
    assert!(
        sub_features::create_endpoint(&state, external("x", trojan.id, true, &[]))
            .await
            .is_err()
    );
    assert!(
        sub_features::create_endpoint(&state, external("x", trojan.id, false, &["not-an-ip"]))
            .await
            .is_err()
    );
    assert!(
        sub_features::create_endpoint(&state, external("x", hy2.id, true, &["198.51.100.7"]))
            .await
            .is_err()
    );
    sub_features::create_endpoint(&state, external("HY2 外部", hy2.id, false, &[]))
        .await
        .unwrap();

    // 9. Switching a panel-run relay to an external entry removes its listener.
    let vision_ep_id = state
        .subscriptions
        .list_endpoints()
        .unwrap()
        .into_iter()
        .find(|e| e.name == "Vision")
        .unwrap()
        .id;
    let switched = sub_features::update_endpoint(
        &state,
        vision_ep_id,
        external("Vision", vision.id, false, &[]),
    )
    .await
    .unwrap();
    assert!(switched.relay_external && switched.relay.is_none());
    assert!(state.nodes.get(vision_relay).unwrap().is_none());

    // 10. Deleting the external route stops the landing from expecting headers.
    sub_features::delete_endpoint(&state, ext.id).await.unwrap();
    let land_specs = desired_nodes(&state, "us-land");
    assert!(
        spec_of(&land_specs, "us-trojan")
            .unwrap()
            .get("transport")
            .is_none()
    );
}

#[tokio::test]
async fn routes_choose_their_plans_from_the_route_form() {
    use thorn_web::modules::subscriptions::contracts::{UpsertEndpointReq, UpsertPlanReq};
    use thorn_web::modules::subscriptions::features as sub_features;
    use thorn_web::modules::subscriptions::projection::plan_endpoint_ids;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);

    machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "hk".into(),
            name: "HK".into(),
            token: None,
            remark: String::new(),
            region: None,
            public_host: Some("hk.example.com".into()),
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .unwrap();
    let node = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "hk".into(),
            name: "hk-trojan".into(),
            tag: Some("hk-trojan".into()),
            protocol: "trojan".into(),
            listen: "0.0.0.0".into(),
            port: 443,
            enabled: true,
            config: json!({ "tls": { "cert_path": "/cert.pem", "key_path": "/key.pem" } }),
            users: vec![],
        },
    )
    .await
    .unwrap()
    .node;

    let plan = |slug: &str| UpsertPlanReq {
        slug: slug.into(),
        name: slug.into(),
        description: String::new(),
        price_cents: 1000,
        currency: "CNY".into(),
        duration_days: 30,
        traffic_limit_bytes: None,
        speed_limit_bps: None,
        device_limit: None,
        endpoint_ids: vec![],
        visible: true,
        enabled: true,
        sort_order: 0,
        billing: Default::default(),
    };
    let basic = sub_features::create_plan(&state, plan("basic"))
        .await
        .unwrap();
    let pro = sub_features::create_plan(&state, plan("pro"))
        .await
        .unwrap();

    let route = |plan_ids: Option<Vec<i64>>| UpsertEndpointReq {
        name: "香港".into(),
        mode: "direct".into(),
        node_id: Some(node.id as i64),
        chain_node_ids: vec![],
        relay_machine_id: None,
        relay_port: None,
        relay_proxy_protocol: true,
        relay_external: false,
        relay_trusted_ips: vec![],
        plan_ids,
        host_override: None,
        port_override: None,
        sni_override: None,
        fingerprint: None,
        skip_cert_verify: false,
        rate_multiplier: 1.0,
        sort_order: Some(0),
        enabled: true,
        client_overrides: json!({}),
        remark: String::new(),
    };
    let routes_of = |id: i64| plan_endpoint_ids(&state.subscriptions.require_plan(id).unwrap());

    // Created straight into both plans.
    let ep = sub_features::create_endpoint(&state, route(Some(vec![basic.id, pro.id, pro.id])))
        .await
        .unwrap();
    assert_eq!(routes_of(basic.id), vec![ep.id]);
    assert_eq!(routes_of(pro.id), vec![ep.id]);

    // Saving with a smaller set drops it from the plan left out.
    sub_features::update_endpoint(&state, ep.id, route(Some(vec![pro.id])))
        .await
        .unwrap();
    assert!(routes_of(basic.id).is_empty());
    assert_eq!(routes_of(pro.id), vec![ep.id]);

    // No plan_ids leaves membership as it was.
    sub_features::update_endpoint(&state, ep.id, route(None))
        .await
        .unwrap();
    assert_eq!(routes_of(pro.id), vec![ep.id]);

    // An unknown plan is refused before anything changes.
    let err = sub_features::update_endpoint(&state, ep.id, route(Some(vec![9999])))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("9999"), "{err}");
    assert_eq!(routes_of(pro.id), vec![ep.id]);
}

#[tokio::test]
async fn a_sqlite_panel_copies_into_postgres() {
    use http::StatusCode;
    use thorn_data::copy_sqlite_to_postgres;
    use thorn_web::modules::subscriptions::contracts::{UpsertEndpointReq, UpsertPlanReq};
    use thorn_web::modules::subscriptions::features as sub_features;
    use thorn_web::modules::subscriptions::projection::plan_endpoint_ids;

    let Some(pg) = test_pg() else {
        eprintln!("THORN_TEST_DATABASE_URL not set; skipping the SQLite -> PostgreSQL copy");
        return;
    };

    // A panel on SQLite with an administrator, a machine, a node, plans and a route.
    let sqlite = Database::open_sqlite(":memory:").unwrap();
    run_migrations(&sqlite).unwrap();
    let state = AppState::with_options(sqlite.clone(), false, true);
    let app = build_router(state.clone(), None);
    let (status, body) = json_call(
        &app,
        "POST",
        "/api/v1/auth/setup",
        json!({ "username": "root", "display_name": "Owner", "password": "correct-horse" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    machine_features::create_machine(
        &state,
        CreateMachineReq {
            machine_id: "hk".into(),
            name: "HK".into(),
            token: None,
            remark: "香港 'quoted'".into(),
            region: None,
            public_host: Some("hk.example.com".into()),
            traffic_limit_bytes: Some(1 << 40),
            expires_at: None,
        },
    )
    .await
    .unwrap();
    let node = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "hk".into(),
            name: "hk-trojan".into(),
            tag: Some("hk-trojan".into()),
            protocol: "trojan".into(),
            listen: "0.0.0.0".into(),
            port: 443,
            enabled: true,
            config: json!({ "tls": { "cert_path": "/cert.pem", "key_path": "/key.pem" } }),
            users: vec![],
        },
    )
    .await
    .unwrap()
    .node;
    let plan = |slug: &str| UpsertPlanReq {
        slug: slug.into(),
        name: slug.into(),
        description: String::new(),
        price_cents: 1000,
        currency: "CNY".into(),
        duration_days: 30,
        traffic_limit_bytes: None,
        speed_limit_bps: None,
        device_limit: None,
        endpoint_ids: vec![],
        visible: true,
        enabled: true,
        sort_order: 0,
        billing: Default::default(),
    };
    let basic = sub_features::create_plan(&state, plan("basic"))
        .await
        .unwrap();
    let pro = sub_features::create_plan(&state, plan("pro"))
        .await
        .unwrap();
    let route = UpsertEndpointReq {
        name: "香港".into(),
        mode: "direct".into(),
        node_id: Some(node.id as i64),
        chain_node_ids: vec![],
        relay_machine_id: None,
        relay_port: None,
        relay_proxy_protocol: true,
        relay_external: false,
        relay_trusted_ips: vec![],
        plan_ids: Some(vec![pro.id]),
        host_override: None,
        port_override: None,
        sni_override: None,
        fingerprint: None,
        skip_cert_verify: false,
        rate_multiplier: 1.5,
        sort_order: Some(0),
        enabled: true,
        client_overrides: json!({}),
        remark: String::new(),
    };
    let ep = sub_features::create_endpoint(&state, route).await.unwrap();

    let copied = copy_sqlite_to_postgres(&sqlite, &pg, false).expect("copy");
    let rows = |t: &str| copied.iter().find(|c| c.table == t).unwrap().rows;
    assert_eq!(rows("machines"), 1);
    assert_eq!(rows("sub_plans"), 2);
    assert_eq!(rows("users"), 1);

    // The same panel, now on PostgreSQL.
    let pg_state = AppState::with_options(pg.clone(), false, true);
    let pg_app = build_router(pg_state.clone(), None);
    let (status, body) = json_call(
        &pg_app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "root", "password": "correct-horse", "target": "admin" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let machine = pg_state.machines.get("hk").unwrap().unwrap();
    assert_eq!(machine.remark, "香港 'quoted'");
    assert_eq!(machine.traffic_limit_bytes, Some(1 << 40));
    assert_eq!(pg_state.nodes.list(None).unwrap()[0].id, node.id as i64);
    let routes_of = |id: i64| plan_endpoint_ids(&pg_state.subscriptions.require_plan(id).unwrap());
    assert!(routes_of(basic.id).is_empty());
    assert_eq!(routes_of(pro.id), vec![ep.id]);
    let copied_ep = pg_state.subscriptions.get_endpoint(ep.id).unwrap().unwrap();
    assert_eq!(copied_ep.rate_multiplier, 1.5);
    // New rows continue after the copied ids.
    let max = sub_features::create_plan(&pg_state, plan("max"))
        .await
        .unwrap();
    assert_eq!(max.id, pro.id + 1);

    // A second copy will not clobber a panel that is in use, unless asked to.
    let err = copy_sqlite_to_postgres(&sqlite, &pg, false).unwrap_err();
    assert!(err.contains("already holds panel data"), "{err}");
    copy_sqlite_to_postgres(&sqlite, &pg, true).expect("copy with replace");
    assert!(pg_state.subscriptions.get_plan(max.id).unwrap().is_none());
    assert_eq!(pg_state.subscriptions.list_plans(false).unwrap().len(), 2);

    // An empty or unrelated SQLite file is rejected before modifying anything.
    let empty_sqlite = Database::open_sqlite(":memory:").unwrap();
    let err = copy_sqlite_to_postgres(&empty_sqlite, &pg, true).unwrap_err();
    assert!(err.contains("no tables found"), "{err}");
    // Target was not truncated by the rejected copy.
    assert_eq!(pg_state.subscriptions.list_plans(false).unwrap().len(), 2);
}

#[tokio::test]
async fn site_settings_are_enforced_by_the_server() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let token = setup_first_admin(&app, "first-admin-pw").await;
    let uri = "/api/v1/system/site";

    // Until saved, the environment decides about registration.
    let (status, site) = authed_call(&app, "GET", uri, &token, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{site}");
    assert_eq!(
        site,
        json!({ "site_name": "Thorn", "sub_base": "", "session_days": 7, "login_lock": true, "register_open": true, "register_email_domains": [] })
    );
    let (_, member) = register_user(&app, "early-bird").await;
    let (status, _) = authed_call(&app, "PUT", uri, &member, site.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(json_call(&app, "GET", uri, Value::Null).await.0 == StatusCode::UNAUTHORIZED);

    let mut bad = site.clone();
    bad["sub_base"] = json!("javascript:alert(1)");
    let (status, _) = authed_call(&app, "PUT", uri, &token, bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut bad = site.clone();
    bad["session_days"] = json!(0);
    let (status, _) = authed_call(&app, "PUT", uri, &token, bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, site) = authed_call(
        &app,
        "PUT",
        uri,
        &token,
        json!({ "site_name": " My Net ", "sub_base": "https://sub.example.com/", "session_days": 1, "login_lock": true, "register_open": false }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{site}");
    assert_eq!(site["sub_base"], "https://sub.example.com");

    // The switch now wins over THORN_ALLOW_REGISTER.
    let (_, cfg) = json_call(&app, "GET", "/api/v1/auth/config", Value::Null).await;
    assert_eq!(cfg["allow_register"], false);
    assert_eq!(cfg["site_name"], "My Net");
    let (status, _) = json_call(
        &app,
        "POST",
        "/api/v1/auth/register",
        json!({ "username": "too-late", "password": "password123" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // New logins get the new length, and links the new address.
    let login = |password: &'static str| {
        json_call(
            &app,
            "POST",
            "/api/v1/auth/login",
            json!({ "username": "admin", "password": password, "target": "admin" }),
        )
    };
    let (status, session) = login("first-admin-pw").await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let left = state
        .db
        .query_one(
            "SELECT expires_at - created_at FROM user_sessions ORDER BY id DESC LIMIT 1",
            &[],
        )
        .unwrap()
        .unwrap()
        .get_i64(0)
        .unwrap();
    assert!((86_300..=86_400).contains(&left), "{left}");
    assert_eq!(session["user"]["sub_base"], "https://sub.example.com");

    // Failed logins lock only while the switch is on.
    for _ in 0..10 {
        assert_eq!(login("wrong").await.0, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(
        login("first-admin-pw").await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
    let mut open = site.clone();
    open["login_lock"] = json!(false);
    let (status, _) = authed_call(&app, "PUT", uri, &token, open).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(login("first-admin-pw").await.0, StatusCode::OK);
}

#[tokio::test]
async fn sign_up_can_be_limited_to_some_email_domains() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let token = setup_first_admin(&app, "first-admin-pw").await;
    let uri = "/api/v1/system/site";
    let (_, mut site) = authed_call(&app, "GET", uri, &token, Value::Null).await;

    site["register_email_domains"] = json!(["not a domain"]);
    let (status, _) = authed_call(&app, "PUT", uri, &token, site.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    site["register_email_domains"] = json!(["@Example.com", "example.org", "example.com"]);
    let (status, saved) = authed_call(&app, "PUT", uri, &token, site.clone()).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let allowed = json!(["example.com", "example.org"]);
    assert_eq!(saved["register_email_domains"], allowed);
    let (_, cfg) = json_call(&app, "GET", "/api/v1/auth/config", Value::Null).await;
    assert_eq!(cfg["register_email_domains"], allowed);

    for (name, email, wanted) in [
        ("none", "", StatusCode::BAD_REQUEST),
        ("other", "a@example.net", StatusCode::BAD_REQUEST),
        ("below", "a@mail.example.com", StatusCode::BAD_REQUEST),
        ("lookalike", "a@badexample.com", StatusCode::BAD_REQUEST),
        ("bare", "example.com", StatusCode::BAD_REQUEST),
        ("fine", " Fine@Example.COM ", StatusCode::CREATED),
    ] {
        let (status, body) = json_call(
            &app,
            "POST",
            "/api/v1/auth/register",
            json!({ "username": name, "password": "password123", "email": email }),
        )
        .await;
        assert_eq!(status, wanted, "{name}: {body}");
    }

    // Admins still create accounts as they like.
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/users",
        &token,
        json!({ "username": "made", "display_name": "Made", "password": "password123", "group_id": 1 }),
    )
    .await;
    assert!(status.is_success(), "{body}");
}

#[tokio::test]
async fn many_users_move_to_another_group_at_once() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let root = setup_first_admin(&app, "first-admin-pw").await;
    let group = |slug: &str| state.iam.get_group_by_slug(slug).unwrap().unwrap().id;
    let (admins, operators, members) = (
        group("administrators"),
        group("operators"),
        group("members"),
    );
    let (status, trial) = authed_call(
        &app,
        "POST",
        "/api/v1/groups",
        &root,
        json!({ "slug": "trial", "name": "Trial", "grants": [{ "code": "portal:read", "effect": "allow" }] }),
    )
    .await;
    assert!(status.is_success(), "{trial}");
    let trial = trial["id"].as_i64().unwrap();

    // More users than fit in one statement.
    let ids: Vec<i64> = (0..1100)
        .map(|n| {
            state
                .iam
                .create_user(&format!("user{n}"), "User", "", "x", members, true, "")
                .unwrap()
                .id
        })
        .collect();
    let in_group = |id: i64| {
        state
            .iam
            .count_users_by_group()
            .unwrap()
            .get(&id)
            .copied()
            .unwrap_or(0)
    };
    let move_to = async |token: &str, users: &[i64], group: i64| {
        authed_call(
            &app,
            "POST",
            "/api/v1/users/move",
            token,
            json!({ "user_ids": users, "group_id": group }),
        )
        .await
    };

    // Unknown users and repeated ids do not count.
    let mut wanted = ids[..1050].to_vec();
    wanted.extend([ids[0], 999_999]);
    let (status, body) = move_to(&root, &wanted, trial).await;
    assert_eq!(
        (status, &body["moved"]),
        (StatusCode::OK, &json!(1050)),
        "{body}"
    );
    assert_eq!((in_group(trial), in_group(members)), (1050, 50));
    // Those already there are left out of the count.
    let (_, body) = move_to(&root, &ids, trial).await;
    assert_eq!(body["moved"], 50, "{body}");

    let (status, _) = move_to(&root, &[], trial).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = move_to(&root, &ids, 999_999).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // One user who may not be moved stops the whole move: here the admin themselves.
    let me = state.iam.get_user_by_username("admin").unwrap().unwrap().id;
    let (status, body) = move_to(&root, &[ids[0], me], members).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(in_group(members), 0);

    // An operator is signed out once moved out of the admin console.
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/users",
        &root,
        json!({ "username": "olga", "display_name": "Olga", "password": "password123", "group_id": operators }),
    )
    .await;
    assert!(status.is_success(), "{body}");
    let olga = body["id"].as_i64().unwrap();
    let (status, session) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "olga", "password": "password123", "target": "admin" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let olga_token = session["token"].as_str().unwrap().to_string();
    // She may not promote anyone, nor touch the super administrators.
    for (users, group) in [(vec![ids[0]], admins), (vec![me], members)] {
        let (status, body) = move_to(&olga_token, &users, group).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    let (status, body) = move_to(&root, &[olga], members).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = authed_call(&app, "GET", "/api/v1/auth/me", &olga_token, Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Nobody is moved into a group that is switched off.
    let (status, body) = authed_call(
        &app,
        "PUT",
        &format!("/api/v1/groups/{operators}"),
        &root,
        json!({ "name": "Operators", "enabled": false }),
    )
    .await;
    assert!(status.is_success(), "{body}");
    let (status, body) = move_to(&root, &ids, operators).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

/// Limits come from the plan as it is now, unless an administrator set the user's own, which
/// then outlast plan changes, pauses, renewals and purchases.
#[tokio::test]
async fn users_can_have_limits_of_their_own() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn.clone(), false, true);
    let app = build_router(state.clone(), None);
    let root = setup_first_admin(&app, "first-admin-pw").await;
    let send = async |method: &str, uri: &str, body: Value| {
        let (status, body) = authed_call(&app, method, uri, &root, body).await;
        assert!(status.is_success(), "{method} {uri}: {status} {body}");
        body
    };
    let limits = "/api/v1/subscriptions/users/limits";

    state
        .machines
        .insert("m1", "M1", "token", "", None, None, None, None)
        .unwrap();
    let (node, _) = state
        .nodes
        .insert_and_bump_revision("m1", "N1", "n1", "trojan", "::", 443, true, "{}", "[]")
        .unwrap();
    let endpoint = send(
        "POST",
        "/api/v1/subscriptions/endpoints",
        json!({ "name": "Line", "mode": "direct", "node_id": node.id }),
    )
    .await;
    let plan_body = |speed: Value| {
        json!({
            "slug": "basic", "name": "Basic", "price_cents": 100, "currency": "CNY",
            "duration_days": 30, "speed_limit_bps": speed, "device_limit": 3,
            "endpoint_ids": [endpoint["id"]]
        })
    };
    let plan = send(
        "POST",
        "/api/v1/subscriptions/plans",
        plan_body(json!(1000)),
    )
    .await;
    let plan_uri = format!("/api/v1/subscriptions/plans/{}", plan["id"]);
    let (alice, alice_token) = register_user(&app, "alice").await;
    let (bob, _) = register_user(&app, "bob").await;
    let (carol, _) = register_user(&app, "carol").await;
    let grant = async |user: i64| {
        let body = json!({ "user_id": user, "plan_id": plan["id"] });
        send("POST", "/api/v1/subscriptions/users/grant", body).await
    };
    grant(alice).await;
    grant(bob).await;

    // (speed, devices) as the node gets them; null = no limit.
    let on_node = |user: i64| {
        let specs = desired_nodes(&state, "m1");
        let users = specs[0]["users"].as_array().unwrap().clone();
        let tag = format!("sub:{user}");
        let user = users
            .into_iter()
            .find(|u| u["name"] == tag || u["username"] == tag)
            .unwrap();
        (
            user["speed_limit_bps"].clone(),
            user["device_limit"].clone(),
        )
    };
    assert_eq!(on_node(alice), (json!(1000), json!(3)));

    // A plan change reaches everyone who follows the plan.
    let body = json!({ "user_ids": [alice, carol], "speed_limit_bps": 50 });
    assert_eq!(send("POST", limits, body).await["changed"], 1);
    send("PUT", &plan_uri, plan_body(json!(2000))).await;
    assert_eq!(on_node(alice), (json!(50), json!(3)));
    assert_eq!(on_node(bob), (json!(2000), json!(3)));

    // 0 lifts the plan's limit; the one left out stays.
    let body = json!({ "user_ids": [alice], "device_limit": 0 });
    send("POST", limits, body).await;
    assert_eq!(on_node(alice), (json!(50), Value::Null));
    let list = send("GET", "/api/v1/subscriptions/users", Value::Null).await;
    let of = |user: i64| {
        let list = list.as_array().unwrap();
        list.iter().find(|s| s["user_id"] == user).unwrap().clone()
    };
    assert_eq!(of(alice)["speed_limit_bps"], 50);
    assert_eq!(of(alice)["device_limit"], Value::Null);
    assert_eq!(of(alice)["own_device_limit"], 0);
    assert_eq!(of(bob)["speed_limit_bps"], 2000);
    assert_eq!(of(bob)["own_speed_limit_bps"], Value::Null);

    // Pausing, renewing and buying again keep them.
    for status in ["suspended", "active"] {
        send(
            "PUT",
            &format!("/api/v1/subscriptions/users/{alice}"),
            json!({ "plan_id": plan["id"], "status": status, "reset_usage": false }),
        )
        .await;
    }
    grant(alice).await;
    assert_eq!(on_node(alice), (json!(50), Value::Null));
    let (status, order) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/orders",
        &alice_token,
        json!({ "plan_id": plan["id"], "payment_provider": "manual" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let confirm = format!(
        "/api/v1/subscriptions/orders/{}/confirm",
        order["order_no"].as_str().unwrap()
    );
    send("POST", &confirm, json!({})).await;
    assert_eq!(on_node(alice), (json!(50), Value::Null));

    // null follows the plan again.
    let body = json!({ "user_ids": [alice], "speed_limit_bps": null, "device_limit": null });
    send("POST", limits, body).await;
    assert_eq!(on_node(alice), (json!(2000), json!(3)));

    for bad in [
        json!({ "user_ids": [], "speed_limit_bps": 1 }),
        json!({ "user_ids": [alice], "speed_limit_bps": u64::MAX }),
    ] {
        let (status, _) = authed_call(&app, "POST", limits, &root, bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let body = json!({ "user_ids": [alice], "speed_limit_bps": 1 });
    let (status, _) = authed_call(&app, "POST", limits, &alice_token, body).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn many_users_are_switched_off_extended_reset_and_deleted_at_once() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn.clone(), false, true);
    let app = build_router(state.clone(), None);
    let root = setup_first_admin(&app, "first-admin-pw").await;
    let group = |slug: &str| state.iam.get_group_by_slug(slug).unwrap().unwrap().id;
    let (admins, operators) = (group("administrators"), group("operators"));
    let me = state.iam.get_user_by_username("admin").unwrap().unwrap().id;
    let post = async |token: &str, uri: &str, body: Value| {
        authed_call(&app, "POST", uri, token, body).await
    };
    let enabled = "/api/v1/users/enabled";
    let delete = "/api/v1/users/delete";
    let extend = "/api/v1/subscriptions/users/extend";
    let reset = "/api/v1/subscriptions/users/reset-traffic";

    let mut users = Vec::new();
    for name in ["alice", "bob", "carol", "dave"] {
        users.push(register_user(&app, name).await);
    }
    let [alice, bob, carol, dave] = [users[0].0, users[1].0, users[2].0, users[3].0];

    // Accounts: switching off signs out, and only real changes count.
    let (status, body) = post(
        &root,
        enabled,
        json!({ "user_ids": [alice, bob, bob, 999_999], "enabled": false }),
    )
    .await;
    assert_eq!(
        (status, &body["changed"]),
        (StatusCode::OK, &json!(2)),
        "{body}"
    );
    for (n, wanted) in [(0, StatusCode::UNAUTHORIZED), (2, StatusCode::OK)] {
        let (status, _) =
            authed_call(&app, "GET", "/api/v1/auth/me", &users[n].1, Value::Null).await;
        assert_eq!(status, wanted);
    }
    let everyone = json!({ "user_ids": [alice, bob, carol], "enabled": true });
    let (_, body) = post(&root, enabled, everyone).await;
    assert_eq!(body["changed"], 2, "{body}");

    // Subscriptions: one running, one expired, one endless; dave has none.
    let (status, plan) = post(
        &root,
        "/api/v1/subscriptions/plans",
        json!({
            "slug": "basic", "name": "Basic", "price_cents": 100, "currency": "CNY",
            "duration_days": 30, "traffic_limit_bytes": 1000
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{plan}");
    for (user, days) in [(alice, 10), (bob, 10), (carol, 0)] {
        let (status, body) = post(
            &root,
            "/api/v1/subscriptions/users/grant",
            json!({ "user_id": user, "plan_id": plan["id"], "duration_days": days }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let sub = |id: i64| {
        let sub = state.subscriptions.get_subscription_by_user(id).unwrap();
        sub.unwrap()
    };
    let now = chrono::Utc::now().timestamp();
    conn.execute(
        "UPDATE user_subscriptions SET expires_at = ?1, status = 'expired' WHERE user_id = ?2",
        &[(now - 86_400 * 9).into(), bob.into()],
    )
    .unwrap();
    let before = sub(alice).expires_at.unwrap();
    let chosen = [alice, alice, bob, carol, dave];
    let (status, body) = post(&root, extend, json!({ "user_ids": chosen, "days": 5 })).await;
    assert_eq!(
        (status, &body["extended"]),
        (StatusCode::OK, &json!(2)),
        "{body}"
    );
    assert_eq!(sub(alice).expires_at, Some(before + 5 * 86_400));
    // An expired one runs again, for the whole time from now.
    let bobs = sub(bob);
    assert_eq!(bobs.status, "active");
    assert!((0..60).contains(&(bobs.expires_at.unwrap() - now - 5 * 86_400)));
    assert_eq!(sub(carol).expires_at, None);
    for bad in [
        json!({ "user_ids": chosen, "days": 0 }),
        json!({ "user_ids": [], "days": 5 }),
    ] {
        let (status, _) = post(&root, extend, bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    state
        .subscriptions
        .record_user_usage(&[(alice, 600, 600), (carol, 1, 2)])
        .unwrap();
    assert_eq!(sub(alice).status, "quota_exceeded");
    let (status, body) = post(&root, reset, json!({ "user_ids": [alice, dave] })).await;
    assert_eq!(
        (status, &body["reset"]),
        (StatusCode::OK, &json!(1)),
        "{body}"
    );
    let alices = sub(alice);
    assert_eq!(
        (alices.status.as_str(), alices.used_up, alices.used_down),
        ("active", 0, 0)
    );
    assert_eq!(sub(carol).used_down, 2);

    // An operator who may not touch administrators changes nobody when one is among them.
    let mut staff = Vec::new();
    for (name, group) in [("olga", operators), ("boss", admins)] {
        let (status, body) = post(
            &root,
            "/api/v1/users",
            json!({ "username": name, "display_name": name, "password": "password123", "group_id": group }),
        )
        .await;
        assert!(status.is_success(), "{body}");
        staff.push(body["id"].as_i64().unwrap());
    }
    let (_, session) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "olga", "password": "password123", "target": "admin" }),
    )
    .await;
    let olga = session["token"].as_str().unwrap();
    for (uri, body) in [
        (
            enabled,
            json!({ "user_ids": [alice, staff[1]], "enabled": false }),
        ),
        (delete, json!({ "user_ids": [alice, staff[1]] })),
    ] {
        let (status, body) = post(olga, uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    assert!(state.iam.require_user(alice).unwrap().enabled);

    // Nobody can choose themselves.
    let (status, _) = post(&root, delete, json!({ "user_ids": [alice, me] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = post(
        &root,
        delete,
        json!({ "user_ids": [alice, bob, staff[1], 999_999] }),
    )
    .await;
    assert_eq!(
        (status, &body["deleted"]),
        (StatusCode::OK, &json!(3)),
        "{body}"
    );
    assert!(state.iam.get_user(alice).unwrap().is_none());
    assert!(state.iam.get_user(carol).unwrap().is_some());
    assert!(
        state
            .subscriptions
            .get_subscription_by_user(alice)
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn admins_cannot_hand_out_more_than_they_have() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let root = setup_first_admin(&app, "first-admin-pw").await;

    let allow = |codes: &[&str]| -> Value {
        codes
            .iter()
            .map(|c| json!({ "code": c, "effect": "allow" }))
            .collect()
    };
    let own = [
        "admin:read",
        "groups:read",
        "groups:create",
        "groups:update",
        "groups:delete",
        "users:create",
        "users:update",
        "users:delete",
        "machines:read",
    ];
    let new_group = |token: String, slug: &'static str, grants: Value, policies: Value| {
        let app = app.clone();
        async move {
            authed_call(
                &app,
                "POST",
                "/api/v1/groups",
                &token,
                json!({ "slug": slug, "name": slug, "grants": grants, "policies": policies }),
            )
            .await
        }
    };
    // The helper may do a lot, but `orders:read` is denied to it.
    let mut grants = allow(&own);
    grants
        .as_array_mut()
        .unwrap()
        .push(json!({ "code": "orders:read", "effect": "deny" }));
    let (status, helpers) = new_group(root.clone(), "helpers", grants, json!([])).await;
    assert_eq!(status, StatusCode::CREATED, "{helpers}");
    let (status, strong) = new_group(
        root.clone(),
        "strong",
        allow(&["admin:read", "system:update"]),
        json!([]),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{strong}");
    let (helpers, strong) = (helpers["id"].clone(), strong["id"].clone());

    let user = |name: &str, group: &Value| json!({ "username": name, "display_name": name, "password": "password123", "group_id": group });
    for (name, group) in [("helper", &helpers), ("strongman", &strong)] {
        let (status, body) =
            authed_call(&app, "POST", "/api/v1/users", &root, user(name, group)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (_, session) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "helper", "password": "password123", "target": "admin" }),
    )
    .await;
    let helper = session["token"].as_str().unwrap().to_string();

    let save = |id: &Value, grants: Value, policies: Value| {
        let (app, helper, uri) = (app.clone(), helper.clone(), format!("/api/v1/groups/{id}"));
        async move {
            authed_call(
                &app,
                "PUT",
                &uri,
                &helper,
                json!({ "name": "renamed", "enabled": true, "grants": grants, "policies": policies }),
            )
            .await
            .0
        }
    };
    let mut more = own.to_vec();
    more.push("system:update");
    let mut undenied = own.to_vec();
    undenied.push("orders:read");
    let everything = json!([{ "effect": "allow", "actions": ["*"], "resources": ["*"] }]);
    let from_one_ip = json!([{ "effect": "allow", "actions": ["system:*"], "resources": ["*"],
        "conditions": { "ip_prefixes": ["198.51.100.7"] } }]);
    let in_one_region = json!([{ "effect": "allow", "actions": ["nodes:update"], "resources": ["*"],
        "conditions": { "regions": ["HK"] } }]);

    // Its own group: no new permission, no lifted deny, no policy that reaches further.
    for (grants, policies) in [
        (allow(&more), json!([])),
        (allow(&undenied), json!([])),
        (allow(&own), everything.clone()),
        (allow(&own), from_one_ip),
        (allow(&own), in_one_region),
    ] {
        assert_eq!(
            save(&helpers, grants.clone(), policies.clone()).await,
            StatusCode::FORBIDDEN,
            "{grants} {policies}"
        );
    }
    // Nor the super administrators, a stronger group, or a new strong group.
    assert_eq!(
        save(&json!(1), allow(&own), everything).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        save(&strong, allow(&["admin:read"]), json!([])).await,
        StatusCode::FORBIDDEN
    );
    let (status, _) = new_group(helper.clone(), "mine", allow(&more), json!([])).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Nor an account in a stronger group: creating one, or taking one over.
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/users",
        &helper,
        user("puppet", &strong),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, users) = authed_call(&app, "GET", "/api/v1/users", &root, Value::Null).await;
    let strongman = users
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "strongman")
        .unwrap()["id"]
        .clone();
    let (status, _) = authed_call(
        &app,
        "PUT",
        &format!("/api/v1/users/{strongman}"),
        &helper,
        json!({ "display_name": "x", "group_id": helpers, "enabled": true, "password": "stolen-pass" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Within its own permissions everything still works.
    assert_eq!(save(&helpers, allow(&own), json!([])).await, StatusCode::OK);
    let (status, desk) = new_group(
        helper.clone(),
        "desk",
        allow(&["admin:read", "machines:read"]),
        json!([]),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{desk}");
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/users",
        &helper,
        user("clerk", &desk["id"]),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = new_group(
        helper.clone(),
        "customers",
        allow(&["portal:read", "profile:update"]),
        json!([]),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

type AgentWs =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn serve(state: &AppState) -> SocketAddr {
    let app = build_router(state.clone(), None);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    addr
}

/// Connects as `machine_id` (token = its id) and says hello from `ipv4`.
async fn agent_hello(addr: SocketAddr, machine_id: &str, ipv4: &str) -> AgentWs {
    let mut req = format!("ws://{addr}/api/v1/agent/ws")
        .into_client_request()
        .unwrap();
    let headers = req.headers_mut();
    headers.insert(
        "Authorization",
        format!("Bearer {machine_id}").parse().unwrap(),
    );
    headers.insert("X-Rose-Machine-Id", machine_id.parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let hello = json!({ "type": "hello", "machine_id": machine_id, "version": "1",
        "host_info": { "os": "linux", "arch": "x86_64", "ipv4": ipv4 } });
    ws.send(WsMsg::Text(hello.to_string().into()))
        .await
        .unwrap();
    ws
}

/// The next `sync_nodes` that satisfies `wanted`.
async fn sync_where(ws: &mut AgentWs, wanted: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let msg = ws.next().await.expect("open").expect("frame");
            let Ok(text) = msg.into_text() else { continue };
            let Ok(v) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if v["type"] == "sync_nodes" && wanted(&v) {
                return v;
            }
        }
    })
    .await
    .expect("expected sync_nodes never came")
}

async fn add_machine(state: &AppState, id: &str) {
    machine_features::create_machine(
        state,
        CreateMachineReq {
            machine_id: id.into(),
            name: id.into(),
            token: Some(id.into()),
            remark: String::new(),
            region: None,
            public_host: None,
            traffic_limit_bytes: None,
            expires_at: None,
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_silent_agent_is_taken_offline() {
    use std::time::Duration;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let mut state = AppState::with_options(conn, false, true);
    state.agent_idle_timeout = Duration::from_millis(1500);
    add_machine(&state, "quiet").await;
    add_machine(&state, "lively").await;
    let addr = serve(&state).await;

    // Neither socket is ever closed by the agent side; only one keeps pinging.
    let _quiet = agent_hello(addr, "quiet", "203.0.113.1").await;
    let mut lively = agent_hello(addr, "lively", "203.0.113.2").await;
    for _ in 0..8 {
        tokio::time::sleep(Duration::from_millis(400)).await;
        lively
            .send(WsMsg::Ping(Vec::new().into()))
            .await
            .expect("still connected");
    }
    assert!(!state.hub.is_online("quiet").await);
    assert!(state.hub.is_online("lively").await);
    let logs = state.logs.list(Some("quiet"), 10).unwrap();
    assert!(
        logs.iter()
            .any(|l| l.event_type == "disconnected" && l.detail.contains("silent")),
        "{logs:?}"
    );
}

#[tokio::test]
async fn forward_routes_follow_machines_to_new_addresses() {
    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn.clone(), false, true);
    add_machine(&state, "entry").await;
    add_machine(&state, "land").await;
    let addr = serve(&state).await;

    let mut entry = agent_hello(addr, "entry", "203.0.113.10").await;
    let land = agent_hello(addr, "land", "203.0.113.1").await;
    sync_where(&mut entry, |_| true).await;
    while state.machines.require("land").unwrap().ipv4.is_none() {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let node = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "land".into(),
            name: "exit".into(),
            tag: Some("exit".into()),
            protocol: "trojan".into(),
            listen: "0.0.0.0".into(),
            port: 443,
            enabled: true,
            config: json!({ "tls": { "cert_path": "/c.pem", "key_path": "/k.pem" } }),
            users: vec![],
        },
    )
    .await
    .unwrap()
    .node;
    let req = serde_json::from_value(json!({
        "name": "route", "mode": "forward", "node_id": node.id, "relay_machine_id": "entry"
    }))
    .unwrap();
    thorn_web::modules::subscriptions::features::create_endpoint(&state, req)
        .await
        .unwrap();
    sync_where(&mut entry, |v| v["nodes"][0]["target"] == "203.0.113.1:443").await;

    // The landing comes back from another address: its relay is pointed there at once.
    drop(land);
    let mut land = agent_hello(addr, "land", "203.0.113.2").await;
    sync_where(&mut entry, |v| v["nodes"][0]["target"] == "203.0.113.2:443").await;

    // The entry moves: the landing must trust client addresses announced from there.
    let trusts = |v: &Value, ip: &str| {
        v["nodes"][0]["transport"]["trusted_proxies"]
            .as_array()
            .is_some_and(|l| l.iter().any(|x| x == ip))
    };
    sync_where(&mut land, |v| trusts(v, "203.0.113.10")).await;
    drop(entry);
    let _entry = agent_hello(addr, "entry", "203.0.113.20").await;
    sync_where(&mut land, |v| trusts(v, "203.0.113.20")).await;

    // A relay left behind by an older panel catches up when the landing next connects.
    conn.execute(
        "UPDATE nodes SET config_json = REPLACE(config_json, '203.0.113.2:', '203.0.113.99:') WHERE machine_id = 'entry'",
        &[],
    )
    .unwrap();
    assert!(
        state.nodes.list(Some("entry")).unwrap()[0]
            .config_json
            .contains(".99:443")
    );
    drop(land);
    let _land = agent_hello(addr, "land", "203.0.113.2").await;
    let target = || {
        state
            .nodes
            .list(Some("entry"))
            .unwrap()
            .remove(0)
            .config_json
    };
    for _ in 0..250 {
        if target().contains("203.0.113.2:443") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(target().contains("203.0.113.2:443"), "{}", target());
}

#[tokio::test]
async fn a_metrics_batch_counts_traffic_and_usage_together_or_not_at_all() {
    use thorn_web::shared::rose_protocol::{NodeMetricsDelta, SystemStats};

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn.clone(), false, true);
    let app = build_router(state.clone(), None);
    let token = setup_first_admin(&app, "first-admin-pw").await;
    let (uid, _) = register_user(&app, "payer").await;
    add_machine(&state, "m").await;
    let (status, plan) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/plans",
        &token,
        json!({ "slug": "p", "name": "P", "traffic_limit_bytes": 1000 }),
    )
    .await;
    assert!(status.is_success(), "{plan}");
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/users/grant",
        &token,
        json!({ "user_id": uid, "plan_id": plan["id"] }),
    )
    .await;
    assert!(status.is_success(), "{body}");

    let report = |batch: u64| {
        let node = NodeMetricsDelta {
            node_id: 4242,
            total_up: 300,
            total_down: 300,
            ..Default::default()
        };
        state.machines.record_metrics_batch(
            "m",
            "boot",
            batch,
            0,
            &SystemStats::default(),
            &[node],
            &[(uid, 300, 300)],
            "[]",
        )
    };
    let counted = || {
        let m = state.machines.require("m").unwrap();
        let s = state.subscriptions.list_subscriptions().unwrap().remove(0);
        (m.archived_up, s.used_up, s.status)
    };

    // Usage cannot be stored: nothing of the batch may stick, or the resend is dropped.
    conn.exec_batch("ALTER TABLE user_subscriptions RENAME TO away")
        .unwrap();
    assert!(report(1).is_err());
    conn.exec_batch("ALTER TABLE away RENAME TO user_subscriptions")
        .unwrap();
    assert_eq!(counted(), (0, 0, "active".to_string()));

    let outcome = report(1).unwrap();
    assert!(outcome.applied && outcome.evict.is_empty());
    assert_eq!(counted(), (300, 300, "active".to_string()));
    let replay = report(1).unwrap();
    assert!(!replay.applied && replay.evict.is_empty());
    assert_eq!(counted(), (300, 300, "active".to_string()));
    assert_eq!(report(2).unwrap().evict, [uid]);
    assert_eq!(counted(), (600, 600, "quota_exceeded".to_string()));
}

/// Every message until the panel has been quiet for a moment.
async fn drain(ws: &mut AgentWs) -> Vec<Value> {
    let mut out = vec![];
    while let Ok(Some(Ok(msg))) =
        tokio::time::timeout(std::time::Duration::from_millis(1500), ws.next()).await
    {
        if let WsMsg::Text(text) = msg {
            out.push(serde_json::from_str(&text).unwrap());
        }
    }
    out
}

#[tokio::test]
async fn changes_reach_agents_together_and_only_where_something_changed() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let root = setup_first_admin(&app, "first-admin-pw").await;
    let (uid, member) = register_user(&app, "member").await;
    add_machine(&state, "big").await;
    add_machine(&state, "other").await;

    // More nodes than the 64 messages that used to fit into an agent's queue.
    let mut nodes = vec![];
    for i in 0..71 {
        let machine_id = if i == 70 { "other" } else { "big" };
        let req = CreateNodeReq {
            machine_id: machine_id.into(),
            name: format!("n{i}"),
            tag: Some(format!("n{i}")),
            protocol: "trojan".into(),
            listen: "0.0.0.0".into(),
            port: 10_000 + i,
            enabled: true,
            config: json!({ "tls": { "cert_path": "/c.pem", "key_path": "/k.pem" } }),
            users: vec![],
        };
        nodes.push(node_features::create_node(&state, req).await.unwrap().node);
    }
    let mut routes = vec![];
    for node in &nodes[..70] {
        let req = serde_json::from_value(
            json!({ "name": node.name, "mode": "direct", "node_id": node.id }),
        )
        .unwrap();
        let route = thorn_web::modules::subscriptions::features::create_endpoint(&state, req);
        routes.push(route.await.unwrap().id);
    }
    let (status, plan) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/plans",
        &root,
        json!({ "slug": "p", "name": "P", "endpoint_ids": routes }),
    )
    .await;
    assert!(status.is_success(), "{plan}");

    let addr = serve(&state).await;
    let mut big = agent_hello(addr, "big", "203.0.113.1").await;
    let mut other = agent_hello(addr, "other", "203.0.113.2").await;
    for ws in [&mut big, &mut other] {
        let first = drain(ws).await;
        assert_eq!(first.len(), 1, "one full state on connect: {first:?}");
        assert_eq!(first[0]["type"], "sync_nodes");
    }

    // A new subscriber: one user list per node of the plan, nothing for the other machine.
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/users/grant",
        &root,
        json!({ "user_id": uid, "plan_id": plan["id"] }),
    )
    .await;
    assert!(status.is_success(), "{body}");
    let lists = drain(&mut big).await;
    assert_eq!(lists.len(), 70);
    assert!(
        lists
            .iter()
            .all(|m| m["type"] == "update_users" && m["users"].as_array().unwrap().len() == 1)
    );
    assert!(drain(&mut other).await.is_empty());

    // That user rotating credentials as fast as they can costs no machine its connection.
    let uri = "/api/v1/portal/subscription/reset-token?rotate_credentials=true";
    let mut refused = 0;
    for _ in 0..40 {
        let (status, _) = authed_call(&app, "POST", uri, &member, Value::Null).await;
        refused += usize::from(status == StatusCode::TOO_MANY_REQUESTS);
    }
    assert_eq!(refused, 30);
    let lists = drain(&mut big).await;
    assert!((70..=3 * 70).contains(&lists.len()), "{}", lists.len());
    let password = state
        .subscriptions
        .get_subscription_by_user(uid)
        .unwrap()
        .unwrap()
        .proxy_password;
    assert_eq!(lists.last().unwrap()["users"][0]["password"], *password);
    assert!(state.hub.is_online("big").await);

    // Saving without a change sends nothing; asking for a sync always does.
    state.sync.changed("nothing really");
    assert!(drain(&mut big).await.is_empty());
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/machines/big/sync",
        &root,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["pushed"], true);
    let full = drain(&mut big).await;
    assert_eq!(full.len(), 1);
    assert_eq!(full[0]["nodes"].as_array().unwrap().len(), 70);

    // Edits in quick succession arrive as one state, with the newest revision.
    for node in &nodes[..5] {
        node_features::toggle_node(&state, node.id, Some(false))
            .await
            .unwrap();
    }
    let full = drain(&mut big).await;
    assert_eq!(full.len(), 1, "{full:?}");
    assert_eq!(full[0]["nodes"].as_array().unwrap().len(), 65);
    let machine = state.machines.require("big").unwrap();
    assert_eq!(full[0]["revision"], machine.desired_revision);
    assert!(drain(&mut other).await.is_empty());
}

#[tokio::test]
async fn only_admins_who_may_edit_a_machine_see_its_token() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    add_machine(&state, "hk-1").await;
    let app = build_router(state.clone(), None);
    let root = setup_first_admin(&app, "first-admin-pw").await;

    let (status, group) = authed_call(
        &app,
        "POST",
        "/api/v1/groups",
        &root,
        json!({ "slug": "viewers", "name": "viewers", "grants": [
            { "code": "admin:read", "effect": "allow" },
            { "code": "machines:read", "effect": "allow" }
        ], "policies": [] }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{group}");
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/users",
        &root,
        json!({ "username": "viewer", "display_name": "viewer", "password": "password123",
                "group_id": group["id"] }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (_, session) = json_call(
        &app,
        "POST",
        "/api/v1/auth/login",
        json!({ "username": "viewer", "password": "password123", "target": "admin" }),
    )
    .await;
    let viewer = session["token"].as_str().unwrap().to_string();

    // Whoever has the token can connect as the machine: a reader does not get it.
    for (token, expected) in [(&viewer, Value::Null), (&root, json!("hk-1"))] {
        let (status, list) = authed_call(&app, "GET", "/api/v1/machines", token, json!(null)).await;
        assert_eq!(status, StatusCode::OK, "{list}");
        assert_eq!(list[0]["machine_id"], "hk-1");
        assert_eq!(list[0]["token"], expected);
        let (status, one) =
            authed_call(&app, "GET", "/api/v1/machines/hk-1", token, json!(null)).await;
        assert_eq!(status, StatusCode::OK, "{one}");
        assert_eq!(one["token"], expected);
    }
}

#[tokio::test]
async fn the_home_page_lists_only_plans_on_sale() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    for (slug, visible, enabled, order) in [
        ("second", true, true, 2),
        ("hidden", false, true, 0),
        ("off", true, false, 0),
        ("first", true, true, 1),
    ] {
        let (status, plan) = authed_call(
            &app,
            "POST",
            "/api/v1/subscriptions/plans",
            &admin,
            json!({
                "slug": slug, "name": slug, "description": "", "price_cents": 1500,
                "currency": "CNY", "duration_days": 30, "endpoint_ids": [],
                "visible": visible, "enabled": enabled, "sort_order": order
            }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{plan}");
    }
    let (status, plans) = json_call(&app, "GET", "/api/v1/public/plans", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{plans}");
    let plans = plans.as_array().unwrap();
    let names: Vec<&str> = plans.iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["first", "second"]);
    assert_eq!(plans[0]["price_cents"], 1500);
    assert!(plans[0].get("endpoint_ids").is_none() && plans[0].get("slug").is_none());
}

#[tokio::test]
async fn the_home_page_lists_the_exit_regions_of_lines_on_sale() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;

    // One node per machine; every line exits from its last hop.
    let mut nodes = std::collections::HashMap::new();
    for (id, region) in [
        ("us", Some("US")),
        ("jp", Some("JP")),
        ("hk", Some("HK")),
        ("tw", Some("TW")),
        ("nowhere", None),
    ] {
        let (status, m) = authed_call(
            &app,
            "POST",
            "/api/v1/machines",
            &admin,
            json!({ "machine_id": id, "name": id, "region": region }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{m}");
        let (status, n) = authed_call(
            &app,
            "POST",
            "/api/v1/nodes",
            &admin,
            json!({
                "machine_id": id, "name": id, "protocol": "socks", "listen": "::",
                "port": 1080, "enabled": true, "config": {}, "users": []
            }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{n}");
        nodes.insert(id, n["node"]["id"].as_i64().unwrap());
    }
    let mut lines = Vec::new();
    for (name, hops, enabled) in [
        ("us", vec!["us"], true),
        ("jp-1", vec!["jp"], true),
        ("jp via hk", vec!["hk", "jp"], true),
        ("off", vec!["tw"], false),
        ("nowhere", vec!["nowhere"], true),
        ("private", vec!["hk"], true),
    ] {
        let hops: Vec<i64> = hops.iter().map(|h| nodes[h]).collect();
        let mode = if hops.len() > 1 { "chain" } else { "direct" };
        let (status, ep) = authed_call(
            &app,
            "POST",
            "/api/v1/subscriptions/endpoints",
            &admin,
            json!({ "name": name, "mode": mode, "chain_node_ids": hops, "enabled": enabled }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{ep}");
        lines.push(ep["id"].as_i64().unwrap());
    }
    let private = lines.pop().unwrap();
    for (slug, ids, visible) in [("shop", lines, true), ("friends", vec![private], false)] {
        let (status, plan) = authed_call(
            &app,
            "POST",
            "/api/v1/subscriptions/plans",
            &admin,
            json!({
                "slug": slug, "name": slug, "description": "", "price_cents": 1500,
                "currency": "CNY", "duration_days": 30, "endpoint_ids": ids,
                "visible": visible, "enabled": true, "sort_order": 0
            }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{plan}");
    }

    let (status, regions) = json_call(&app, "GET", "/api/v1/public/regions", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{regions}");
    assert_eq!(
        regions,
        json!([{ "code": "JP", "line_count": 2 }, { "code": "US", "line_count": 1 }])
    );
}

#[tokio::test]
async fn node_tags_are_generated_and_kept() {
    use thorn_web::modules::nodes::contracts::UpdateNodeReq;

    let conn = test_db();
    run_migrations(&conn).unwrap();
    let state = AppState::with_options(conn, false, true);
    for id in ["tag-a", "tag-b"] {
        machine_features::create_machine(
            &state,
            CreateMachineReq {
                machine_id: id.into(),
                name: id.into(),
                token: None,
                remark: String::new(),
                region: None,
                public_host: None,
                traffic_limit_bytes: None,
                expires_at: None,
            },
        )
        .await
        .unwrap();
    }
    let create = |machine: &str| CreateNodeReq {
        machine_id: machine.into(),
        name: "Socks".into(),
        tag: None,
        protocol: "socks".into(),
        listen: "0.0.0.0".into(),
        port: 1080,
        enabled: true,
        config: json!({}),
        users: vec![],
    };

    let first = node_features::create_node(&state, create("tag-a"))
        .await
        .unwrap()
        .node;
    assert_eq!(first.tag, "socks-1080");

    // Moving to another port without sending a tag keeps the old one.
    let moved: UpdateNodeReq = serde_json::from_value(json!({
        "name": "Socks", "protocol": "socks", "port": 1081, "enabled": true
    }))
    .unwrap();
    let moved = node_features::update_node(&state, first.id, moved)
        .await
        .unwrap()
        .node;
    assert_eq!((moved.tag.as_str(), moved.port), ("socks-1080", 1081));

    // Its old port is free again, but its tag is not.
    let second = node_features::create_node(&state, create("tag-a"))
        .await
        .unwrap()
        .node;
    assert_eq!(second.tag, "socks-1080-2");

    let other_machine = node_features::create_node(&state, create("tag-b"))
        .await
        .unwrap()
        .node;
    assert_eq!(other_machine.tag, "socks-1080");
}

#[tokio::test]
async fn plans_sell_by_the_month_and_reset_traffic_on_schedule() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn.clone(), false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    let plan = |slug: &str, days: i64, billing: Value| {
        json!({
            "slug": slug, "name": slug, "price_cents": 1000, "currency": "CNY",
            "duration_days": days, "traffic_limit_bytes": 1000, "billing": billing
        })
    };
    let plans = "/api/v1/subscriptions/plans";
    let (status, monthly) = authed_call(&app, "POST", plans, &admin, plan("monthly", 30, json!({
        "mode": "monthly", "month_options": [12, 1, 6], "custom_months": true,
        "discounts": [{ "months": 12, "percent_off": 20 }, { "months": 6, "percent_off": 10 }],
        "reset": { "kind": "month_day", "value": 1 }
    }))).await;
    assert_eq!(status, StatusCode::CREATED, "{monthly}");
    assert_eq!(monthly["billing"]["month_options"], json!([1, 6, 12]));
    let (_, package) =
        authed_call(&app, "POST", plans, &admin, plan("package", 0, json!({}))).await;
    assert_eq!(package["billing"]["mode"], "fixed");
    assert_eq!(package["billing"]["reset"]["kind"], "none");
    let bad = plan("bad", 30, json!({ "mode": "monthly", "month_options": [] }));
    let (status, _) = authed_call(&app, "POST", plans, &admin, bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_, card) = authed_call(
        &app,
        "POST",
        "/api/v1/gifts",
        &admin,
        common::shared_discount(
            json!({ "code": "HALF", "unit": "percent", "value": 50, "stackable": true }),
        ),
    )
    .await;
    assert_eq!(card["gift"]["code"], "HALF");
    assert_eq!(card["gift"]["effect"]["stackable"], true);
    let (_, plain) = authed_call(
        &app,
        "POST",
        "/api/v1/gifts",
        &admin,
        common::shared_discount(json!({ "code": "PLAIN", "unit": "percent", "value": 50 })),
    )
    .await;
    assert_eq!(plain["gift"]["effect"]["stackable"], false);

    let (alice_id, alice) = register_user(&app, "alice").await;
    let order =
        async |body: Value| authed_call(&app, "POST", "/api/v1/portal/orders", &alice, body).await;
    let pay = async |no: &Value| {
        let path = format!(
            "/api/v1/subscriptions/orders/{}/confirm",
            no.as_str().unwrap()
        );
        let (status, body) = authed_call(&app, "POST", &path, &admin, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    };
    let sub = || {
        state
            .subscriptions
            .get_subscription_by_user(alice_id)
            .unwrap()
            .unwrap()
    };

    // A card that does not stack works only on a term without a discount of its own.
    for (months, blocked, amount) in [(5, false, 2500), (6, true, 5400)] {
        let (status, quote) = authed_call(
            &app,
            "POST",
            "/api/v1/portal/gifts/quote",
            &alice,
            json!({ "code": "plain", "plan_id": monthly["id"], "months": months }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{quote}");
        assert_eq!(quote["blocked_by_term"], blocked, "{quote}");
        assert_eq!(quote["amount_cents"], amount, "{quote}");
    }
    let (status, _) = order(json!({
        "plan_id": monthly["id"], "months": 6, "coupon_code": "PLAIN"
    }))
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Months a card covers: the first one free, or an amount off every month.
    for (body, months, amount, only) in [
        (
            json!({ "code": "FREE1", "unit": "percent", "value": 100, "max_months": 1 }),
            5,
            4000,
            json!(1),
        ),
        (
            json!({ "code": "EACH", "unit": "amount", "value": 300, "per_month": true }),
            5,
            3500,
            Value::Null,
        ),
        (
            json!({ "code": "ONCE", "unit": "amount", "value": 300, "max_months": 1 }),
            5,
            4700,
            Value::Null,
        ),
        (
            json!({ "code": "FREE12", "unit": "percent", "value": 100, "max_months": 12 }),
            12,
            0,
            Value::Null,
        ),
    ] {
        let cards = "/api/v1/gifts";
        let (status, saved) = authed_call(
            &app,
            "POST",
            cards,
            &admin,
            common::shared_discount(body.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{saved}");
        let ask = json!({ "code": body["code"], "plan_id": monthly["id"], "months": months });
        let (_, quote) = authed_call(&app, "POST", "/api/v1/portal/gifts/quote", &alice, ask).await;
        assert_eq!(quote["amount_cents"], amount, "{quote}");
        assert_eq!(quote["only_months"], only, "{quote}");
    }

    // 8 months reach the 6-month discount; a stackable card comes off the discounted price.
    let (status, _) = order(json!({ "plan_id": monthly["id"] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "the months are required");
    let (_, quote) = authed_call(
        &app,
        "POST",
        "/api/v1/portal/gifts/quote",
        &alice,
        json!({ "code": "half", "plan_id": monthly["id"], "months": 8 }),
    )
    .await;
    assert_eq!(quote["original_cents"], 7200, "{quote}");
    assert_eq!(quote["amount_cents"], 3600);
    let (status, bought) = order(json!({
        "plan_id": monthly["id"], "months": 8, "coupon_code": "HALF"
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    assert_eq!(bought["amount_cents"], 3600);
    assert_eq!(bought["months"], 8);
    pay(&bought["order_no"]).await;
    let now = chrono::Utc::now().timestamp();
    let first = sub();
    let days = (first.expires_at.unwrap() - now) / 86_400;
    assert!((240..=246).contains(&days), "8 months are {days} days");
    assert_eq!(first.traffic_limit_bytes, Some(1000));
    let reset_at = first.next_reset_at.unwrap();
    assert!(reset_at > now && reset_at <= now + 31 * 86_400);

    // Renewing adds time and leaves the usage and the schedule alone.
    state
        .subscriptions
        .record_user_usage(&[(alice_id, 300, 100)])
        .unwrap();
    let (_, renewal) = order(json!({ "plan_id": monthly["id"], "months": 1 })).await;
    pay(&renewal["order_no"]).await;
    let renewed = sub();
    assert!(renewed.expires_at > first.expires_at);
    assert_eq!(renewed.used_up + renewed.used_down, 400);
    assert_eq!(renewed.next_reset_at, Some(reset_at));

    // Out of traffic, then the reset turns it back on; it is not due twice.
    state
        .subscriptions
        .record_user_usage(&[(alice_id, 700, 0)])
        .unwrap();
    assert_eq!(sub().status, "quota_exceeded");
    assert_eq!(state.subscriptions.reset_due_traffic().unwrap(), 0);
    let make_due = |status: &str| {
        conn.execute(
            "UPDATE user_subscriptions SET next_reset_at = ?1, status = ?2 WHERE user_id = ?3",
            &[
                SqlValue::from(now - 60),
                SqlValue::from(status),
                SqlValue::from(alice_id),
            ],
        )
        .unwrap();
    };
    make_due("suspended");
    assert_eq!(state.subscriptions.reset_due_traffic().unwrap(), 0);
    make_due("quota_exceeded");
    assert_eq!(state.subscriptions.reset_due_traffic().unwrap(), 1);
    let fresh = sub();
    assert_eq!(
        (fresh.used_up + fresh.used_down, fresh.status.as_str()),
        (0, "active")
    );
    assert_eq!(fresh.next_reset_at, Some(reset_at));
    assert_eq!(state.subscriptions.reset_due_traffic().unwrap(), 0);

    // A package without an end: buying it again adds its traffic to what is left.
    let (_, first_package) = order(json!({ "plan_id": package["id"] })).await;
    pay(&first_package["order_no"]).await;
    let s = sub();
    assert_eq!((s.expires_at, s.next_reset_at), (None, None));
    state
        .subscriptions
        .record_user_usage(&[(alice_id, 300, 0)])
        .unwrap();
    let (_, again) = order(json!({ "plan_id": package["id"] })).await;
    assert_eq!(again["months"], 0);
    pay(&again["order_no"]).await;
    assert_eq!(sub().traffic_limit_bytes, Some(1700));

    // Once the plan is sold by the month, an endless subscription has nothing to renew.
    let path = format!("{plans}/{}", package["id"]);
    let by_month = json!({ "mode": "monthly", "month_options": [1] });
    let (status, _) = authed_call(&app, "PUT", &path, &admin, plan("package", 0, by_month)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = order(json!({ "plan_id": package["id"], "months": 1 })).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn subscriptions_list_routes_in_the_order_admins_set() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    let (buyer, buyer_token) = register_user(&app, "buyer").await;

    let (status, m) = authed_call(
        &app,
        "POST",
        "/api/v1/machines",
        &admin,
        json!({ "machine_id": "m", "name": "m" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{m}");
    let (status, node) = authed_call(
        &app,
        "POST",
        "/api/v1/nodes",
        &admin,
        json!({
            "machine_id": "m", "name": "n", "protocol": "socks", "listen": "::",
            "port": 1080, "enabled": true, "config": {}, "users": []
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{node}");
    let line = |name: &str| {
        json!({
            "name": name, "mode": "direct", "chain_node_ids": [node["node"]["id"]],
            "host_override": "203.0.113.1"
        })
    };
    const LINES: &str = "/api/v1/subscriptions/endpoints";
    const ORDER: &str = "/api/v1/subscriptions/endpoints/order";
    let mut ids = Vec::new();
    for name in ["line-a", "line-b", "line-c"] {
        let (status, ep) = authed_call(&app, "POST", LINES, &admin, line(name)).await;
        assert_eq!(status, StatusCode::CREATED, "{ep}");
        ids.push(ep["id"].as_i64().unwrap());
    }
    let (a, b, c) = (ids[0], ids[1], ids[2]);

    // Ticked in yet another order, which must not matter.
    let (status, plan) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/plans",
        &admin,
        json!({
            "slug": "p", "name": "p", "price_cents": 100, "currency": "CNY", "duration_days": 30,
            "endpoint_ids": [b, a, c], "visible": true, "enabled": true
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{plan}");
    let (status, sub) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/users/grant",
        &admin,
        json!({ "user_id": buyer, "plan_id": plan["id"] }),
    )
    .await;
    assert!(status.is_success(), "{sub}");

    // What the admin list, the user's page and every client's profile show.
    let shown = async || {
        let names = |list: &Value| -> Vec<String> {
            let list = list.as_array().unwrap();
            let name = |e: &Value| e["name"].as_str().unwrap().to_string();
            list.iter().map(name).collect()
        };
        let (_, list) = authed_call(&app, "GET", LINES, &admin, Value::Null).await;
        let listed = names(&list);
        let uri = "/api/v1/portal/subscription";
        let (_, portal) = authed_call(&app, "GET", uri, &buyer_token, Value::Null).await;
        assert_eq!(names(&portal["endpoints"]), listed);
        for target in [
            "mihomo",
            "mihomo&mode=provider",
            "singbox",
            "singbox&mode=provider",
            "surge",
            "surge&mode=provider",
            "shadowrocket&raw=1",
            "uri&raw=1",
        ] {
            let uri = format!("/api/v1/subscriptions/users/{buyer}/preview?target={target}");
            let (status, preview) = authed_call(&app, "GET", &uri, &admin, Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{preview}");
            let text = preview.to_string();
            let mut profile = listed.clone();
            profile.sort_by_key(|n| text.find(n.as_str()).expect("line is in the profile"));
            assert_eq!(profile, listed, "{target}");
        }
        listed
    };
    // New lines go last.
    assert_eq!(shown().await, ["line-a", "line-b", "line-c"]);

    let order = |ids: &[i64]| json!({ "ids": ids });
    let (status, list) = authed_call(&app, "PUT", ORDER, &admin, order(&[c, a, b])).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(shown().await, ["line-c", "line-a", "line-b"]);

    // Editing a line leaves it where it is.
    let uri = format!("{LINES}/{c}");
    let (status, ep) = authed_call(&app, "PUT", &uri, &admin, line("line-c2")).await;
    assert_eq!(status, StatusCode::OK, "{ep}");
    assert_eq!(shown().await, ["line-c2", "line-a", "line-b"]);

    // A list that misses, repeats or invents a line is out of date.
    for stale in [vec![c, a], vec![c, a, a], vec![c, a, b, 999]] {
        let (status, _) = authed_call(&app, "PUT", ORDER, &admin, order(&stale)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{stale:?}");
    }
    let (status, _) = authed_call(&app, "PUT", ORDER, &buyer_token, order(&[a, b, c])).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(shown().await, ["line-c2", "line-a", "line-b"]);
}

#[tokio::test]
async fn gift_card_codes_cannot_be_found_by_trying_them_out() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    let (_, plan) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/plans",
        &admin,
        json!({
            "slug": "pro", "name": "pro", "description": "", "price_cents": 9900,
            "currency": "CNY", "duration_days": 30, "endpoint_ids": [],
            "visible": true, "enabled": true, "sort_order": 0
        }),
    )
    .await;
    let (status, _) = authed_call(
        &app,
        "POST",
        "/api/v1/gifts",
        &admin,
        common::shared_discount(
            json!({ "code": "REAL", "unit": "percent", "value": 20, "plan_ids": [] }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, alice) = register_user(&app, "alice").await;
    let (_, bob) = register_user(&app, "bob").await;
    let attempt = |token: String, uri: &'static str, code: String| {
        let (app, plan_id) = (app.clone(), plan["id"].clone());
        async move {
            let field = if uri.ends_with("orders") {
                "coupon_code"
            } else {
                "code"
            };
            let mut body = json!({ "plan_id": plan_id, "payment_provider": "manual" });
            body[field] = json!(code);
            authed_call(&app, "POST", uri, &token, body).await.0
        }
    };
    const QUOTE: &str = "/api/v1/portal/gifts/quote";
    const ORDER: &str = "/api/v1/portal/orders";

    // Wrong codes count together wherever they are tried; right ones clear nothing.
    for i in 0..10 {
        assert_eq!(
            attempt(alice.clone(), QUOTE, "REAL".into()).await,
            StatusCode::OK
        );
        let uri = if i % 2 == 0 { QUOTE } else { ORDER };
        assert_eq!(
            attempt(alice.clone(), uri, format!("GUESS{i}")).await,
            StatusCode::BAD_REQUEST
        );
    }
    for uri in [QUOTE, ORDER] {
        assert_eq!(
            attempt(alice.clone(), uri, "REAL".into()).await,
            StatusCode::TOO_MANY_REQUESTS
        );
    }
    assert_eq!(attempt(bob, QUOTE, "REAL".into()).await, StatusCode::OK);
}

#[tokio::test]
async fn a_machine_only_counts_traffic_of_its_own_nodes() {
    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    let (user, _) = register_user(&app, "buyer").await;
    let mut nodes = Vec::new();
    for machine in ["serving", "other"] {
        add_machine(&state, machine).await;
        let node = node_features::create_node(
            &state,
            CreateNodeReq {
                machine_id: machine.into(),
                name: machine.into(),
                tag: None,
                protocol: "trojan".into(),
                listen: "0.0.0.0".into(),
                port: 443,
                enabled: true,
                config: json!({}),
                users: vec![],
            },
        );
        nodes.push(node.await.unwrap().node.id);
    }
    let post = async |path: &str, body: Value| {
        let uri = format!("/api/v1/subscriptions/{path}");
        let (status, body) = authed_call(&app, "POST", &uri, &admin, body).await;
        assert!(status.is_success(), "{body}");
        body
    };
    let line = post(
        "endpoints",
        json!({ "name": "line", "mode": "direct", "node_id": nodes[0], "enabled": true }),
    )
    .await;
    let plan = post(
        "plans",
        json!({ "slug": "p", "name": "P", "traffic_limit_bytes": 1000,
                "endpoint_ids": [line["id"]] }),
    )
    .await;
    post(
        "users/grant",
        json!({ "user_id": user, "plan_id": plan["id"] }),
    )
    .await;

    let addr = serve(&state).await;
    // Neither another machine's node, nor one that does not exist, nor an own one that the
    // user has no access to.
    let reports = [
        ("other", nodes[0], 0),
        ("other", 987_654, 0),
        ("other", nodes[1], 0),
        ("serving", nodes[0], 600),
    ];
    for (machine, node, used) in reports {
        let mut ws = agent_hello(addr, machine, "203.0.113.66").await;
        let report = json!({
            "type": "report_metrics", "batch_id": 1, "boot_id": format!("{machine}-{node}"),
            "current_revision": 0, "system": {},
            "nodes": [{ "node_id": node, "tag": "n", "status": "running",
                "total_up": 300, "total_down": 300,
                "users": [{ "user": format!("sub:{user}"), "up": 300, "down": 300 }] }]
        });
        ws.send(WsMsg::Text(report.to_string().into()))
            .await
            .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let msg = ws.next().await.expect("open").expect("frame");
                if msg.into_text().is_ok_and(|t| t.contains("\"ack\"")) {
                    break;
                }
            }
        })
        .await
        .expect("the report is acknowledged");
        let sub = state.subscriptions.list_subscriptions().unwrap().remove(0);
        assert_eq!(sub.used_up + sub.used_down, used, "{machine} {node}");
        assert_eq!(sub.status, "active");
    }
}

#[tokio::test]
async fn a_card_used_elsewhere_does_not_discount_a_cancelled_order() {
    use http::StatusCode;
    use std::collections::BTreeMap;
    use thorn_web::modules::payments::crypto::form_encode;
    use thorn_web::modules::payments::providers::epay;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let app = build_router(AppState::with_options(conn, false, true), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    let channel = json!({ "code": "alipay", "kind": "epay", "name": "a", "enabled": true,
        "config": { "api_url": "https://pay.example.com/", "pid": "1001", "key": "s3cret",
                    "pay_type": "alipay" } });
    let (status, body) = authed_call(
        &app,
        "PUT",
        "/api/v1/system/payments",
        &admin,
        json!({ "public_url": "https://panel.example.com/", "channels": [channel] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, plan) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/plans",
        &admin,
        json!({ "slug": "pro", "name": "Pro", "price_cents": 10_000, "currency": "CNY",
                "duration_days": 30 }),
    )
    .await;
    let mut cards = Vec::new();
    for code in ["ONCE", "GONE"] {
        let card = json!({ "code": code, "name": code, "unit": "percent", "value": 90,
                           "max_uses": 1 });
        let (status, card) = authed_call(
            &app,
            "POST",
            "/api/v1/gifts",
            &admin,
            common::shared_discount(card),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{card}");
        cards.push(card["gift"]["id"].clone());
    }
    let (_, user) = register_user(&app, "buyer").await;

    let order = async |code: &str, cancel: bool| {
        let req = json!({ "plan_id": plan["id"], "payment_provider": "alipay",
                          "coupon_code": code });
        let (status, order) = authed_call(&app, "POST", "/api/v1/portal/orders", &user, req).await;
        assert_eq!(status, StatusCode::CREATED, "{order}");
        assert_eq!(order["amount_cents"], 1000);
        let no = order["order_no"].as_str().unwrap().to_string();
        if cancel {
            let uri = format!("/api/v1/portal/orders/{no}/cancel");
            let (status, _) = authed_call(&app, "POST", &uri, &user, Value::Null).await;
            assert_eq!(status, StatusCode::OK);
        }
        no
    };
    let pay = async |no: &str| {
        let trade = format!("EP-{no}");
        let mut params: BTreeMap<String, String> = [
            ("pid", "1001"),
            ("trade_no", &trade),
            ("out_trade_no", no),
            ("type", "alipay"),
            ("name", "Pro"),
            ("money", "10.00"),
            ("trade_status", "TRADE_SUCCESS"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let sign = epay::sign(&params, "s3cret");
        params.insert("sign".into(), sign);
        params.insert("sign_type".into(), "MD5".into());
        let query = form_encode(&params.iter().collect::<Vec<_>>());
        let uri = format!("/api/v1/payments/webhook/alipay?{query}");
        let (status, reply) = raw_call(&app, "GET", &uri, "").await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        let (_, orders) =
            authed_call(&app, "GET", "/api/v1/portal/orders", &user, Value::Null).await;
        let orders = orders.as_array().unwrap();
        let paid = orders.iter().find(|o| o["order_no"] == *no).unwrap();
        paid["status"].as_str().unwrap().to_string()
    };
    let held = async || {
        let (_, balance) =
            authed_call(&app, "GET", "/api/v1/portal/balance", &user, Value::Null).await;
        balance["balances"][0]["cents"].as_i64().unwrap_or(0)
    };
    let expires = async || {
        let uri = "/api/v1/portal/subscription";
        let (_, sub) = authed_call(&app, "GET", uri, &user, Value::Null).await;
        sub["subscription"]["expires_at"].as_i64()
    };

    let first = order("ONCE", true).await;
    let second = order("ONCE", true).await;
    let third = order("ONCE", false).await;
    // The open order has the card now. The money for the others is not lost.
    assert_eq!(pay(&first).await, "refunded");
    assert_eq!((held().await, expires().await), (1000, None));
    assert_eq!(pay(&third).await, "paid");
    let end = expires().await;
    assert!(end.is_some());
    assert_eq!(pay(&second).await, "refunded");
    // Payment platforms report a payment more than once.
    assert_eq!(pay(&second).await, "refunded");
    assert_eq!((held().await, expires().await), (2000, end));

    // All of it came in.
    let (_, board) = authed_call(&app, "GET", "/api/v1/dashboard", &admin, Value::Null).await;
    assert!(board.to_string().contains(":3000"), "{board}");

    // Nobody can tell any more how often a deleted card was used.
    let late = order("GONE", true).await;
    let uri = format!("/api/v1/gifts/{}", cards[1]);
    let (status, body) = authed_call(&app, "DELETE", &uri, &admin, Value::Null).await;
    assert!(status.is_success(), "{body}");
    assert_eq!(pay(&late).await, "refunded");
    assert_eq!((held().await, expires().await), (3000, end));
}

#[tokio::test]
async fn a_card_nobody_used_since_still_discounts_a_cancelled_order() {
    use thorn_web::modules::gifts::contracts::Shop;
    use thorn_web::modules::gifts::is_discount_lost;
    use thorn_web::shared::tx::transaction;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state.clone(), None);
    let admin = setup_first_admin(&app, "first-admin-pw").await;
    let (_, plan) = authed_call(
        &app,
        "POST",
        "/api/v1/subscriptions/plans",
        &admin,
        json!({ "slug": "pro", "name": "Pro", "price_cents": 10_000, "currency": "CNY",
                "duration_days": 30 }),
    )
    .await;
    let card = json!({ "code": "ONCE", "name": "once", "unit": "percent", "value": 90,
                       "max_uses": 1 });
    let card = common::shared_discount(card);
    authed_call(&app, "POST", "/api/v1/gifts", &admin, card).await;
    let (id, user) = register_user(&app, "buyer").await;
    let order = async |code: Value| {
        let req = json!({ "plan_id": plan["id"], "payment_provider": "manual",
                          "coupon_code": code });
        let (status, order) = authed_call(&app, "POST", "/api/v1/portal/orders", &user, req).await;
        assert!(status.is_success(), "{order}");
        let order = state
            .subscriptions
            .require_order_by_no(order["order_no"].as_str().unwrap())
            .unwrap();
        state
            .subscriptions
            .mark_order_cancelled(&order.order_no)
            .unwrap()
    };
    let reopen = |order| {
        let subscriptions = &state.subscriptions;
        subscriptions
            .reopen_or_credit(order, id, Some("T1"), "Pro")
            .unwrap()
    };
    let (first, second) = (order(json!("ONCE")).await, order(json!("ONCE")).await);
    let plain = order(Value::Null).await;
    assert!(reopen(&first));
    // Open again, it uses the card up.
    let lost = transaction(&state.db, |tx| {
        is_discount_lost(tx, Shop::Plans, &second.order_no, id)
    });
    assert!(lost.unwrap());
    assert!(!reopen(&second));
    assert!(reopen(&plain));
}

#[tokio::test]
async fn admins_cannot_lift_a_deny_with_conditions() {
    use http::StatusCode;

    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    let app = build_router(state, None);
    let root = setup_first_admin(&app, "first-admin-pw").await;
    let (status, body) = authed_call(
        &app,
        "POST",
        "/api/v1/machines",
        &root,
        json!({ "machine_id": "hk-1", "name": "hk-1", "region": "HK" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let allow = |codes: &[&str]| -> Value {
        let grant = |c: &&str| json!({ "code": c, "effect": "allow" });
        codes.iter().map(grant).collect()
    };
    let own = allow(&[
        "admin:read",
        "groups:read",
        "groups:create",
        "groups:update",
        "users:create",
        "machines:read",
        "machines:update",
    ]);
    let deny = |actions: &str, conditions: Value| {
        json!({ "effect": "deny", "actions": [actions], "resources": ["*"],
                "conditions": conditions })
    };
    let no_hk = deny("machines:*", json!({ "regions": ["HK"] }));
    let new_group = async |token: &str, slug: &str, grants: &Value, policies: Value| {
        let req = json!({ "slug": slug, "name": slug, "grants": grants, "policies": policies });
        authed_call(&app, "POST", "/api/v1/groups", token, req).await
    };
    let (status, group) = new_group(&root, "no-hk", &own, json!([no_hk])).await;
    assert_eq!(status, StatusCode::CREATED, "{group}");
    let (status, free) = new_group(
        &root,
        "free",
        &allow(&["admin:read", "machines:read"]),
        json!([]),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{free}");
    let helper = json!({ "username": "helper", "display_name": "helper",
                         "password": "password123", "group_id": group["id"] });
    authed_call(&app, "POST", "/api/v1/users", &root, helper).await;
    let login = json!({ "username": "helper", "password": "password123", "target": "admin" });
    let (_, session) = json_call(&app, "POST", "/api/v1/auth/login", login).await;
    let helper = session["token"].as_str().unwrap().to_string();

    let save_own = async |policies: Value| {
        let uri = format!("/api/v1/groups/{}", group["id"]);
        let req = json!({ "name": "no-hk", "enabled": true, "grants": own, "policies": policies });
        authed_call(&app, "PUT", &uri, &helper, req).await
    };
    let narrower = [
        json!([]),
        json!([deny("machines:read", json!({ "regions": ["HK"] }))]),
        json!([deny("machines:*", json!({ "regions": ["JP"] }))]),
        json!([deny(
            "machines:*",
            json!({ "regions": ["HK"], "resource_ids": ["hk-9"] })
        )]),
        json!([deny(
            "machines:*",
            json!({ "regions": ["HK"], "ip_prefixes": ["10.0.0.0/8"] })
        )]),
    ];
    for policies in &narrower {
        let (status, body) = save_own(policies.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{policies} {body}");
        let (status, body) = new_group(&helper, "mine", &own, policies.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{policies} {body}");
    }
    let uri = "/api/v1/machines/hk-1";
    let (status, _) = authed_call(&app, "GET", uri, &helper, Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Nor through an account in a group that has no such deny.
    let sibling = json!({ "username": "sibling", "display_name": "s",
                          "password": "password123", "group_id": free["id"] });
    let (status, body) = authed_call(&app, "POST", "/api/v1/users", &helper, sibling).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    // As strict or stricter is fine, and so is a group without those permissions.
    for policies in [
        json!([no_hk]),
        json!([
            deny("machines:*", json!({ "regions": ["JP", "hk"] })),
            no_hk
        ]),
    ] {
        let (status, body) = save_own(policies.clone()).await;
        assert_eq!(status, StatusCode::OK, "{policies} {body}");
    }
    let (status, body) = new_group(
        &helper,
        "readers",
        &allow(&["admin:read", "groups:read"]),
        json!([]),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn only_admins_who_may_edit_a_node_see_its_secrets() {
    use http::StatusCode;

    const PRIVATE_KEY: &str = "UDzi0tlUhsqhEvs36QXAiZ3-Km64lcLTZzR74-FmL8g";
    const UUID: &str = "11111111-1111-1111-1111-111111111111";
    let conn = test_db();
    run_migrations(&conn).expect("run migrations");
    let state = AppState::with_options(conn, false, true);
    add_machine(&state, "hk-1").await;
    let node = node_features::create_node(
        &state,
        CreateNodeReq {
            machine_id: "hk-1".into(),
            name: "n".into(),
            tag: None,
            protocol: "vless".into(),
            listen: "0.0.0.0".into(),
            port: 443,
            enabled: true,
            config: json!({ "reality": { "private_key": PRIVATE_KEY, "dest": "example.com:443",
                "server_names": ["example.com"], "short_ids": ["01"] } }),
            users: vec![json!({ "uuid": UUID, "name": "bob" })],
        },
    )
    .await
    .unwrap();
    let app = build_router(state, None);
    let root = setup_first_admin(&app, "first-admin-pw").await;

    let login = async |name: &str, codes: &[&str]| {
        let grants: Value = codes
            .iter()
            .map(|c| json!({ "code": c, "effect": "allow" }))
            .collect();
        let req = json!({ "slug": name, "name": name, "grants": grants, "policies": [] });
        let (status, group) = authed_call(&app, "POST", "/api/v1/groups", &root, req).await;
        assert_eq!(status, StatusCode::CREATED, "{group}");
        let req = json!({ "username": name, "display_name": name, "password": "password123",
                          "group_id": group["id"] });
        authed_call(&app, "POST", "/api/v1/users", &root, req).await;
        let req = json!({ "username": name, "password": "password123", "target": "admin" });
        let (_, session) = json_call(&app, "POST", "/api/v1/auth/login", req).await;
        session["token"].as_str().unwrap().to_string()
    };
    let reader = login("reader", &["admin:read", "nodes:read", "machines:read"]).await;
    let editor = login(
        "editor",
        &[
            "admin:read",
            "nodes:read",
            "nodes:update",
            "machines:read",
            "machines:update",
        ],
    )
    .await;
    let one = format!("/api/v1/nodes/{}", node.node.id);
    for uri in [
        "/api/v1/nodes",
        "/api/v1/nodes?machine_id=hk-1",
        &one,
        "/api/v1/machines/hk-1/desired-state",
    ] {
        for (token, sees) in [(&reader, false), (&editor, true)] {
            let (status, body) = authed_call(&app, "GET", uri, token, Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let body = body.to_string();
            assert_eq!(body.contains(PRIVATE_KEY), sees, "{uri} {body}");
            assert_eq!(body.contains(UUID), sees, "{uri} {body}");
            // What the pages show is still there.
            assert!(
                body.contains("\"reality\"") && body.contains("bob"),
                "{body}"
            );
        }
    }
}
