use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::net::SocketAddr;
use thorn_data::{SqliteConnection, run_migrations};
use thorn_web::modules::machines::contracts::CreateMachineReq;
use thorn_web::modules::machines::features as machine_features;
use thorn_web::modules::nodes::contracts::CreateNodeReq;
use thorn_web::modules::nodes::features as node_features;
use thorn_web::{AppState, build_router};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMsg;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

#[test]
fn migrations_are_idempotent_and_persist_schema() {
    let conn = SqliteConnection::open(":memory:").expect("open in-memory sqlite");
    let first = run_migrations(&conn).expect("first migration run");
    assert_eq!(first.len(), 6);
    assert_eq!(first[0].version, 1);
    assert_eq!(first[5].version, 6);

    let second = run_migrations(&conn).expect("second migration run");
    assert_eq!(second.len(), 6);
}

#[tokio::test]
async fn pbac_auth_admin_gate_and_policy_enforcement() {
    use http::{Request, StatusCode};
    use tower::ServiceExt;

    let conn = SqliteConnection::open(":memory:").expect("open sqlite");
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
    let initial_pw = thorn_web::modules::iam::features::bootstrap_default_admin(&state)
        .expect("bootstrap default admin")
        .expect("initial password generated");
    assert_ne!(initial_pw, "admin123", "default admin password must be random when THORN_ADMIN_PASSWORD is unset");
    let app = build_router(state.clone(), None);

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
    let reg_json: Value = serde_json::from_slice(&reg_body).unwrap();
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
    let admin_portal_token = serde_json::from_slice::<Value>(&admin_portal_body).unwrap()["token"]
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
    let admin_json: Value = serde_json::from_slice(&admin_body).unwrap();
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

    // 6. Privilege escalation prevention: user-manager with `users:write` (no `groups:write`)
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
                            { "code": "admin:access", "effect": "allow" },
                            { "code": "users:read", "effect": "allow" },
                            { "code": "users:write", "effect": "allow" }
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
    let um_group_id = serde_json::from_slice::<Value>(
        &axum::body::to_bytes(um_group_resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap()["id"]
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
    let um_user_id = serde_json::from_slice::<Value>(
        &axum::body::to_bytes(create_um_user.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap()["id"]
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
    let um_token = serde_json::from_slice::<Value>(
        &axum::body::to_bytes(um_login.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap()["token"]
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
                            { "code": "admin:access", "effect": "allow" }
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
    let hk_group_id = serde_json::from_slice::<Value>(
        &axum::body::to_bytes(hk_group_resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap()["id"]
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
    let hk_token = serde_json::from_slice::<Value>(
        &axum::body::to_bytes(hk_login.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap()["token"]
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
    let hk_list_json: Value = serde_json::from_slice(
        &axum::body::to_bytes(hk_list.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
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
    let hk_ov_json: Value = serde_json::from_slice(
        &axum::body::to_bytes(hk_overview.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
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
                            { "code": "admin:access", "effect": "allow" },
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
    let no_us_group_id = serde_json::from_slice::<Value>(
        &axum::body::to_bytes(no_us_group_resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap()["id"]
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
    let no_us_token = serde_json::from_slice::<Value>(
        &axum::body::to_bytes(no_us_login.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap()["token"]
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
    let no_us_ov_json: Value = serde_json::from_slice(
        &axum::body::to_bytes(no_us_overview.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(no_us_ov_json["machines_total"], 1);
}

#[tokio::test]
async fn agent_ws_handshake_sync_nodes_and_metrics_ack() {
    let conn = SqliteConnection::open(":memory:").expect("open sqlite");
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
    assert_ne!(rotated.token, "secret-test-token");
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
    assert!(went_offline, "rotating token must immediately disconnect active agent session");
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
        format!("Bearer {}", rotated.token).parse().unwrap(),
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
            config: json!({ "transport": { "type": "QUIC" } }),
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

    let conn = SqliteConnection::open(":memory:").expect("open sqlite");
    run_migrations(&conn).expect("run migrations");
    let state = AppState::from_connection(conn);
    let app = build_router(state, None);

    let root_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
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
