//! A panel with one cluster to sell from, for the tests of virtual machines.
#![allow(dead_code)]

use crate::idc_agent::FakeAgent;
use crate::{common, db};
use http::StatusCode;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::time::Duration;
use thorn_data::run_migrations;
use thorn_web::{AppState, build_router};

pub const DAY: i64 = 86_400;

pub struct Panel {
    pub app: axum::Router,
    pub state: AppState,
    pub admin: String,
    pub alice: String,
    pub agent: FakeAgent,
    pub cluster: Value,
    pub pool: Value,
    pub image: Value,
    pub product: Value,
}

impl Panel {
    /// A shop with one product on one cluster, and a user called alice.
    pub async fn new() -> Self {
        Self::with(|_| {}).await
    }

    /// With something of the panel changed before it starts.
    pub async fn with(change: impl FnOnce(&mut AppState)) -> Self {
        let conn = db::test_db();
        run_migrations(&conn).unwrap();
        let mut state = AppState::with_options(conn, false, true);
        change(&mut state);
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

    pub fn product_req(&self) -> Value {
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
    pub async fn plug_in(&mut self) {
        self.agent.plug_in();
        self.until("the agent is there", async || {
            let c = &self.admin_get("clusters").await[0];
            c["online"] == true
                && c["nodes"][0]["name"] == "pve1"
                && c["inventory"]["templates"][0]["name"] == "debian-12"
        })
        .await;
    }

    pub async fn until(&self, what: &str, is: impl AsyncFn() -> bool) {
        for _ in 0..500 {
            if is().await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let instances = self.admin_get("instances").await;
        panic!("not yet: {what}\n{instances:#}");
    }

    pub async fn call(
        &self,
        method: &str,
        uri: &str,
        token: &str,
        body: Value,
    ) -> (StatusCode, Value) {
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

    pub async fn register(&self, name: &str) -> String {
        let new = json!({ "username": name, "password": "password123", "email": "" });
        let (_, v) = self.call("POST", "/api/v1/auth/register", "", new).await;
        v["token"].as_str().unwrap().into()
    }

    pub async fn admin(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let uri = format!("/api/v1/idc/{path}");
        self.call(method, &uri, &self.admin, body).await
    }

    pub async fn admin_get(&self, path: &str) -> Value {
        let (status, v) = self.admin("GET", path, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        v
    }

    /// Creates something and returns its id.
    pub async fn create(&self, path: &str, body: Value) -> Value {
        let (status, v) = self.admin("POST", path, body).await;
        assert_eq!(status, StatusCode::CREATED, "{path}: {v}");
        v["id"].clone()
    }

    pub async fn portal(
        &self,
        token: &str,
        method: &str,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let uri = format!("/api/v1/portal/idc/{path}");
        self.call(method, &uri, token, body).await
    }

    pub async fn mine(&self) -> Value {
        let (_, list) = self
            .portal(&self.alice, "GET", "instances", Value::Null)
            .await;
        list[0].clone()
    }

    pub fn order(&self) -> Value {
        json!({ "product_id": self.product, "image_id": self.image, "months": 1,
                "name": "web-1", "payment_provider": "manual" })
    }

    /// Alice orders the product for a month and the administrator sees the money.
    pub async fn buy(&self) -> String {
        let (status, order) = self
            .portal(&self.alice, "POST", "orders", self.order())
            .await;
        assert_eq!(status, StatusCode::CREATED, "{order}");
        assert_eq!(order["amount_cents"], 3000);
        self.confirm(&order).await
    }

    /// Returns the id of the instance.
    pub async fn confirm(&self, order: &Value) -> String {
        let path = format!("orders/{}/confirm", order["order_no"].as_str().unwrap());
        let (status, paid) = self.admin("POST", &path, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{paid}");
        assert_eq!(paid["status"], "paid");
        paid["instance_id"].as_str().unwrap().into()
    }

    pub async fn act(&self, id: &str, action: Value) -> (StatusCode, Value) {
        let path = format!("instances/{id}/actions");
        self.portal(&self.alice, "POST", &path, action).await
    }

    /// Alice does something and it works out.
    pub async fn acted(&self, id: &str, action: Value) {
        let (status, v) = self.act(id, action.clone()).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        self.until("the job is done", async || {
            let job = self.mine().await["job"].clone();
            assert_ne!(job["state"], "failed", "{action} {job}");
            job["state"] == "succeeded"
        })
        .await;
    }

    pub async fn active(&self) {
        self.until("it is active", async || {
            let i = self.mine().await;
            i["status"] == "active" && i["job"]["state"] == "succeeded"
        })
        .await;
    }

    pub async fn offline(&self) {
        self.until("the panel notices", async || {
            self.admin_get("clusters").await[0]["online"] == false
        })
        .await;
    }

    /// Saves the instance as it is but for `change`.
    pub async fn edit(&self, id: &str, change: Value) -> (StatusCode, Value) {
        let mut body = self.admin_get("instances").await[0].clone();
        for (key, value) in change.as_object().unwrap() {
            body[key] = value.clone();
        }
        self.admin("PUT", &format!("instances/{id}"), body).await
    }

    pub async fn settings(&self, settings: Value) {
        let (status, v) = self.admin("PUT", "settings", settings).await;
        assert_eq!(status, StatusCode::OK, "{v}");
    }

    /// What only time would do.
    pub fn sql(&self, sql: &str) {
        self.state.db.execute(sql, &[]).unwrap();
    }

    pub async fn give(&self, cents: i64) {
        let user = &self.admin_get("instances").await[0]["user_id"];
        let uri = format!("/api/v1/balance/users/{user}");
        let gift = json!({ "currency": "cny", "cents": cents, "note": "gift" });
        let (status, v) = self.call("POST", &uri, &self.admin, gift).await;
        assert_eq!(status, StatusCode::OK, "{v}");
    }

    /// What alice has in her balance.
    pub async fn balance(&self) -> i64 {
        let uri = "/api/v1/portal/balance";
        let (_, v) = self.call("GET", uri, &self.alice, Value::Null).await;
        v["balances"][0]["cents"].as_i64().unwrap_or(0)
    }

    pub fn runs(&self) -> bool {
        self.agent.world().vms[&1000].running
    }
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// A product like the first one, but for `change`.
pub async fn another(p: &Panel, change: Value) -> Value {
    let mut req = p.product_req();
    for (key, value) in change.as_object().unwrap() {
        req[key] = value.clone();
    }
    p.create("products", req).await
}
