//! Virtual machines from the shop to the cluster: the panel and a stand-in for the agent.

mod common;
#[path = "common/db.rs"]
mod db;
#[path = "common/idc_agent.rs"]
mod idc_agent;
#[path = "common/idc_panel.rs"]
mod idc_panel;

use http::StatusCode;
use idc_panel::{DAY, Panel, another, now};
use serde_json::{Value, json};
use std::time::Duration;
use thorn_web::modules::idc::worker;

#[tokio::test]
async fn a_paid_order_becomes_a_running_machine() {
    let p = Panel::new().await;
    let (_, store) = p.portal(&p.alice, "GET", "store", Value::Null).await;
    assert_eq!(store["products"][0]["image_ids"], json!([p.image]));
    assert_eq!(store["products"][0]["sold_out"], false);
    assert!(store["products"][0].get("cluster_id").is_none());

    let with = |change: Value| {
        let mut req = p.order();
        for (k, v) in change.as_object().unwrap() {
            req[k] = v.clone();
        }
        req
    };
    for change in [
        json!({ "months": 2 }),
        json!({ "image_id": 99 }),
        json!({ "payment_provider": "none" }),
        json!({ "ssh_keys": ["hello"] }),
    ] {
        let (status, v) = p.portal(&p.alice, "POST", "orders", with(change)).await;
        assert!(status.is_client_error(), "{v}");
    }
    // Nothing happens before the money is there.
    let year = with(json!({ "months": 12 }));
    let (_, order) = p.portal(&p.alice, "POST", "orders", year).await;
    assert_eq!(order["amount_cents"], 3000 * 12 * 8 / 10);
    assert_eq!(p.mine().await, Value::Null);

    let bought = now();
    let id = p.buy().await;
    p.active().await;
    let mine = p.mine().await;
    assert_eq!(mine["id"], json!(id));
    assert_eq!(mine["name"], "web-1");
    // The gateway is in the range but is not handed out.
    assert_eq!(mine["ips"], json!(["192.0.2.2"]));
    let password = mine["password"].as_str().unwrap();
    assert_eq!(password.len(), 16);
    let days = (mine["expires_at"].as_i64().unwrap() - bought) / DAY;
    assert!((28..=31).contains(&days), "{days}");
    // What is behind the scenes stays there.
    for key in ["vmid", "node", "note", "cluster_name"] {
        assert!(mine.get(key).is_none(), "{key}");
    }
    assert!(mine["job"].get("error").is_none());
    let seen = &p.admin_get("instances").await[0];
    assert_eq!(seen["vmid"], 1000);
    assert_eq!(seen["node"], "pve1");
    assert_eq!(seen["username"], "alice");
    assert_eq!(seen["password"], Value::Null);
    {
        let world = p.agent.world();
        let vm = &world.vms[&1000];
        assert!(vm.running);
        assert_eq!(vm.spec.login.password.as_ref().unwrap().0, password);
        assert_eq!(vm.spec.login.username.as_deref(), Some("root"));
        assert_eq!((vm.spec.memory_mb, vm.spec.disk_gb), (2048, 20));
        assert_eq!(vm.spec.name, "web-1");
        let network = &vm.spec.network;
        assert_eq!((network.bridge.as_str(), network.vlan), ("vmbr0", Some(20)));
        let ipv4 = network.ipv4.as_ref().unwrap();
        assert_eq!(ipv4.address.to_string(), "192.0.2.2/24");
        assert_eq!(ipv4.gateway.unwrap().to_string(), "192.0.2.1");
    }

    // The money shows on the dashboard, and whoever has a machine cannot vanish.
    let (_, board) = p
        .call("GET", "/api/v1/dashboard", &p.admin, Value::Null)
        .await;
    assert!(board.to_string().contains(":3000"), "{board}");
    let uri = format!("/api/v1/users/{}", seen["user_id"]);
    let (status, v) = p.call("DELETE", &uri, &p.admin, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT, "{v}");

    // Told of the money twice, as payment platforms do, the panel hands out one machine.
    let orders = p.admin_get("orders").await;
    let no = orders[0]["order_no"].as_str().unwrap();
    thorn_web::modules::idc::orders::settle(&p.state, no, None).unwrap();
    assert_eq!(p.admin_get("instances").await.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn owners_run_their_machines_and_nobody_elses() {
    let mut p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let bob = p.register("bob").await;

    let path = format!("instances/{id}/actions");
    let (status, _) = p
        .portal(&bob, "POST", &path, json!({ "kind": "stop" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let renew = json!({ "months": 1, "payment_provider": "manual" });
    let path = format!("instances/{id}/renew");
    let (status, _) = p.portal(&bob, "POST", &path, renew).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, list) = p.portal(&bob, "GET", "instances", Value::Null).await;
    assert_eq!(list, json!([]));
    let uri = "/api/v1/idc/instances";
    let (status, _) = p.call("GET", uri, &p.alice, Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    p.acted(&id, json!({ "kind": "stop" })).await;
    assert!(!p.runs());
    assert_eq!(p.mine().await["running"], false);
    p.acted(&id, json!({ "kind": "start" })).await;
    assert_eq!(p.mine().await["running"], true);

    let snapshot = |what: &str, name: &str| json!({ "kind": what, "name": name });
    p.acted(&id, snapshot("create_snapshot", "before")).await;
    assert_eq!(p.mine().await["snapshots"][0]["name"], "before");
    let (status, _) = p.act(&id, snapshot("create_snapshot", "more")).await;
    assert_eq!(status, StatusCode::CONFLICT, "one is all they paid for");
    let (status, _) = p.act(&id, snapshot("delete_snapshot", "other")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    p.acted(&id, snapshot("rollback_snapshot", "before")).await;
    assert_eq!(p.mine().await["snapshots"][0]["name"], "before");
    p.acted(&id, snapshot("delete_snapshot", "before")).await;
    assert_eq!(p.mine().await["snapshots"], json!([]));

    // A password of their own is not kept, neither here nor with the job.
    let password = |text: &str| json!({ "kind": "set_password", "password": text });
    let (status, _) = p.act(&id, password("short")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    p.acted(&id, password("correct-horse")).await;
    assert_eq!(p.mine().await["password"], Value::Null);
    let jobs = p.admin_get(&format!("instances/{id}/jobs")).await;
    assert_eq!(jobs[0]["kind"], "set_password");
    assert_eq!(jobs[0]["actor"], "alice");
    assert!(!jobs.to_string().contains("correct-horse"));

    let rename = json!({ "kind": "rename", "name": "我的博客" });
    assert_eq!(p.act(&id, rename).await.0, StatusCode::OK);
    p.acted(&id, json!({ "kind": "reinstall", "image_id": p.image }))
        .await;
    p.active().await;
    let mine = p.mine().await;
    assert_eq!(mine["name"], "我的博客");
    assert_eq!(mine["ips"], json!(["192.0.2.2"]));
    assert_eq!(mine["password"].as_str().unwrap().len(), 16);
    let login = p.agent.world().vms[&1000].spec.login.clone();
    assert_eq!(mine["password"], login.password.unwrap().0);

    // While one thing is under way there is no other, also across a restart of the agent.
    p.agent.world().hold = true;
    let (status, _) = p.act(&id, json!({ "kind": "stop" })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = p.act(&id, json!({ "kind": "start" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    p.agent.unplug();
    p.offline().await;
    p.agent.world().hold = false;
    p.plug_in().await;
    p.until("it goes on", async || {
        p.mine().await["job"]["state"] == "succeeded"
    })
    .await;
    p.agent.unplug();
    p.offline().await;
    let (status, _) = p.act(&id, json!({ "kind": "start" })).await;
    assert_eq!(status, StatusCode::CONFLICT, "nobody is there to do it");
}

#[tokio::test]
async fn an_unpaid_machine_stops_and_comes_back_when_renewed() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let (status, v) = p.edit(&id, json!({ "expires_at": now() - 5 })).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    p.until("it is off", async || !p.runs()).await;
    p.active().await;
    assert_eq!(p.mine().await["suspended"], true);
    let (status, _) = p.act(&id, json!({ "kind": "start" })).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let renew = json!({ "months": 1, "payment_provider": "manual" });
    let path = format!("instances/{id}/renew");
    let (status, order) = p.portal(&p.alice, "POST", &path, renew).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(p.confirm(&order).await, id);
    p.until("it runs again", async || p.runs()).await;
    p.active().await;
    let mine = p.mine().await;
    assert_eq!(mine["suspended"], false);
    assert!(mine["expires_at"].as_i64().unwrap() > now() + 27 * DAY);

    // Kept off by an administrator, whatever is paid.
    p.edit(&id, json!({ "held": true })).await;
    p.until("it is off", async || !p.runs()).await;
    p.active().await;
    p.edit(&id, json!({ "held": false })).await;
    p.until("it is on", async || p.runs()).await;
    p.active().await;

    // Deleted by itself only where that is wanted.
    p.edit(&id, json!({ "expires_at": now() - 9 * DAY })).await;
    p.until("it is off", async || !p.runs()).await;
    p.active().await;
    worker::pass(&p.state).unwrap();
    assert_eq!(p.mine().await["status"], "active");
    p.settings(json!({ "delete_after_days": 7, "throttle_mbps": 2 }))
        .await;
    worker::pass(&p.state).unwrap();
    assert_eq!(p.mine().await["status"], "active", "nobody was told yet");
    worker::slow_pass(&p.state).await.unwrap();
    worker::pass(&p.state).unwrap();
    assert_eq!(p.mine().await["status"], "active", "told just now");
    p.sql("UPDATE idc.instances SET warned_at = warned_at - 3 * 86400");
    worker::pass(&p.state).unwrap();
    p.until("it is gone", async || p.mine().await.is_null())
        .await;
    assert!(!p.agent.world().vms.contains_key(&1000));
    assert_eq!(p.admin_get("pools").await[0]["used"], 0);
    assert_eq!(p.admin_get("orders").await.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn size_and_speed_follow_the_panel() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let (status, v) = p.edit(&id, json!({ "disk_gb": 10 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{v}");
    let bigger = json!({ "cores": 4, "disk_gb": 30, "rate_mbps": 200 });
    assert_eq!(p.edit(&id, bigger).await.0, StatusCode::OK);
    let rate = || p.agent.world().vms[&1000].spec.network.rate_mbps.unwrap();
    p.until("it is bigger", async || rate() == 200).await;
    {
        let world = p.agent.world();
        let spec = &world.vms[&1000].spec;
        assert_eq!((spec.cores, spec.disk_gb), (4, 30));
    }
    p.active().await;

    // Both directions together are more than a GB: slowed down.
    {
        let mut world = p.agent.world();
        let vm = world.vms.get_mut(&1000).unwrap();
        (vm.rx, vm.tx) = (600 << 20, 600 << 20);
    }
    p.until("it is slow", async || rate() < 10).await;
    p.active().await;
    let mine = p.mine().await;
    assert_eq!(mine["traffic_used"], 1200 << 20);
    assert_eq!(mine["throttled"], true);
    p.edit(&id, json!({ "traffic_gb": 2 })).await;
    p.until("it is fast", async || rate() == 200).await;
    p.active().await;

    p.edit(&id, json!({ "traffic_gb": 1 })).await;
    p.until("it is slow", async || rate() < 10).await;
    p.active().await;
    let reset = format!("instances/{id}/traffic/reset");
    assert_eq!(p.admin("POST", &reset, json!({})).await.0, StatusCode::OK);
    p.until("it is fast", async || rate() == 200).await;
    assert_eq!(p.mine().await["traffic_used"], 0);
}

#[tokio::test]
async fn what_cannot_be_built_waits_or_is_tried_again() {
    let p = Panel::new().await;
    p.settings(json!({ "ip_rest_hours": 0 })).await;
    // Someone took the next id by hand: the one after will do.
    p.agent.world().by_hand(1000);
    let id = p.buy().await;
    p.active().await;
    assert_eq!(p.admin_get("instances").await[0]["vmid"], 1001);
    assert_eq!(p.agent.world().vms[&1000].spec.name, "by hand");
    let path = format!("instances/{id}");
    let (status, _) = p.admin("DELETE", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    p.until("it is gone", async || p.mine().await.is_null())
        .await;
    assert!(!p.agent.world().vms.contains_key(&1001));

    // The disk is full. What is left of the attempt goes when it is tried again.
    p.agent.world().fail = Some("out of space");
    let id = p.buy().await;
    p.until("it failed", async || p.mine().await["status"] == "failed")
        .await;
    let seen = p.admin_get("instances").await[0].clone();
    assert!(
        seen["note"].as_str().unwrap().contains("out of space"),
        "{seen}"
    );
    let path = format!("instances/{id}/retry");
    assert_eq!(p.admin("POST", &path, json!({})).await.0, StatusCode::OK);
    p.active().await;

    // More memory than is left: it waits, and starts once there is room.
    let mut big = p.product_req();
    big["memory_mb"] = json!(7000);
    let big = p.create("products", big).await;
    let gift = json!({ "username": "alice", "product_id": big, "image_id": p.image });
    let gift = p.create("instances", gift).await;
    let waiting = async || {
        let all = p.admin_get("instances").await;
        let all = all.as_array().unwrap();
        all.iter().find(|i| i["id"] == gift).unwrap().clone()
    };
    let i = waiting().await;
    assert_eq!(i["status"], "waiting");
    assert_eq!(i["ips"], json!([]));
    assert!(!i["note"].as_str().unwrap().is_empty());
    let path = format!("instances/{id}");
    let (status, _) = p.admin("DELETE", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    p.until("there is room", async || {
        p.admin_get("instances").await.as_array().unwrap().len() == 1
    })
    .await;
    worker::pass(&p.state).unwrap();
    p.active().await;
    // Given away, without an end.
    assert_eq!(p.mine().await["expires_at"], Value::Null);
}

#[tokio::test]
async fn stock_and_what_is_in_use_are_guarded() {
    let p = Panel::new().await;
    let mut orders = Vec::new();
    for n in 0..3 {
        if n == 2 {
            let (status, v) = p.portal(&p.alice, "POST", "orders", p.order()).await;
            assert_eq!(status, StatusCode::CONFLICT, "no address is left: {v}");
            let path = format!("pools/{}/addresses", p.pool);
            let more = json!({ "addresses": "192.0.2.4" });
            assert_eq!(p.admin("POST", &path, more).await.1["added"], 1);
        }
        let (status, v) = p.portal(&p.alice, "POST", "orders", p.order()).await;
        assert_eq!(status, StatusCode::CREATED, "{v}");
        orders.push(v);
    }
    let (status, _) = p.portal(&p.alice, "POST", "orders", p.order()).await;
    assert_eq!(status, StatusCode::CONFLICT, "three is all there are");
    let bob = p.register("bob").await;
    let cancel = format!("orders/{}/cancel", orders[0]["order_no"].as_str().unwrap());
    let (status, _) = p.portal(&bob, "POST", &cancel, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, v) = p.portal(&p.alice, "POST", &cancel, Value::Null).await;
    assert_eq!(v["status"], "cancelled");
    let (_, store) = p.portal(&p.alice, "GET", "store", Value::Null).await;
    assert_eq!(store["products"][0]["sold_out"], false);

    p.confirm(&orders[1]).await;
    p.active().await;
    let ips = p.admin_get(&format!("pools/{}/addresses", p.pool)).await;
    assert_eq!(ips.as_array().unwrap().len(), 3, "without the gateway");
    for (path, id) in [
        ("clusters", &p.cluster),
        ("pools", &p.pool),
        ("products", &p.product),
        ("addresses", &ips[0]["id"]),
    ] {
        let path = format!("{path}/{id}");
        let (status, v) = p.admin("DELETE", &path, Value::Null).await;
        assert_eq!(status, StatusCode::CONFLICT, "{v}");
    }
    let path = format!("pools/{}/addresses", p.pool);
    let add = |text: &str| json!({ "addresses": text });
    let (_, v) = p.admin("POST", &path, add("192.0.2.3-192.0.2.9")).await;
    assert_eq!(v["added"], 5, "two were there");
    let (status, _) = p.admin("POST", &path, add("198.51.100.1")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Only an agent with the right token gets in.
    let base = p.agent.panel_url.replace("http", "ws");
    for token in ["wrong", ""] {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let url = format!("{base}/api/v1/idc/agent/ws");
        let mut req = url.into_client_request().unwrap();
        let headers = req.headers_mut();
        headers.insert("x-thorn-agent-id", p.agent.id.parse().unwrap());
        headers.insert("authorization", format!("Bearer {token}").parse().unwrap());
        let refused = tokio_tungstenite::connect_async(req).await.unwrap_err();
        assert!(refused.to_string().contains("401"), "{refused}");
    }
}

type Browser =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// What comes next in binary; nothing once the panel hung up.
async fn bytes(browser: &mut Browser) -> Option<Vec<u8>> {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::Message;
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(10), browser.next()).await;
        match frame.expect("the panel says something")? {
            Ok(Message::Binary(bytes)) => return Some(bytes.to_vec()),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

#[tokio::test]
async fn owners_see_the_screen_and_the_load_of_their_machine() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;
    let mut p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let bob = p.register("bob").await;
    let console = format!("instances/{id}/console");
    let metrics = format!("instances/{id}/metrics?span=hour");

    for (method, path) in [("POST", &console), ("GET", &metrics)] {
        let (status, _) = p.portal(&bob, method, path, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (status, v) = p.portal(&p.alice, "GET", &metrics, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["points"][0]["cpu"], Value::Null);
    assert_eq!(v["points"][1]["cpu"], 0.25);
    assert_eq!(p.admin_get(&metrics).await, v);
    let wrong = format!("instances/{id}/metrics?span=century");
    let (status, _) = p.portal(&p.alice, "GET", &wrong, Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let dial = async |path: &Value| {
        let url = p.agent.panel_url.replacen("http", "ws", 1) + path.as_str().unwrap();
        tokio_tungstenite::connect_async(url).await
    };
    let (status, screen) = p.portal(&p.alice, "POST", &console, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{screen}");
    assert_eq!(screen["password"], "8chars!~");
    let (mut browser, _) = dial(&screen["path"]).await.unwrap();
    assert_eq!(bytes(&mut browser).await.unwrap(), b"RFB 003.008\n");
    browser.send(Message::binary(&b"key"[..])).await.unwrap();
    assert_eq!(bytes(&mut browser).await.unwrap(), b"key");
    // The way in worked once.
    assert!(dial(&screen["path"]).await.is_err());
    // An agent cannot bring what nobody asked for.
    let uninvited = json!(format!("{}abc", thorn_idc_protocol::CONSOLE_PATH));
    assert!(dial(&uninvited).await.is_err());

    // Only so many at once; one that ends makes room.
    for _ in 1..5 {
        let (status, v) = p.portal(&p.alice, "POST", &console, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{v}");
    }
    let (status, _) = p.portal(&p.alice, "POST", &console, Value::Null).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    browser.send(Message::binary(&b"bye"[..])).await.unwrap();
    assert_eq!(bytes(&mut browser).await, None);
    p.until("there is room again", async || {
        let (status, _) = p.portal(&p.alice, "POST", &console, Value::Null).await;
        status == StatusCode::OK
    })
    .await;
    // Administrators count for themselves.
    let (status, v) = p.admin("POST", &console, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");

    p.acted(&id, json!({ "kind": "stop" })).await;
    let (status, _) = p.admin("POST", &console, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    p.agent.unplug();
    p.offline().await;
    let later = format!("instances/{id}/metrics?span=week");
    let (status, _) = p.portal(&p.alice, "GET", &later, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_machine_grows_for_the_difference_in_price() {
    let p = Panel::new().await;
    let big = json!({ "name": "大型", "cores": 4, "memory_mb": 4096, "disk_gb": 40,
                      "price_cents": 6000 });
    let with = |change: Value| {
        let mut req = big.clone();
        for (k, v) in change.as_object().unwrap() {
            req[k] = v.clone();
        }
        req
    };
    let big_id = another(&p, big.clone()).await;
    // None of these is a way up from here.
    let mut others = Vec::new();
    for change in [
        json!({ "memory_mb": 16384 }),
        json!({ "disk_gb": 10 }),
        json!({ "cores": 1 }),
        json!({ "price_cents": 3000 }),
        json!({ "currency": "USD" }),
        json!({ "stock": 0 }),
        json!({ "nodes": ["pve2"] }),
        json!({ "enabled": false }),
    ] {
        others.push(another(&p, with(change)).await);
    }
    let id = p.buy().await;
    p.active().await;
    p.edit(&id, json!({ "expires_at": now() + 15 * DAY })).await;

    let path = format!("instances/{id}/upgrades");
    let (_, list) = p.portal(&p.alice, "GET", &path, Value::Null).await;
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list[0]["product_id"], big_id);
    let half = |cents: &Value| (1499..=1500).contains(&cents.as_i64().unwrap());
    assert!(half(&list[0]["amount_cents"]), "{list}");
    let ask = |product: &Value| json!({ "product_id": product, "payment_provider": "manual" });
    for other in others.iter().chain([&p.product]) {
        let (status, _) = p.portal(&p.alice, "POST", &path, ask(other)).await;
        assert!(status.is_client_error(), "{other}");
    }
    let bob = p.register("bob").await;
    let (status, _) = p.portal(&bob, "POST", &path, ask(&big_id)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // One of the two at a time: their prices depend on each other.
    let renew_path = format!("instances/{id}/renew");
    let renew = json!({ "months": 1, "payment_provider": "manual" });
    let (_, old_renewal) = p.portal(&p.alice, "POST", &renew_path, renew.clone()).await;
    let (status, _) = p.portal(&p.alice, "POST", &path, ask(&big_id)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let no = old_renewal["order_no"].as_str().unwrap();
    let cancel = format!("orders/{no}/cancel");
    p.portal(&p.alice, "POST", &cancel, Value::Null).await;
    let (status, order) = p.portal(&p.alice, "POST", &path, ask(&big_id)).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["kind"], "upgrade");
    assert!(half(&order["amount_cents"]));
    let (status, _) = p.portal(&p.alice, "POST", &renew_path, renew).await;
    assert_eq!(status, StatusCode::CONFLICT);

    p.confirm(&order).await;
    p.until("it is bigger", async || {
        let world = p.agent.world();
        let spec = &world.vms[&1000].spec;
        (spec.cores, spec.memory_mb, spec.disk_gb) == (4, 4096, 40)
    })
    .await;
    p.active().await;
    let mine = p.mine().await;
    assert_eq!(mine["product_name"], "大型");
    assert_eq!(mine["price_cents"], 6000);
    assert_eq!(mine["disk_gb"], 40);

    // The renewal at the old price is paid after all: it buys half the time.
    let before = mine["expires_at"].as_i64().unwrap();
    thorn_web::modules::idc::orders::settle(&p.state, no, None).unwrap();
    let more = p.mine().await["expires_at"].as_i64().unwrap() - before;
    assert!((14 * DAY..16 * DAY).contains(&more), "{more}");
}

#[tokio::test]
async fn discounts_work_for_machines_too() {
    let p = Panel::new().await;
    let save = async |card: Value| {
        let req = common::shared_discount(card);
        p.call("POST", "/api/v1/gifts", &p.admin, req).await
    };
    let (status, v) = save(json!({ "code": "PLANS", "unit": "percent", "value": 50 })).await;
    assert_eq!(
        (status, &v["gift"]["effect"]["scope"]),
        (StatusCode::CREATED, &json!("plans"))
    );
    for (code, products) in [("NOPE", json!([999])), ("ELSE", json!([p.product]))] {
        let card = json!({ "code": code, "unit": "percent", "value": 50, "scope": "servers",
                             "product_ids": products });
        let (status, v) = save(card).await;
        assert_eq!(status == StatusCode::CREATED, code == "ELSE", "{v}");
    }
    let other = another(&p, json!({ "name": "别的" })).await;
    let once = json!({ "code": "ONCE", "unit": "amount", "value": 1000, "scope": "servers",
                       "per_user_limit": 1 });
    save(once).await;
    let free = json!({ "code": "FREE", "unit": "percent", "value": 100, "scope": "servers",
                       "max_uses": 1 });
    save(free).await;

    let quote = async |body: Value| p.portal(&p.alice, "POST", "gifts/quote", body).await;
    let (status, v) = quote(json!({ "code": "else", "months": 1, "product_id": p.product })).await;
    assert_eq!((status, &v["amount_cents"]), (StatusCode::OK, &json!(1500)));
    let (_, v) = quote(json!({ "code": "ELSE", "months": 12, "product_id": p.product })).await;
    assert_eq!(v["blocked_by_term"], true);
    for (code, product) in [("PLANS", &p.product), ("ELSE", &other)] {
        let (status, _) = quote(json!({ "code": code, "months": 1, "product_id": product })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{code}");
    }

    let with = |code: &str| {
        let mut order = p.order();
        order["coupon_code"] = json!(code);
        order
    };
    let (status, order) = p.portal(&p.alice, "POST", "orders", with("ONCE")).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["amount_cents"], 2000);
    assert_eq!(order["discount_cents"], 1000);
    assert_eq!(order["coupon_code"], "ONCE");
    let (status, _) = p.portal(&p.alice, "POST", "orders", with("ONCE")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let id = p.confirm(&order).await;
    p.active().await;

    // Nothing left to pay: it is there at once, whatever way to pay was chosen.
    let quoted = quote(json!({ "code": "FREE", "months": 1, "instance_id": id })).await;
    assert_eq!(quoted.1["amount_cents"], 0);
    let before = p.mine().await["expires_at"].as_i64().unwrap();
    let renew = json!({ "months": 1, "payment_provider": "", "coupon_code": "FREE" });
    let path = format!("instances/{id}/renew");
    let (status, order) = p.portal(&p.alice, "POST", &path, renew.clone()).await;
    assert_eq!(
        (status, &order["status"]),
        (StatusCode::CREATED, &json!("paid"))
    );
    assert!(p.mine().await["expires_at"].as_i64().unwrap() > before + 27 * DAY);
    let (status, _) = p.portal(&p.alice, "POST", &path, renew).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let uri = "/api/v1/gifts";
    let (_, list) = p.call("GET", uri, &p.admin, Value::Null).await;
    let used = |code: &str| {
        let list = list.as_array().unwrap();
        list.iter().find(|c| c["code"] == code).unwrap()["used"].clone()
    };
    assert_eq!((used("ONCE"), used("FREE")), (json!(1), json!(1)));
}

#[tokio::test]
async fn a_card_used_elsewhere_does_not_discount_a_cancelled_order() {
    let p = Panel::new().await;
    let card = json!({ "code": "LAST", "unit": "amount", "value": 1000, "scope": "servers",
                       "max_uses": 1 });
    let req = common::shared_discount(card);
    p.call("POST", "/api/v1/gifts", &p.admin, req).await;
    let place = async || {
        let mut req = p.order();
        req["coupon_code"] = json!("LAST");
        let (status, order) = p.portal(&p.alice, "POST", "orders", req).await;
        assert_eq!(status, StatusCode::CREATED, "{order}");
        order
    };
    let path = |order: &Value, what: &str| {
        let no = order["order_no"].as_str().unwrap();
        format!("orders/{no}/{what}")
    };
    let cancelled = async || {
        let order = place().await;
        p.portal(&p.alice, "POST", &path(&order, "cancel"), Value::Null)
            .await;
        order
    };
    let (first, second) = (cancelled().await, cancelled().await);

    // Paid after all, and nobody used the card since: it counts.
    p.confirm(&first).await;
    // Now it is used up, and an administrator decides about the money.
    let (status, paid) = p.admin("POST", &path(&second, "confirm"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{paid}");
    assert_eq!(paid["status"], "paid");
    assert_eq!(paid["instance_id"], Value::Null);
    assert_eq!(paid["problem"], "打折卡已用在别的订单");
    assert_eq!(p.admin_get("instances").await.as_array().unwrap().len(), 1);
    let back = json!({ "to_balance": true });
    let (status, v) = p.admin("POST", &path(&second, "refund"), back).await;
    assert_eq!((status, &v["status"]), (StatusCode::OK, &json!("refunded")));
    assert_eq!(p.balance().await, 2000);
}

fn disk_offer() -> Value {
    json!({ "step_gb": 10, "price_cents": 200, "max_gb": 100, "max_disks": 2,
            "in_backups": false })
}

/// What the machine has, by size.
fn data(p: &Panel) -> Vec<u32> {
    let world = p.agent.world();
    let disks = world.vms.get(&1000).map(|vm| &vm.disks);
    disks.into_iter().flatten().map(|d| d.gb).collect()
}

async fn settled(p: &Panel, sizes: &[u32]) {
    p.until("the data disks are there", async || {
        let mine = p.mine().await;
        let disks = mine["disks"].as_array().unwrap().clone();
        let there = |d: &Value| d["applied_gb"] == d["gb"] && d["deleting"] == false;
        data(p) == sizes && disks.len() == sizes.len() && disks.iter().all(there)
    })
    .await;
    p.active().await;
}

#[tokio::test]
async fn data_disks_are_bought_grow_and_go() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let path = format!("instances/{id}/disks");
    let ask =
        |disk: &Value, gb: i64| json!({ "disk": disk, "gb": gb, "payment_provider": "manual" });
    let new = |gb| ask(&Value::Null, gb);
    // Not on sale yet.
    assert_eq!(p.mine().await["disk_offer"], Value::Null);
    let (status, _) = p.portal(&p.alice, "POST", &path, new(10)).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let product = format!("products/{}", p.product);
    let mut req = p.product_req();
    for wrong in [
        json!({ "step_gb": 0, "price_cents": 200, "max_gb": 100, "max_disks": 2 }),
        json!({ "step_gb": 10, "price_cents": 200, "max_gb": 5, "max_disks": 2 }),
        json!({ "step_gb": 10, "price_cents": 200, "max_gb": 100, "max_disks": 9 }),
    ] {
        req["disks"] = wrong;
        let (status, _) = p.admin("PUT", &product, req.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    req["disks"] = disk_offer();
    let (status, v) = p.admin("PUT", &product, req).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(p.mine().await["disk_offer"], disk_offer());
    let (_, store) = p.portal(&p.alice, "GET", "store", Value::Null).await;
    assert_eq!(store["products"][0]["disks"], disk_offer());

    // Half a month is left, so half the price.
    p.edit(&id, json!({ "expires_at": now() + 15 * DAY })).await;
    for gb in [0, 5, 15, 110] {
        let (status, _) = p.portal(&p.alice, "POST", &path, new(gb)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{gb}");
    }
    let bob = p.register("bob").await;
    let (status, _) = p.portal(&bob, "POST", &path, new(50)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let quote = format!("{path}/quote");
    let (_, cost) = p.portal(&p.alice, "POST", &quote, new(50)).await;
    assert_eq!(
        (&cost["price_cents"], &cost["monthly_cents"]),
        (&json!(1000), &json!(4000))
    );
    assert!(
        (499..=500).contains(&cost["amount_cents"].as_i64().unwrap()),
        "{cost}"
    );
    let (status, order) = p.portal(&p.alice, "POST", &path, new(50)).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["kind"], "disk");
    assert!(data(&p).is_empty());
    // Everything that depends on the price waits.
    let renew = format!("instances/{id}/renew");
    let month = json!({ "months": 1, "payment_provider": "manual" });
    for (path, req) in [(&renew, month.clone()), (&path, new(10))] {
        let (status, _) = p.portal(&p.alice, "POST", path, req).await;
        assert_eq!(status, StatusCode::CONFLICT);
    }
    p.confirm(&order).await;
    settled(&p, &[50]).await;
    let mine = p.mine().await;
    assert_eq!(
        (&mine["price_cents"], &mine["monthly_cents"]),
        (&json!(3000), &json!(4000))
    );
    let disk = mine["disks"][0]["id"].clone();

    // It costs more by now: only what is added does.
    let mut req = p.product_req();
    req["disks"] = disk_offer();
    req["disks"]["price_cents"] = json!(300);
    p.admin("PUT", &product, req).await;
    let (_, order) = p.portal(&p.alice, "POST", &path, ask(&disk, 60)).await;
    assert!(
        (149..=150).contains(&order["amount_cents"].as_i64().unwrap()),
        "{order}"
    );
    p.confirm(&order).await;
    settled(&p, &[60]).await;
    assert_eq!(p.mine().await["disks"][0]["price_cents"], 1300);
    let (status, _) = p.portal(&p.alice, "POST", &path, ask(&disk, 50)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Renewals are for all of it.
    let (_, order) = p.portal(&p.alice, "POST", &renew, month.clone()).await;
    assert_eq!(order["amount_cents"], 4300);
    let one = format!("{path}/{}", disk.as_str().unwrap());
    let (status, _) = p.portal(&p.alice, "DELETE", &one, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    p.confirm(&order).await;

    // A new system leaves them where they are.
    let image = &p.image;
    p.acted(&id, json!({ "kind": "reinstall", "image_id": image }))
        .await;
    p.active().await;
    settled(&p, &[60]).await;

    p.acted(&id, json!({ "kind": "create_snapshot", "name": "before" }))
        .await;
    let (status, _) = p.portal(&p.alice, "DELETE", &one, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    p.acted(&id, json!({ "kind": "delete_snapshot", "name": "before" }))
        .await;
    let (status, _) = p.portal(&bob, "DELETE", &one, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, v) = p.portal(&p.alice, "DELETE", &one, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    settled(&p, &[]).await;
    let (_, order) = p.portal(&p.alice, "POST", &renew, month).await;
    assert_eq!(order["amount_cents"], 3000);
}

#[tokio::test]
async fn a_disk_order_that_comes_late_does_no_harm() {
    let p = Panel::new().await;
    let mut req = p.product_req();
    req["disks"] = disk_offer();
    let product = format!("products/{}", p.product);
    p.admin("PUT", &product, req).await;
    let id = p.buy().await;
    p.active().await;
    let path = format!("instances/{id}/disks");
    let new = json!({ "gb": 50, "payment_provider": "manual" });
    let (_, late) = p.portal(&p.alice, "POST", &path, new).await;
    let no = late["order_no"].as_str().unwrap();
    let cancel = format!("orders/{no}/cancel");
    p.portal(&p.alice, "POST", &cancel, Value::Null).await;

    // Renewed meanwhile at the lower price: that time gets shorter.
    let renew = format!("instances/{id}/renew");
    let month = json!({ "months": 1, "payment_provider": "manual" });
    let (_, order) = p.portal(&p.alice, "POST", &renew, month).await;
    let first = p.mine().await["expires_at"].as_i64().unwrap();
    p.confirm(&order).await;
    let bought = p.mine().await["expires_at"].as_i64().unwrap() - first;
    thorn_web::modules::idc::orders::settle(&p.state, no, None).unwrap();
    settled(&p, &[50]).await;
    let left = p.mine().await["expires_at"].as_i64().unwrap() - first;
    assert_eq!(left, bought * 3000 / 4000);

    // One ordered at a price that is no more goes to an administrator.
    let small = json!({ "gb": 10, "payment_provider": "manual" });
    let (_, order) = p.portal(&p.alice, "POST", &path, small).await;
    let disk = p.mine().await["disks"][0]["id"].clone();
    let set = json!({ "disk": disk, "gb": 50, "price_cents": 1 });
    let (status, v) = p.admin("POST", &path, set).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    p.confirm(&order).await;
    let orders = p.admin_get("orders").await;
    assert_ne!(orders[0]["problem"], "", "{}", orders[0]);
    assert_eq!(data(&p), [50]);
}

#[tokio::test]
async fn administrators_look_after_data_disks() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let path = format!("instances/{id}/disks");
    let set = |disk: &Value, gb: i64| json!({ "disk": disk, "gb": gb, "price_cents": 500 });
    // There are 100 GB, 20 of them for the system.
    let (status, _) = p.admin("POST", &path, set(&Value::Null, 90)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, v) = p.admin("POST", &path, set(&Value::Null, 30)).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    settled(&p, &[30]).await;
    let disk = p.mine().await["disks"][0]["id"].clone();
    for (gb, expected) in [(20, StatusCode::BAD_REQUEST), (40, StatusCode::OK)] {
        let (status, _) = p.admin("POST", &path, set(&disk, gb)).await;
        assert_eq!(status, expected);
    }
    settled(&p, &[40]).await;
    // The space is taken: another 50 GB machine does not fit next to it.
    another(&p, json!({ "name": "大盘", "disk_gb": 50 })).await;
    let products = p.admin_get("products").await;
    assert_eq!(products[1]["full"], true, "{products}");

    // Somebody took it out by hand: it is not made anew, and somebody hears of it.
    p.agent.world().vms.get_mut(&1000).unwrap().disks.clear();
    p.acted(&id, json!({ "kind": "reboot" })).await;
    assert_eq!(p.mine().await["disks"][0]["lost"], true);
    worker::pass(&p.state).unwrap();
    assert!(data(&p).is_empty());
    let (status, _) = p.admin("POST", &path, set(&disk, 50)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // The whole machine is gone: it is made anew with an empty one.
    p.agent.world().vms.clear();
    p.sql("UPDATE idc.instances SET missing_since = 1");
    let retry = format!("instances/{id}/retry");
    let (status, v) = p.admin("POST", &retry, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    settled(&p, &[40]).await;
    let one = format!("{path}/{}", disk.as_str().unwrap());
    let (status, v) = p.admin("DELETE", &one, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    settled(&p, &[]).await;
}

#[tokio::test]
async fn the_home_page_shows_the_servers_on_sale() {
    let p = Panel::new().await;
    another(&p, json!({ "name": "下架", "enabled": false })).await;
    let uri = "/api/v1/public/servers";
    let (status, v) = p.call("GET", uri, "", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["images"], json!(["Debian 12"]));
    let products = v["products"].as_array().unwrap();
    assert_eq!(products.len(), 1, "{v}");
    let product = &products[0];
    assert_eq!(product["name"], "小型");
    assert_eq!(product["region"], "香港");
    assert_eq!(product["cores"], 2);
    assert_eq!(product["price_cents"], 3000);
    // Nothing of how it is set up.
    for hidden in [
        "cluster_id",
        "ipv4_pool_id",
        "storage",
        "nodes",
        "stock",
        "image_ids",
    ] {
        assert!(product.get(hidden).is_none(), "{hidden}");
    }
}
