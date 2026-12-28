//! Virtual machines from the shop to the cluster: the panel and a stand-in for the agent.

mod common;
#[path = "common/db.rs"]
mod db;
#[path = "common/idc_agent.rs"]
mod idc_agent;

use http::StatusCode;
use idc_agent::FakeAgent;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::time::Duration;
use thorn_data::run_migrations;
use thorn_web::modules::idc::worker;
use thorn_web::{AppState, build_router};

const DAY: i64 = 86_400;

struct Panel {
    app: axum::Router,
    state: AppState,
    admin: String,
    alice: String,
    agent: FakeAgent,
    cluster: Value,
    pool: Value,
    image: Value,
    product: Value,
}

impl Panel {
    /// A shop with one product on one cluster, and a user called alice.
    async fn new() -> Self {
        let conn = db::test_db();
        run_migrations(&conn).unwrap();
        let state = AppState::with_options(conn, false, true);
        let app = build_router(state.clone(), None);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let service = app
            .clone()
            .into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let mut panel = Self {
            app,
            state,
            agent: FakeAgent::new(url),
            admin: String::new(),
            alice: String::new(),
            cluster: Value::Null,
            pool: Value::Null,
            image: Value::Null,
            product: Value::Null,
        };
        let new = json!({ "username": "admin", "password": "admin-password" });
        let (_, v) = panel.call("POST", "/api/v1/auth/setup", "", new).await;
        panel.admin = v["token"].as_str().unwrap().into();
        panel.alice = panel.register("alice").await;

        let cluster =
            json!({ "name": "香港", "region": "香港", "memory_percent": 100, "next_vmid": 1000 });
        panel.cluster = panel.create("clusters", cluster).await;
        let known = panel.admin_get("clusters").await[0].clone();
        panel.agent.id = known["agent_id"].as_str().unwrap().into();
        panel.agent.token = known["token"].as_str().unwrap().into();
        panel.plug_in().await;

        let pool = json!({
            "cluster_id": panel.cluster, "name": "v4", "bridge": "vmbr0", "vlan": 20,
            "network": "192.0.2.0/24", "gateway": "192.0.2.1", "nameservers": ["9.9.9.9"],
            "addresses": "192.0.2.1-192.0.2.3",
        });
        panel.pool = panel.create("pools", pool).await;
        let image = json!({ "name": "Debian 12", "template": "debian-12", "login": "root" });
        panel.image = panel.create("images", image).await;
        panel.product = panel.create("products", panel.product_req()).await;
        panel
    }

    fn product_req(&self) -> Value {
        json!({
            "cluster_id": self.cluster, "name": "小型", "ipv4_pool_id": self.pool,
            "storage": "local-lvm", "cores": 2, "memory_mb": 2048, "disk_gb": 20,
            "rate_mbps": 100, "traffic_gb": 1, "snapshot_limit": 1, "price_cents": 3000,
            "currency": "CNY", "stock": 3,
            "billing": { "month_options": [1, 12],
                         "discounts": [{ "months": 12, "percent_off": 20 }] },
        })
    }

    /// Starts the agent and waits until it told what there is.
    async fn plug_in(&mut self) {
        self.agent.plug_in();
        self.until("the agent is there", async || {
            let c = &self.admin_get("clusters").await[0];
            c["online"] == true
                && c["nodes"][0]["name"] == "pve1"
                && c["inventory"]["templates"][0]["name"] == "debian-12"
        })
        .await;
    }

    async fn until(&self, what: &str, is: impl AsyncFn() -> bool) {
        for _ in 0..500 {
            if is().await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let instances = self.admin_get("instances").await;
        panic!("not yet: {what}\n{instances:#}");
    }

    async fn call(&self, method: &str, uri: &str, token: &str, body: Value) -> (StatusCode, Value) {
        use tower::ServiceExt;
        let mut req = http::Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if !token.is_empty() {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        let req = req.body(axum::body::Body::from(body.to_string())).unwrap();
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, common::open(status, &bytes))
    }

    async fn register(&self, name: &str) -> String {
        let new = json!({ "username": name, "password": "password123", "email": "" });
        let (_, v) = self.call("POST", "/api/v1/auth/register", "", new).await;
        v["token"].as_str().unwrap().into()
    }

    async fn admin(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let uri = format!("/api/v1/idc/{path}");
        self.call(method, &uri, &self.admin, body).await
    }

    async fn admin_get(&self, path: &str) -> Value {
        let (status, v) = self.admin("GET", path, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        v
    }

    /// Creates something and returns its id.
    async fn create(&self, path: &str, body: Value) -> Value {
        let (status, v) = self.admin("POST", path, body).await;
        assert_eq!(status, StatusCode::CREATED, "{path}: {v}");
        v["id"].clone()
    }

    async fn portal(
        &self,
        token: &str,
        method: &str,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let uri = format!("/api/v1/portal/idc/{path}");
        self.call(method, &uri, token, body).await
    }

    async fn mine(&self) -> Value {
        let (_, list) = self
            .portal(&self.alice, "GET", "instances", Value::Null)
            .await;
        list[0].clone()
    }

    fn order(&self) -> Value {
        json!({ "product_id": self.product, "image_id": self.image, "months": 1,
                "name": "web-1", "payment_provider": "manual" })
    }

    /// Alice orders the product for a month and the administrator sees the money.
    async fn buy(&self) -> String {
        let (status, order) = self
            .portal(&self.alice, "POST", "orders", self.order())
            .await;
        assert_eq!(status, StatusCode::CREATED, "{order}");
        assert_eq!(order["amount_cents"], 3000);
        self.confirm(&order).await
    }

    /// Returns the id of the instance.
    async fn confirm(&self, order: &Value) -> String {
        let path = format!("orders/{}/confirm", order["order_no"].as_str().unwrap());
        let (status, paid) = self.admin("POST", &path, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{paid}");
        assert_eq!(paid["status"], "paid");
        paid["instance_id"].as_str().unwrap().into()
    }

    async fn act(&self, id: &str, action: Value) -> (StatusCode, Value) {
        let path = format!("instances/{id}/actions");
        self.portal(&self.alice, "POST", &path, action).await
    }

    /// Alice does something and it works out.
    async fn acted(&self, id: &str, action: Value) {
        let (status, v) = self.act(id, action.clone()).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        self.until("the job is done", async || {
            let job = self.mine().await["job"].clone();
            assert_ne!(job["state"], "failed", "{action} {job}");
            job["state"] == "succeeded"
        })
        .await;
    }

    async fn active(&self) {
        self.until("it is active", async || {
            let i = self.mine().await;
            i["status"] == "active" && i["job"]["state"] == "succeeded"
        })
        .await;
    }

    async fn offline(&self) {
        self.until("the panel notices", async || {
            self.admin_get("clusters").await[0]["online"] == false
        })
        .await;
    }

    /// Saves the instance as it is but for `change`.
    async fn edit(&self, id: &str, change: Value) -> (StatusCode, Value) {
        let mut body = self.admin_get("instances").await[0].clone();
        for (key, value) in change.as_object().unwrap() {
            body[key] = value.clone();
        }
        self.admin("PUT", &format!("instances/{id}"), body).await
    }

    fn runs(&self) -> bool {
        self.agent.world().vms[&1000].running
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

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
    let settings = json!({ "delete_after_days": 7, "throttle_mbps": 2 });
    let (status, _) = p.admin("PUT", "settings", settings).await;
    assert_eq!(status, StatusCode::OK);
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
    for _ in 0..3 {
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
    assert_eq!(ips.as_array().unwrap().len(), 2, "without the gateway");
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
    assert_eq!(v["added"], 6, "one was there");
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

/// A product like the first one, but for `change`.
async fn another(p: &Panel, change: Value) -> Value {
    let mut req = p.product_req();
    for (key, value) in change.as_object().unwrap() {
        req[key] = value.clone();
    }
    p.create("products", req).await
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
async fn coupons_work_for_machines_too() {
    let p = Panel::new().await;
    let save = async |coupon: Value| {
        let uri = "/api/v1/subscriptions/coupons";
        p.call("POST", uri, &p.admin, coupon).await
    };
    let (status, v) = save(json!({ "code": "PLANS", "kind": "percent", "value": 50 })).await;
    assert_eq!(
        (status, &v["scope"]),
        (StatusCode::CREATED, &json!("plans"))
    );
    for (code, products) in [("NOPE", json!([999])), ("ELSE", json!([p.product]))] {
        let coupon = json!({ "code": code, "kind": "percent", "value": 50, "scope": "servers",
                             "product_ids": products });
        let (status, v) = save(coupon).await;
        assert_eq!(status == StatusCode::CREATED, code == "ELSE", "{v}");
    }
    let other = another(&p, json!({ "name": "别的" })).await;
    let once = json!({ "code": "ONCE", "kind": "amount", "value": 1000, "scope": "servers",
                       "per_user_limit": 1 });
    save(once).await;
    let free = json!({ "code": "FREE", "kind": "percent", "value": 100, "scope": "servers",
                       "max_uses": 1 });
    save(free).await;

    let quote = async |body: Value| p.portal(&p.alice, "POST", "coupons/quote", body).await;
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

    let uri = "/api/v1/subscriptions/coupons";
    let (_, list) = p.call("GET", uri, &p.admin, Value::Null).await;
    let used = |code: &str| {
        let list = list.as_array().unwrap();
        list.iter().find(|c| c["code"] == code).unwrap()["used"].clone()
    };
    assert_eq!((used("ONCE"), used("FREE")), (json!(1), json!(1)));
}
