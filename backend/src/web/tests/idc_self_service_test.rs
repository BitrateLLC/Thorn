//! What customers settle themselves, and what keeps a cluster in order: further addresses,
//! private networks, paying by the hour, keys for programs, nodes under maintenance, and
//! machines that are too busy or get a new owner.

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
use thorn_web::modules::idc::worker;

const OK: StatusCode = StatusCode::OK;
const CREATED: StatusCode = StatusCode::CREATED;
const CONFLICT: StatusCode = StatusCode::CONFLICT;

async fn save_cluster(p: &Panel, change: Value) -> (StatusCode, Value) {
    let mut cluster = p.admin_get("clusters").await[0].clone();
    for (k, v) in change.as_object().unwrap() {
        cluster[k] = v.clone();
    }
    p.admin("PUT", &format!("clusters/{}", p.cluster), cluster)
        .await
}

async fn alice(p: &Panel, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
    p.portal(&p.alice, method, path, body).await
}

/// One more machine for alice; the panel hands it over at once.
async fn give_machine(p: &Panel, name: &str) -> String {
    let order = {
        let mut order = p.order();
        order["name"] = json!(name);
        order
    };
    let (status, order) = alice(p, "POST", "orders", order).await;
    assert_eq!(status, CREATED, "{order}");
    let id = p.confirm(&order).await;
    settled(p, &id).await;
    id
}

async fn instance(p: &Panel, id: &str) -> Value {
    let list = p.admin_get("instances").await;
    let mut list = list.as_array().unwrap().iter();
    list.find(|i| i["id"] == id).cloned().unwrap_or_default()
}

/// Everything that was to be done to it is done.
async fn settled(p: &Panel, id: &str) {
    p.until("the machine is as it should be", async || {
        let i = instance(p, id).await;
        i["status"] == "active" && i["job"]["state"] == "succeeded"
    })
    .await;
}

#[tokio::test]
async fn further_addresses_are_sold_and_changed() {
    let mut p = Panel::new().await;
    let offer = json!({ "price_cents": 600, "max": 1, "replace_cents": 0 });
    p.product = another(&p, json!({ "addresses": offer })).await;
    let id = p.buy().await;
    p.active().await;
    assert_eq!(p.mine().await["address_offer"], offer);
    let path = format!("instances/{id}/addresses");
    let (status, quote) = alice(&p, "POST", &format!("{path}/quote"), Value::Null).await;
    assert_eq!(status, OK, "{quote}");
    assert_eq!(quote["price_cents"], 600);
    assert_eq!(quote["monthly_cents"], 3600);
    let amount = quote["amount_cents"].as_i64().unwrap();
    assert!((590..=640).contains(&amount), "a month is left: {amount}");

    let pay = json!({ "payment_provider": "manual" });
    let (status, order) = alice(&p, "POST", &path, pay.clone()).await;
    assert_eq!(status, CREATED, "{order}");
    assert_eq!(order["kind"], "address");
    let renew = json!({ "months": 1, "payment_provider": "manual" });
    let (status, _) = alice(&p, "POST", &format!("instances/{id}/renew"), renew).await;
    assert_eq!(status, CONFLICT, "its price is about to change");
    p.confirm(&order).await;
    settled(&p, &id).await;
    let ips = p.agent.world().vms[&1000].spec.network.extra_ips.len();
    assert_eq!(ips, 1);
    let mine = p.mine().await;
    assert_eq!(mine["monthly_cents"], 3600);
    let (status, _) = alice(&p, "POST", &path, pay.clone()).await;
    assert_eq!(status, CONFLICT, "one is the most");

    // The pool has just these two, so there is nothing to change to.
    let addresses = instance(&p, &id).await["addresses"].clone();
    let extra = addresses
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["extra"] == true);
    let extra = extra.unwrap();
    assert_eq!(extra["price_cents"], 600);
    let main = &addresses
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["extra"] == false);
    let main = main.unwrap()["id"].clone();
    let change = format!("{path}/{main}/replace");
    let (status, _) = alice(&p, "POST", &change, pay.clone()).await;
    assert_eq!(status, CONFLICT);

    let (status, v) = alice(
        &p,
        "DELETE",
        &format!("{path}/{}", extra["id"]),
        Value::Null,
    )
    .await;
    assert_eq!(status, OK, "{v}");
    settled(&p, &id).await;
    assert_eq!(p.mine().await["monthly_cents"], 3000, "it costs no more");
    let (status, _) = alice(&p, "DELETE", &format!("{path}/{main}"), Value::Null).await;
    assert_eq!(status, CONFLICT, "that one belongs to it");

    // Free of charge, but not all the time. What was given back rests for a while first.
    let (status, _) = alice(&p, "POST", &change, pay.clone()).await;
    assert_eq!(status, CONFLICT);
    p.sql("UPDATE idc.ips SET released_at = NULL");
    let before = p.mine().await["ips"][0].clone();
    let (status, order) = alice(&p, "POST", &change, pay.clone()).await;
    assert_eq!(status, CREATED, "{order}");
    assert_eq!(order["status"], "paid", "there was nothing to pay");
    settled(&p, &id).await;
    let after = p.mine().await["ips"][0].clone();
    assert_ne!(before, after);
    let sent = p.agent.world().vms[&1000].spec.network.ipv4.clone();
    assert_eq!(json!(sent.unwrap().address.addr.to_string()), after);
    let id_now = instance(&p, &id).await["addresses"][0]["id"].clone();
    let (status, _) = alice(&p, "POST", &format!("{path}/{id_now}/replace"), pay.clone()).await;
    assert_eq!(status, CONFLICT, "once a day");

    // Nobody else gets at it.
    let bob = p.register("bob").await;
    let (status, _) = p.portal(&bob, "POST", &path, pay).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_address_that_is_gone_when_it_is_paid_is_not_handed_over() {
    let mut p = Panel::new().await;
    let offer = json!({ "price_cents": 600, "max": 2, "replace_cents": null });
    p.product = another(&p, json!({ "addresses": offer })).await;
    let id = p.buy().await;
    p.active().await;
    let pay = json!({ "payment_provider": "manual" });
    let (_, order) = alice(&p, "POST", &format!("instances/{id}/addresses"), pay).await;
    give_machine(&p, "web-2").await;
    let path = format!("orders/{}/confirm", order["order_no"].as_str().unwrap());
    let (status, v) = p.admin("POST", &path, json!({})).await;
    assert_eq!(status, OK, "{v}");
    assert_ne!(
        v["problem"],
        Value::Null,
        "an administrator has to look: {v}"
    );
    assert_eq!(instance(&p, &id).await["monthly_cents"], 3000);
}

#[tokio::test]
async fn machines_of_one_customer_share_a_private_network() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let path = format!("instances/{id}/private");
    let on = json!({ "on": true });
    let (status, _) = alice(&p, "PUT", &path, on.clone()).await;
    assert_eq!(status, CONFLICT, "the cluster has none");
    let range = |first: i64, last: i64| json!({ "private": { "bridge": "vmbr0", "first_vlan": first, "last_vlan": last } });
    let (status, _) = save_cluster(&p, range(20, 30)).await;
    assert_eq!(status, CONFLICT, "a pool uses 20");
    let (status, _) = save_cluster(&p, range(0, 30)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, v) = save_cluster(&p, range(2000, 2001)).await;
    assert_eq!(status, OK, "{v}");
    let pool = json!({
        "cluster_id": p.cluster, "name": "late", "bridge": "vmbr0", "vlan": 2001,
        "network": "198.51.100.0/24", "gateway": "198.51.100.1", "nameservers": [],
        "addresses": "198.51.100.2",
    });
    let (status, _) = p.admin("POST", "pools", pool).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let can = p.mine().await["can"].clone();
    assert!(can.as_array().unwrap().contains(&json!("private")), "{can}");
    let (status, v) = alice(&p, "PUT", &path, on.clone()).await;
    assert_eq!(status, OK, "{v}");
    settled(&p, &id).await;
    let card = |vmid: u32| p.agent.world().vms[&vmid].spec.network.private.clone();
    let first = card(1000).unwrap();
    assert_eq!((first.bridge.as_str(), first.vlan), ("vmbr0", 2000));
    assert_eq!(first.address.to_string(), "10.66.0.2/24");
    assert_eq!(p.mine().await["private_ip"], "10.66.0.2");

    // Another machine of hers joins; one of somebody else gets a network of their own.
    let second = give_machine(&p, "web-2").await;
    let (status, _) = alice(
        &p,
        "PUT",
        &format!("instances/{second}/private"),
        on.clone(),
    )
    .await;
    assert_eq!(status, OK);
    settled(&p, &second).await;
    let other = card(1001).unwrap();
    assert_eq!(other.vlan, 2000);
    assert_eq!(other.address.to_string(), "10.66.0.3/24");
    p.register("bob").await;
    let owner = json!({ "username": "bob" });
    let give = format!("instances/{second}/owner");
    let (status, _) = p.admin("PUT", &give, owner.clone()).await;
    assert_eq!(status, CONFLICT, "it would take bob into her network");
    let (status, v) = save_cluster(&p, json!({ "private": null })).await;
    assert_eq!(status, CONFLICT, "{v}");

    let off = json!({ "on": false });
    alice(&p, "PUT", &format!("instances/{second}/private"), off).await;
    settled(&p, &second).await;
    assert!(card(1001).is_none());
    let (status, v) = p.admin("PUT", &give, owner).await;
    assert_eq!(status, OK, "{v}");
    let (status, v) = p
        .admin("PUT", &format!("instances/{second}/private"), on)
        .await;
    assert_eq!(status, OK, "{v}");
    settled(&p, &second).await;
    let bobs = card(1001).unwrap();
    assert_eq!(bobs.vlan, 2001, "a network of its own");
    assert_eq!(bobs.address.to_string(), "10.66.0.2/24");
}

#[tokio::test]
async fn a_machine_gets_a_new_owner() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let bob = p.register("bob").await;
    let renew = json!({ "months": 1, "payment_provider": "manual" });
    let (status, order) = alice(&p, "POST", &format!("instances/{id}/renew"), renew).await;
    assert_eq!(status, CREATED);
    let path = format!("instances/{id}/owner");
    let to = |name: &str| json!({ "username": name });
    let (status, _) = p.admin("PUT", &path, to("nobody")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = p.admin("PUT", &path, to("alice")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, v) = p.admin("PUT", &path, to("bob")).await;
    assert_eq!(status, OK, "{v}");
    assert_eq!(p.mine().await, Value::Null);
    let (_, list) = p.portal(&bob, "GET", "instances", Value::Null).await;
    assert_eq!(list[0]["id"], id);
    assert_eq!(list[0]["auto_renew"], false);
    let (_, orders) = alice(&p, "GET", "orders", Value::Null).await;
    let orders = orders.as_array().unwrap();
    let hers = orders.iter().find(|o| o["order_no"] == order["order_no"]);
    assert_eq!(hers.unwrap()["status"], "cancelled");
}

#[tokio::test]
async fn a_node_is_emptied_for_maintenance() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let path = format!("clusters/{}/nodes/pve1/rest", p.cluster);
    let (status, _) = p
        .admin(
            "PUT",
            &format!("clusters/{}/nodes/pve7/rest", p.cluster),
            json!({ "resting": true }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let resting = async || p.admin_get("clusters").await[0]["resting"][0].clone();

    // It does not work out, and is not tried over and over.
    p.agent.world().fixed.insert(1000);
    let empty = json!({ "resting": true, "emptying": true });
    let (status, v) = p.admin("PUT", &path, empty.clone()).await;
    assert_eq!(status, OK, "{v}");
    p.until("it is stuck", async || {
        resting().await["stuck"][0]["id"] == id
    })
    .await;
    assert_eq!(resting().await["left"], 1);
    worker::pass(&p.state).unwrap();
    let job = instance(&p, &id).await["job"].clone();
    assert_eq!(job["state"], "failed", "no second try: {job}");

    p.agent.world().fixed.clear();
    let (status, _) = p.admin("PUT", &path, empty).await;
    assert_eq!(status, OK);
    p.until("the node is empty", async || {
        let rest = resting().await;
        rest["left"] == 0 && rest["stuck"] == json!([])
    })
    .await;
    assert_eq!(instance(&p, &id).await["node"], "pve3");

    // The only template is on the node that rests, so nothing can be built.
    settled(&p, &id).await;
    let (_, store) = alice(&p, "GET", "store", Value::Null).await;
    assert_eq!(store["products"][0]["sold_out"], true, "{store}");
    let back = json!({ "node": "pve1" });
    let migrate = format!("instances/{id}/migrate");
    let (status, _) = p.admin("POST", &migrate, back.clone()).await;
    assert_eq!(status, CONFLICT);
    let (status, _) = p.admin("PUT", &path, json!({ "resting": false })).await;
    assert_eq!(status, OK);
    assert_eq!(resting().await, Value::Null);
    let (status, v) = p.admin("POST", &migrate, back).await;
    assert_eq!(status, OK, "{v}");
}

#[tokio::test]
async fn too_busy_machines_are_slowed_down() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let mut settings = p.admin_get("settings").await;
    for (key, value) in [
        ("abuse_cpu_percent", json!(90)),
        ("abuse_slow", json!(true)),
        ("abuse_slow_cpu_percent", json!(25)),
    ] {
        settings[key] = value;
    }
    p.settings(settings.clone()).await;
    settings["abuse_minutes"] = json!(1);
    let (status, _) = p.admin("PUT", "settings", settings.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Nobody waits for an hour here.
    settings["abuse_minutes"] = json!(0);
    p.sql(&format!(
        "UPDATE system_settings SET value = '{settings}' WHERE key = 'idc'"
    ));
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert_eq!(instance(&p, &id).await["abuse"], Value::Null, "half busy");
    p.agent.world().busy = true;
    let cpu = || p.agent.world().vms[&1000].spec.limits.cpu;
    p.until("it is slowed", async || cpu() == Some(0.5)).await;
    assert_eq!(p.mine().await["slowed"], true);
    assert_eq!(p.mine().await["abuse"], Value::Null, "that is not for her");
    let abuse = instance(&p, &id).await["abuse"].clone();
    assert_eq!(
        (&abuse["cpu"], &abuse["traffic"]),
        (&json!(true), &json!(false))
    );

    // It stays so until somebody decides, who may also let it be busy.
    let (status, _) = p.edit(&id, json!({ "abuse_exempt": true })).await;
    assert_eq!(status, OK);
    assert_eq!(cpu(), Some(0.5));
    let slow = format!("instances/{id}/slow");
    let (status, v) = p.admin("PUT", &slow, json!({ "slowed": false })).await;
    assert_eq!(status, OK, "{v}");
    p.until("it is free again", async || cpu().is_none()).await;
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    assert_eq!(instance(&p, &id).await["abuse"], Value::Null);

    // By hand, both at once.
    let (status, _) = p.admin("PUT", &slow, json!({ "slowed": true })).await;
    assert_eq!(status, OK);
    p.until("both are slow", async || {
        let world = p.agent.world();
        let spec = &world.vms[&1000].spec;
        spec.limits.cpu == Some(0.5) && spec.network.rate_mbps != Some(100)
    })
    .await;
}

#[tokio::test]
async fn customers_start_from_the_discs_on_offer() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let arch = json!({ "id": "local:iso/arch.iso", "name": "Arch" });
    let gone = json!({ "id": "local:iso/gone.iso", "name": "Gone" });
    let (status, v) = save_cluster(&p, json!({ "isos": [arch, gone] })).await;
    assert_eq!(status, OK, "{v}");
    assert_eq!(p.mine().await["isos"], json!([arch]), "what there is");
    let start = |iso: &str| json!({ "kind": "start_rescue", "iso": iso });
    for iso in ["local:iso/rescue.iso", "local:iso/gone.iso"] {
        let (status, _) = p.act(&id, start(iso)).await;
        assert_eq!(status, CONFLICT, "{iso} is not on offer");
    }
    let (status, _) = p.act(&id, json!({ "kind": "start_rescue" })).await;
    assert_eq!(status, CONFLICT, "there is no rescue system");
    p.acted(&id, start("local:iso/arch.iso")).await;
    assert_eq!(p.mine().await["rescue"], true);
    p.acted(&id, json!({ "kind": "end_rescue" })).await;
    assert_eq!(p.mine().await["rescue"], false);
}

/// Alice has money, through a machine that is gone again.
async fn hourly_panel(cents: i64) -> Panel {
    let mut p = Panel::new().await;
    p.product = another(&p, json!({ "hourly_cents": 10 })).await;
    let users = p
        .call("GET", "/api/v1/users", &p.admin, Value::Null)
        .await
        .1;
    let list = users.as_array().or(users["items"].as_array()).unwrap();
    let alice = list.iter().find(|u| u["username"] == "alice").unwrap();
    let gift = json!({ "currency": "cny", "cents": cents, "note": "gift" });
    let uri = format!("/api/v1/balance/users/{}", alice["id"]);
    let (status, v) = p.call("POST", &uri, &p.admin, gift).await;
    assert_eq!(status, OK, "{v}");
    p
}

fn hourly(p: &Panel) -> Value {
    let mut order = p.order();
    order["hourly"] = json!(true);
    order["months"] = json!(0);
    order
}

#[tokio::test]
async fn machines_are_paid_by_the_hour() {
    let p = hourly_panel(600).await;
    let (status, order) = alice(&p, "POST", "orders", hourly(&p)).await;
    assert_eq!(status, CREATED, "{order}");
    assert_eq!(order["status"], "paid", "from the balance, at once");
    assert_eq!(p.balance().await, 360);
    p.active().await;
    let mine = p.mine().await;
    let id = mine["id"].as_str().unwrap().to_string();
    assert_eq!(mine["hourly_cents"], 10);
    let end = async || p.mine().await["expires_at"].as_i64().unwrap();
    assert!((end().await - now() - DAY).abs() < 60);
    worker::pass(&p.state).unwrap();
    assert_eq!(p.balance().await, 360, "there is time");

    // The day is nearly over.
    let soon = now() + 600;
    p.sql(&format!("UPDATE idc.instances SET expires_at = {soon}"));
    worker::pass(&p.state).unwrap();
    assert_eq!(p.balance().await, 120);
    assert_eq!(end().await, soon + DAY);
    worker::pass(&p.state).unwrap();
    assert_eq!(p.balance().await, 120, "only once");

    // For half a day it is still enough, then it stops, and goes on with new money.
    p.sql(&format!("UPDATE idc.instances SET expires_at = {soon}"));
    worker::pass(&p.state).unwrap();
    assert_eq!(p.balance().await, 0);
    assert_eq!(end().await, soon + DAY / 2);
    let over = now() - 60;
    p.sql(&format!("UPDATE idc.instances SET expires_at = {over}"));
    worker::pass(&p.state).unwrap();
    p.until("it stops", async || !p.runs()).await;
    settled(&p, &id).await;
    p.give(1000).await;
    worker::pass(&p.state).unwrap();
    p.until("it goes on", async || p.runs()).await;
    settled(&p, &id).await;
    assert_eq!(p.balance().await, 760);
    assert!(
        (end().await - now() - DAY).abs() < 60,
        "not for the time off"
    );

    // Whoever deletes it gets back what is left of the day.
    p.sql("UPDATE idc.instances SET expires_at = expires_at - 120");
    let gone = format!("instances/{id}");
    let bob = p.register("bob").await;
    let (status, _) = p.portal(&bob, "DELETE", &gone, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, v) = alice(&p, "DELETE", &gone, Value::Null).await;
    assert_eq!(status, OK, "{v}");
    assert_eq!(p.balance().await, 990, "23 whole hours");
    p.until("it is gone", async || p.mine().await.is_null())
        .await;
    assert_eq!(p.balance().await, 990);
}

#[tokio::test]
async fn paying_by_the_hour_has_its_rules() {
    let p = hourly_panel(300).await;
    let mut dear = hourly(&p);
    dear["coupon_code"] = json!("NONE");
    let (status, v) = alice(&p, "POST", "orders", dear).await;
    assert_eq!(status, CREATED, "codes do not count here: {v}");
    let (status, _) = alice(&p, "POST", "orders", hourly(&p)).await;
    assert_ne!(status, CREATED, "60 is no day");
    p.active().await;
    let id = p.mine().await["id"].as_str().unwrap().to_string();

    // A bigger one has to have a price an hour too.
    let (status, v) = alice(&p, "GET", &format!("instances/{id}/upgrades"), Value::Null).await;
    assert_eq!(status, OK);
    assert_eq!(v, json!([]));
    let bigger = json!({ "name": "大型", "cores": 4, "price_cents": 6000 });
    another(&p, bigger.clone()).await;
    let mut bigger = bigger;
    bigger["hourly_cents"] = json!(12);
    let product = another(&p, bigger).await;
    let (_, v) = alice(&p, "GET", &format!("instances/{id}/upgrades"), Value::Null).await;
    assert_eq!(v.as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v[0]["hourly_cents"], 12);
    assert_eq!(v[0]["amount_cents"], 48);
    let up = json!({ "product_id": product, "payment_provider": "balance" });
    let (status, v) = alice(&p, "POST", &format!("instances/{id}/upgrades"), up).await;
    assert_eq!(status, CREATED, "{v}");
    settled(&p, &id).await;
    assert_eq!(p.mine().await["hourly_cents"], 12);
    assert_eq!(p.balance().await, 12);

    // Saving the page of an administrator does not move its end.
    let end = p.mine().await["expires_at"].clone();
    let (status, _) = p.edit(&id, json!({ "expires_at": null })).await;
    assert_eq!(status, OK);
    assert_eq!(p.mine().await["expires_at"], end);
    assert_eq!(p.mine().await["hourly_cents"], 12);

    // With a term it is a machine like any other, which nobody deletes by mistake.
    let renew = json!({ "months": 1, "payment_provider": "manual" });
    let (status, order) = alice(&p, "POST", &format!("instances/{id}/renew"), renew).await;
    assert_eq!(status, CREATED, "{order}");
    assert_eq!(order["amount_cents"], 6000);
    p.confirm(&order).await;
    assert_eq!(p.mine().await["hourly_cents"], Value::Null);
    let (status, _) = alice(&p, "DELETE", &format!("instances/{id}"), Value::Null).await;
    assert_eq!(status, CONFLICT);
}

#[tokio::test]
async fn programs_get_keys() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    let make = async |read_only: bool| {
        let req = json!({ "name": "script", "read_only": read_only });
        let (status, v) = alice(&p, "POST", "keys", req).await;
        assert_eq!(status, CREATED, "{v}");
        v["key"].as_str().unwrap().to_string()
    };
    let (key, looks) = (make(false).await, make(true).await);
    let (_, list) = alice(&p, "GET", "keys", Value::Null).await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert!(!list.to_string().contains(&key), "it is shown once");
    assert!(key.starts_with(list[0]["hint"].as_str().unwrap()));

    let servers = "/api/v1/open/servers";
    let (status, v) = p.call("GET", servers, &key, Value::Null).await;
    assert_eq!(status, OK, "{v}");
    assert_eq!(v[0]["id"], id);
    assert_eq!(v[0]["ips"], p.mine().await["ips"]);
    assert!(!v.to_string().contains("password"));
    let one = format!("{servers}/{id}");
    let (status, v) = p.call("GET", &one, &looks, Value::Null).await;
    assert_eq!((status, &v["running"]), (OK, &json!(true)));
    let act = format!("{one}/actions");
    let stop = json!({ "kind": "stop" });
    let (status, _) = p.call("POST", &act, &looks, stop.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, v) = p.call("POST", &act, &key, stop.clone()).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{v}");
    p.until("it is off", async || !p.runs()).await;
    for kind in ["reinstall", "start_rescue", "reset_password", "delete"] {
        let (status, _) = p.call("POST", &act, &key, json!({ "kind": kind })).await;
        assert!(status.is_client_error(), "{kind}");
    }

    // A key opens nothing else, and a session does not open this.
    let mine = "/api/v1/portal/idc/instances";
    let (status, _) = p.call("GET", mine, &key, Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = p.call("GET", servers, &p.alice, Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let bob = p.register("bob").await;
    let (_, v) = p
        .portal(&bob, "POST", "keys", json!({ "name": "his" }))
        .await;
    let his = v["key"].as_str().unwrap().to_string();
    let (status, _) = p.call("GET", &one, &his, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = p.call("POST", &act, &his, stop).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let first = format!("keys/{}", list[0]["id"]);
    let (status, _) = p.portal(&bob, "DELETE", &first, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = alice(&p, "DELETE", &first, Value::Null).await;
    assert_eq!(status, OK);
    let (status, _) = p.call("GET", servers, &key, Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // A new password ends the others.
    p.sql("UPDATE users SET password_hash = 'x' WHERE username = 'alice'");
    let (status, _) = p.call("GET", servers, &looks, Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    for _ in 0..130 {
        p.call("GET", servers, &his, Value::Null).await;
    }
    let (status, _) = p.call("GET", servers, &his, Value::Null).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}
