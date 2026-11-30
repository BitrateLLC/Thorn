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
    assert_eq!(first.len(), 4);
    assert_eq!(first[0].version, 1);
    assert_eq!(first[3].version, 4);

    let second = run_migrations(&conn).expect("second migration run");
    assert_eq!(second.len(), 4);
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

    let updated_node = state.nodes.require(created_node1.node.id).expect("node");
    assert_eq!(updated_node.runtime_status, "running");
    assert_eq!(updated_node.total_up, 1000);
    assert_eq!(updated_node.total_down, 2500);
    assert_eq!(updated_node.active_conns, 3);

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

    // 5. Creating a second node auto-dispatches revision 2 live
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
    assert_eq!(created_node2.dispatch.revision, 2);

    let second_sync = ws
        .next()
        .await
        .expect("frame")
        .expect("ok")
        .into_text()
        .expect("text");
    let sync2: Value = serde_json::from_str(&second_sync).expect("json");
    assert_eq!(sync2["type"], "sync_nodes");
    assert_eq!(sync2["revision"], 2);
    assert_eq!(sync2["nodes"].as_array().unwrap().len(), 2);

    // 6. Disconnecting clears instantaneous NIC bps while preserving cumulative stats
    let _ = ws.close(None).await;
    drop(ws);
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
    assert!(went_offline, "machine should become offline after ws close");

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
