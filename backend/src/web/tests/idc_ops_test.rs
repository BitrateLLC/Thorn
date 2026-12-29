//! Running a business with virtual machines: money back, balances, addresses, backups, and
//! what goes wrong.

mod common;
#[path = "common/db.rs"]
mod db;
#[path = "common/idc_agent.rs"]
mod idc_agent;
#[path = "common/idc_panel.rs"]
mod idc_panel;

use axum::response::{IntoResponse, Redirect};
use axum::routing::get;
use http::StatusCode;
use idc_panel::{DAY, Panel, another, now};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use thorn_idc_protocol::{Proto, Rule};
use thorn_web::modules::idc::{AgentReleases, worker};

async fn serve(app: axum::Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

#[tokio::test]
async fn nothing_is_sold_that_cannot_be_built() {
    let p = Panel::new().await;
    let sold_out = async |product: &Value| {
        let (_, store) = p.portal(&p.alice, "GET", "store", Value::Null).await;
        let products = store["products"].as_array().unwrap().clone();
        let found = products.into_iter().find(|x| x["id"] == *product);
        found.unwrap()["sold_out"].as_bool().unwrap()
    };
    let buy = async |product: &Value| {
        let mut order = p.order();
        order["product_id"] = product.clone();
        p.portal(&p.alice, "POST", "orders", order).await.0
    };
    // 8 GB of memory and 100 GB of disk are there.
    let wide = json!({ "name": "大硬盘", "stock": null, "disk_gb": 60, "memory_mb": 1024 });
    let wide = another(&p, wide).await;
    let huge = another(&p, json!({ "stock": null, "memory_mb": 9000 })).await;
    let vast = another(&p, json!({ "stock": null, "disk_gb": 101 })).await;
    for product in [&huge, &vast] {
        assert!(sold_out(product).await);
        assert_eq!(buy(product).await, StatusCode::CONFLICT);
    }
    assert!(!sold_out(&wide).await);
    assert_eq!(buy(&wide).await, StatusCode::CREATED);
    // The order holds its place; a small one still fits next to it, but takes the last address.
    assert!(sold_out(&wide).await);
    assert!(!sold_out(&p.product).await);
    assert_eq!(buy(&p.product).await, StatusCode::CREATED);
    assert!(sold_out(&p.product).await);
    // An hour later the unpaid ones give way.
    p.sql("UPDATE idc.orders SET created_at = created_at - 3700");
    assert!(!sold_out(&wide).await);
    p.agent.world().disk_used = 50;
    p.until("the disk is full", async || sold_out(&wide).await)
        .await;
    assert!(!sold_out(&p.product).await);

    // A day later they are cancelled, but money that comes after all still counts.
    p.sql("UPDATE idc.orders SET created_at = created_at - 90000");
    worker::pass(&p.state).unwrap();
    let orders = p.admin_get("orders").await;
    for order in orders.as_array().unwrap() {
        assert_eq!(order["status"], "cancelled");
    }
    p.confirm(&orders[0]).await;
    p.active().await;
}

#[tokio::test]
async fn money_goes_back_when_an_order_cannot_be_carried_out() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let renew = json!({ "months": 1, "payment_provider": "manual" });
    let path = format!("instances/{id}/renew");
    let (_, order) = p.portal(&p.alice, "POST", &path, renew.clone()).await;
    let no = order["order_no"].as_str().unwrap();
    p.sql("UPDATE idc.instances SET status = 'deleting', retry_at = 99999999999");
    let confirm = format!("orders/{no}/confirm");
    let (status, paid) = p.admin("POST", &confirm, json!({})).await;
    assert_eq!((status, &paid["status"]), (StatusCode::OK, &json!("paid")));
    assert_eq!(paid["problem"], "云主机已删除");

    let retry = format!("orders/{no}/retry");
    let (status, _) = p.admin("POST", &retry, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    p.sql("UPDATE idc.instances SET status = 'active'");
    let (status, done) = p.admin("POST", &retry, json!({})).await;
    assert_eq!((status, &done["problem"]), (StatusCode::OK, &json!("")));

    let refund = format!("orders/{no}/refund");
    let back = json!({ "to_balance": true });
    let (status, _) = p.portal(&p.alice, "POST", &refund, back.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, v) = p.admin("POST", &refund, back.clone()).await;
    assert_eq!((status, &v["status"]), (StatusCode::OK, &json!("refunded")));
    assert_eq!(p.balance().await, 3000);
    let (status, _) = p.admin("POST", &refund, back).await;
    assert_eq!(status, StatusCode::CONFLICT, "once is enough");
    let (status, _) = p.admin("POST", &confirm, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(p.admin_get("orders").await[0]["status"], "refunded");

    // From the balance: at once, or not at all.
    let mut order = p.order();
    order["payment_provider"] = json!("balance");
    order["months"] = json!(12);
    let (status, v) = p.portal(&p.alice, "POST", "orders", order.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
    assert_eq!(p.admin_get("orders").await.as_array().unwrap().len(), 2);
    order["months"] = json!(1);
    let (status, v) = p.portal(&p.alice, "POST", "orders", order).await;
    assert_eq!(
        (status, &v["status"]),
        (StatusCode::CREATED, &json!("paid"))
    );
    assert_eq!(p.balance().await, 0);
    assert_eq!(p.admin_get("instances").await.as_array().unwrap().len(), 2);
    // The first order and the renewal; what the balance paid for came from there.
    let uri = "/api/v1/dashboard";
    let (_, board) = p.call("GET", uri, &p.admin, Value::Null).await;
    assert!(board.to_string().contains(":6000"), "{board}");
}

#[tokio::test]
async fn balances_are_topped_up_and_renew_machines() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let topups = "/api/v1/portal/balance/topups";
    let ask = |cents: i64| json!({ "currency": "CNY", "amount_cents": cents, "payment_provider": "manual" });
    let (status, _) = p.call("POST", topups, &p.alice, ask(5)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, order) = p.call("POST", topups, &p.alice, ask(2000)).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let no = order["order_no"].as_str().unwrap();
    let confirm = format!("/api/v1/balance/topups/{no}/confirm");
    let (status, _) = p.call("POST", &confirm, &p.alice, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for _ in 0..2 {
        let (status, _) = p.call("POST", &confirm, &p.admin, json!({})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(p.balance().await, 2000, "it counts once");
    }

    let options = format!("instances/{id}/options");
    let auto = json!({ "auto_renew": true, "backup_days": 0 });
    let (status, _) = p.portal(&p.alice, "PUT", &options, auto).await;
    assert_eq!(status, StatusCode::OK);
    worker::slow_pass(&p.state).await.unwrap();
    assert_eq!(p.balance().await, 2000, "there is time");
    let end = now() + DAY / 2;
    p.edit(&id, json!({ "expires_at": end })).await;
    worker::slow_pass(&p.state).await.unwrap();
    assert_eq!(p.mine().await["expires_at"], end, "too little money");
    p.give(1500).await;
    worker::slow_pass(&p.state).await.unwrap();
    assert_eq!(p.balance().await, 500);
    assert!(p.mine().await["expires_at"].as_i64().unwrap() > end + 27 * DAY);
    worker::slow_pass(&p.state).await.unwrap();
    assert_eq!(p.balance().await, 500);

    let (_, mine) = p
        .call("GET", "/api/v1/portal/balance", &p.alice, Value::Null)
        .await;
    let kinds: Vec<&str> = mine["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["payment", "adjust", "topup"]);
    assert_eq!(mine["currencies"], json!(["CNY"]));
    assert_eq!(mine["entries"][1]["actor"], "");
}

#[tokio::test]
async fn plans_can_be_paid_from_the_balance() {
    let p = Panel::new().await;
    p.buy().await;
    p.active().await;
    let plan = json!({ "slug": "std", "name": "标准", "price_cents": 1000, "currency": "CNY",
                       "duration_days": 30, "enabled": true, "visible": true,
                       "billing": { "mode": "monthly", "month_options": [1] } });
    let (status, plan) = p
        .call("POST", "/api/v1/subscriptions/plans", &p.admin, plan)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{plan}");
    let order = json!({ "plan_id": plan["id"], "months": 1, "payment_provider": "balance" });
    let uri = "/api/v1/portal/orders";
    let (status, v) = p.call("POST", uri, &p.alice, order.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
    p.give(1700).await;
    let (status, v) = p.call("POST", uri, &p.alice, order).await;
    assert!(status.is_success(), "{v}");
    assert_eq!(v["status"], "paid");
    assert_eq!(p.balance().await, 700);
}

#[tokio::test]
async fn a_machine_deleted_by_hand_is_noticed_and_built_again() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    p.agent.world().vms.clear();
    let seen = async || p.admin_get("instances").await[0].clone();
    p.until("it is not running", async || {
        seen().await["running"] == false
    })
    .await;
    assert_eq!(seen().await["missing"], false, "it may come back");
    p.sql("UPDATE idc.instances SET missing_since = missing_since - 400");
    worker::pass(&p.state).unwrap();
    let gone = seen().await;
    assert_eq!(gone["missing"], true);
    assert!(gone["note"].as_str().unwrap().contains("找不到"), "{gone}");
    let (status, _) = p.act(&id, json!({ "kind": "start" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let retry = format!("instances/{id}/retry");
    let (status, v) = p.admin("POST", &retry, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    p.active().await;
    let back = seen().await;
    assert_eq!(
        (&back["missing"], &back["running"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(back["ips"], json!(["192.0.2.2"]));
}

#[tokio::test]
async fn limits_and_firewall_reach_the_machine() {
    let mut p = Panel::new().await;
    let limits = json!({ "cpu_percent": 50, "disk_iops": 500, "disk_mbps": 100 });
    p.product = another(&p, limits).await;
    let id = p.buy().await;
    p.active().await;
    let spec = |p: &Panel| p.agent.world().vms[&1000].spec.clone();
    assert_eq!(spec(&p).limits.cpu, Some(1.0));
    assert_eq!(spec(&p).limits.disk_iops, Some(500));
    assert!(spec(&p).firewall.block_smtp);

    p.edit(&id, json!({ "cpu_percent": null, "allow_smtp": true }))
        .await;
    p.until("both changed", async || {
        spec(&p).limits.cpu.is_none() && !spec(&p).firewall.block_smtp
    })
    .await;
    p.active().await;
    let path = format!("instances/{id}/firewall");
    let rules = |ports: &str| {
        json!({ "closed": true, "rules": [
            { "accept": true, "proto": "tcp", "ports": ports, "source": "198.51.100.0/24" },
            { "accept": true, "proto": "icmp" },
        ] })
    };
    for bad in ["0", "a", "9:8", "70000", "1,,2", "+5"] {
        let (status, _) = p.portal(&p.alice, "PUT", &path, rules(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let bob = p.register("bob").await;
    let (status, _) = p.portal(&bob, "PUT", &path, rules("22")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, v) = p.portal(&p.alice, "PUT", &path, rules("22,80:90")).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    p.until("it is closed", async || spec(&p).firewall.closed)
        .await;
    let rule = Rule {
        accept: true,
        proto: Proto::Tcp,
        ports: Some("22,80:90".into()),
        source: Some("198.51.100.0/24".parse().unwrap()),
    };
    assert_eq!(spec(&p).firewall.rules[0], rule);
    p.active().await;
    let jobs = p.admin_get(&format!("instances/{id}/jobs")).await;
    let count = jobs.as_array().unwrap().len();
    worker::pass(&p.state).unwrap();
    let jobs = p.admin_get(&format!("instances/{id}/jobs")).await;
    assert_eq!(jobs.as_array().unwrap().len(), count, "{jobs}");

    // An agent of the first release is not asked for what it cannot do, until it is replaced.
    p.agent.unplug();
    p.offline().await;
    p.agent.world().old = true;
    p.plug_in().await;
    p.until("it says what it can", async || {
        p.admin_get("clusters").await[0]["features"] == json!([])
    })
    .await;
    p.edit(&id, json!({ "cpu_percent": 10 })).await;
    worker::pass(&p.state).unwrap();
    assert_eq!(spec(&p).limits.cpu, None);
    let (status, _) = p.portal(&p.alice, "PUT", &path, rules("22")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    p.agent.unplug();
    p.offline().await;
    p.agent.world().old = false;
    p.plug_in().await;
    p.until("it can", async || {
        p.admin_get("clusters").await[0]["features"] != json!([])
    })
    .await;
    worker::pass(&p.state).unwrap();
    p.until("it follows", async || spec(&p).limits.cpu == Some(0.2))
        .await;
}

async fn save_cluster(p: &Panel, change: Value) {
    let mut cluster = p.admin_get("clusters").await[0].clone();
    for (k, v) in change.as_object().unwrap() {
        cluster[k] = v.clone();
    }
    let path = format!("clusters/{}", p.cluster);
    let (status, v) = p.admin("PUT", &path, cluster).await;
    assert_eq!(status, StatusCode::OK, "{v}");
}

#[tokio::test]
async fn backups_rescue_and_moving_house() {
    let mut p = Panel::new().await;
    p.product = another(&p, json!({ "backup_limit": 2 })).await;
    let id = p.buy().await;
    p.active().await;
    let backup = json!({ "kind": "create_backup" });
    assert_eq!(p.mine().await["can"], json!(["firewall"]));
    let (status, _) = p.act(&id, backup.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "there is no place for it");
    let places = json!({ "backup_storage": "backup", "rescue_iso": "local:iso/rescue.iso" });
    save_cluster(&p, places).await;
    let can = json!(["firewall", "backups", "rescue"]);
    assert_eq!(p.mine().await["can"], can);
    p.acted(&id, backup.clone()).await;
    p.acted(&id, backup.clone()).await;
    let (status, _) = p.act(&id, backup.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "two were paid for");
    let first = p.mine().await["backups"][0]["id"].clone();
    let with = |kind: &str, backup: &Value| json!({ "kind": kind, "id": backup });
    let (status, _) = p.act(&id, with("restore_backup", &json!("backup:x"))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    p.acted(&id, json!({ "kind": "create_snapshot", "name": "later" }))
        .await;
    assert_eq!(p.mine().await["snapshots"][0]["name"], "later");
    p.acted(&id, with("restore_backup", &first)).await;
    assert_eq!(p.mine().await["snapshots"], json!([]));
    p.acted(&id, with("delete_backup", &first)).await;
    assert_eq!(p.mine().await["backups"].as_array().unwrap().len(), 1);

    // By itself: the first one at once, the next a day later; the oldest makes room.
    let options = format!("instances/{id}/options");
    let daily = json!({ "auto_renew": false, "backup_days": 1 });
    let (status, _) = p.portal(&p.alice, "PUT", &options, daily).await;
    assert_eq!(status, StatusCode::OK);
    let last = async |n: i64| p.mine().await["backups"][1]["created_at"] == n;
    p.until("there is one", async || last(3).await).await;
    p.active().await;
    worker::pass(&p.state).unwrap();
    assert!(last(3).await);
    p.sql("UPDATE idc.instances SET backup_at = backup_at - 86400");
    worker::pass(&p.state).unwrap();
    p.until("there is another", async || last(4).await).await;
    p.active().await;
    assert_eq!(p.mine().await["backups"].as_array().unwrap().len(), 2);

    p.acted(&id, json!({ "kind": "start_rescue" })).await;
    assert_eq!(p.mine().await["rescue"], true);
    let (status, _) = p.act(&id, with("restore_backup", &first)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    p.acted(&id, json!({ "kind": "end_rescue" })).await;
    assert_eq!(p.mine().await["rescue"], false);

    let path = format!("instances/{id}/migrate");
    for wrong in ["pve1", "pve9"] {
        let (status, _) = p.admin("POST", &path, json!({ "node": wrong })).await;
        assert!(status.is_client_error(), "{wrong}");
    }
    let (status, v) = p.admin("POST", &path, json!({ "node": "pve3" })).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    p.until("it moved", async || {
        p.admin_get("instances").await[0]["node"] == "pve3"
    })
    .await;
}

#[tokio::test]
async fn addresses_change_hands_after_a_rest() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let base = format!("instances/{id}/addresses");
    let mine = async || p.mine().await["addresses"].clone();
    let network = || p.agent.world().vms[&1000].spec.network.clone();
    let add = json!({ "pool_id": p.pool });
    let (status, v) = p.admin("POST", &base, add.clone()).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    p.until("it is there", async || network().extra_ips.len() == 1)
        .await;
    p.active().await;
    let (status, _) = p.admin("POST", &base, add.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "none is left");

    let (own, extra) = (mine().await[0]["id"].clone(), mine().await[1]["id"].clone());
    let (status, _) = p
        .admin("DELETE", &format!("{base}/{own}"), Value::Null)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = p
        .admin("DELETE", &format!("{base}/{extra}"), Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    p.until("it is gone", async || network().extra_ips.is_empty())
        .await;
    p.active().await;
    // It rests for a day, unless an administrator picks it.
    let (status, _) = p.admin("POST", &base, add).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let list = p.admin_get(&format!("pools/{}/addresses", p.pool)).await;
    assert!(list[1]["rests_until"].as_i64().unwrap() > now() + DAY - 60);
    let replace = format!("{base}/{own}/replace");
    let (status, v) = p
        .admin("POST", &replace, json!({ "address_id": extra }))
        .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    p.until("it has the other", async || {
        network().ipv4.unwrap().address.to_string() == "192.0.2.3/24"
    })
    .await;
    assert_eq!(p.mine().await["ips"], json!(["192.0.2.3"]));
}

#[tokio::test]
async fn machines_share_an_address_by_ports() {
    let mut p = Panel::new().await;
    let pool = |addresses: &str, ports: i64| {
        json!({
            "cluster_id": p.cluster, "name": "nat", "bridge": "vmbr0", "vlan": null,
            "network": "10.0.0.0/24", "gateway": "10.0.0.1", "addresses": addresses,
            "nat": { "ip": "203.0.113.5", "first_port": 60000, "ports": ports },
        })
    };
    let (status, _) = p
        .admin("POST", "pools", pool("10.0.0.2-10.0.0.9", 1000))
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "that many ports there are not"
    );
    let nat = p.create("pools", pool("10.0.0.2-10.0.0.4", 20)).await;
    p.product = another(&p, json!({ "ipv4_pool_id": nat })).await;
    let (_, store) = p.portal(&p.alice, "GET", "store", Value::Null).await;
    assert_eq!(store["products"][1]["nat_ports"], 20);
    p.buy().await;
    p.active().await;
    let shared = json!({ "ip": "203.0.113.5", "first": 60000, "last": 60019 });
    assert_eq!(p.mine().await["addresses"][0]["nat"], shared);
    let script = p.admin_get(&format!("pools/{nat}/nat")).await["script"].clone();
    let line = "tcp dport 60020 dnat to 10.0.0.3:22";
    assert!(script.as_str().unwrap().contains(line), "{script}");
    let path = format!("pools/{nat}");
    let (status, _) = p.admin("PUT", &path, pool("", 30)).await;
    assert_eq!(status, StatusCode::CONFLICT, "somebody uses these");
}

#[tokio::test]
async fn containers_and_windows() {
    let mut p = Panel::new().await;
    let image = json!({ "name": "CT", "template": "local:vztmpl/debian-12.tar.zst",
                        "login": "root", "container": true });
    let ct_image = p.create("images", image).await;
    let image = json!({ "name": "Windows", "template": "windows-2025",
                        "login": "Administrator", "windows": true });
    let win_image = p.create("images", image).await;
    let ct = another(&p, json!({ "container": true, "memory_mb": 512 })).await;
    let mut order = p.order();
    order["product_id"] = ct.clone();
    let (status, _) = p.portal(&p.alice, "POST", "orders", order).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not with that system");

    let vm = std::mem::replace(&mut p.product, ct);
    let debian = std::mem::replace(&mut p.image, ct_image);
    let id = p.buy().await;
    p.active().await;
    assert!(p.agent.world().vms[&1000].spec.container);
    let password = json!({ "kind": "set_password", "password": "Abcdef123" });
    let (status, _) = p.act(&id, password).await;
    assert_eq!(status, StatusCode::CONFLICT);
    p.admin("DELETE", &format!("instances/{id}"), Value::Null)
        .await;
    p.until("it is gone", async || p.mine().await.is_null())
        .await;

    (p.product, p.image) = (vm, win_image);
    let id = p.buy().await;
    p.active().await;
    let mine = p.mine().await;
    assert_eq!(
        (&mine["windows"], &mine["login"]),
        (&json!(true), &json!("Administrator"))
    );
    let set = |password: &str| json!({ "kind": "set_password", "password": password });
    assert_eq!(
        p.act(&id, set("alllower1")).await.0,
        StatusCode::BAD_REQUEST
    );
    p.acted(&id, set("Upper-and-1")).await;
    p.acted(&id, json!({ "kind": "reinstall", "image_id": debian }))
        .await;
    p.active().await;
    assert_eq!(p.mine().await["windows"], false);
}

#[tokio::test]
async fn more_traffic_lasts_until_the_month_is_over() {
    let mut p = Panel::new().await;
    let packs = json!([{ "gb": 5, "price_cents": 500 }, { "gb": 1, "price_cents": 200 }]);
    p.product = another(&p, json!({ "packs": packs })).await;
    let id = p.buy().await;
    p.active().await;
    p.agent.world().vms.get_mut(&1000).unwrap().rx = 3 << 30;
    let rate = || p.agent.world().vms[&1000].spec.network.rate_mbps.unwrap();
    p.until("it is slow", async || rate() == 1).await;
    p.active().await;
    let path = format!("instances/{id}/traffic");
    let ask = |gb: i64| json!({ "gb": gb, "payment_provider": "manual" });
    let (status, _) = p.portal(&p.alice, "POST", &path, ask(7)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, order) = p.portal(&p.alice, "POST", &path, ask(5)).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    p.confirm(&order).await;
    p.until("it is fast", async || rate() == 100).await;
    assert_eq!(p.mine().await["bonus_gb"], 5);
    p.sql("UPDATE idc.instances SET traffic_reset_at = 5");
    worker::pass(&p.state).unwrap();
    let mine = p.mine().await;
    assert_eq!(
        (&mine["bonus_gb"], &mine["traffic_used"]),
        (&json!(0), &json!(0))
    );
}

#[tokio::test]
async fn the_agent_is_replaced_from_the_panel() {
    let releases = axum::Router::new()
        .route(
            "/latest",
            get(async || Redirect::to("/releases/tag/v0.3.0")),
        )
        .route("/releases/tag/{version}", get(async || "a release"));
    let url = serve(releases).await + "/latest";
    let mut p = Panel::with(|state| state.idc.agents = AgentReleases::at(&url)).await;
    let (status, v) = p.admin("POST", "releases/check", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(p.admin_get("clusters").await[0]["update"], "v0.3.0");
    let path = format!("clusters/{}/upgrade", p.cluster);
    let (status, v) = p.admin("POST", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    p.until("the agent was told", async || {
        p.agent.world().upgrade_to.as_deref() == Some("v0.3.0")
    })
    .await;
    let under_way = json!({ "version": "v0.3.0", "stuck": false });
    assert_eq!(p.admin_get("clusters").await[0]["upgrade"], under_way);
    p.agent.unplug();
    p.offline().await;
    p.agent.world().version = Some("0.3.0".into());
    p.plug_in().await;
    p.until("the new one is there", async || {
        let c = p.admin_get("clusters").await[0].clone();
        c["upgrade"].is_null() && c["update"].is_null()
    })
    .await;
}

#[tokio::test]
async fn addresses_get_names() {
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let log = asked.clone();
    let zones = json!([{ "name": "2.0.192.in-addr.arpa." }, { "name": "example.com." }]);
    let change = async move |headers: http::HeaderMap, body: String| {
        if headers["x-api-key"] != "secret" {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        log.lock()
            .unwrap()
            .push(serde_json::from_str(&body).unwrap());
        StatusCode::NO_CONTENT.into_response()
    };
    let base = "/api/v1/servers/localhost/zones";
    let app = axum::Router::new()
        .route(base, get(async move || axum::Json(zones)))
        .route(
            &format!("{base}/2.0.192.in-addr.arpa."),
            axum::routing::patch(change),
        );
    let url = serve(app).await;
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let ip = p.mine().await["addresses"][0]["id"].clone();
    let path = format!("instances/{id}/addresses/{ip}/rdns");
    let name = |name: &str| json!({ "name": name });
    let (status, _) = p
        .portal(&p.alice, "PUT", &path, name("mail.example.com"))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "it is not set up");
    let settings = |url: &str, key: &str| json!({ "url": url, "key": key });
    let (status, _) = p
        .admin("PUT", "settings/rdns", settings(&url, "secret"))
        .await;
    assert_eq!(status, StatusCode::OK);
    // The key stays where it was, and does not follow to another server.
    let shown = p.admin_get("settings/rdns").await;
    assert_eq!(shown, json!({ "url": url, "key_set": true }));
    let elsewhere = settings("http://127.0.0.1:1", "");
    let (status, _) = p.admin("PUT", "settings/rdns", elsewhere).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = p.portal(&p.alice, "PUT", &path, name("no dots")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let bob = p.register("bob").await;
    let (status, _) = p.portal(&bob, "PUT", &path, name("a.example.com")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, v) = p
        .portal(&p.alice, "PUT", &path, name("mail.example.com"))
        .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let mine = p.mine().await;
    assert_eq!(mine["addresses"][0]["rdns"], "mail.example.com");
    {
        let asked = asked.lock().unwrap();
        let set = &asked[0]["rrsets"][0];
        assert_eq!(set["name"], "2.2.0.192.in-addr.arpa.");
        assert_eq!(set["records"][0]["content"], "mail.example.com.");
    }
    // It goes with the machine.
    p.admin("DELETE", &format!("instances/{id}"), Value::Null)
        .await;
    p.until("it is gone", async || p.mine().await.is_null())
        .await;
    worker::slow_pass(&p.state).await.unwrap();
    let last = asked.lock().unwrap().last().unwrap()["rrsets"][0].clone();
    assert_eq!(last["changetype"], "DELETE");
    tokio::time::sleep(Duration::from_millis(1)).await;
}
