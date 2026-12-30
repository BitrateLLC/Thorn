//! Gift cards: what they do, that they do it once, and what became of coupons.

mod common;
#[path = "common/db.rs"]
mod db;
#[path = "common/idc_agent.rs"]
mod idc_agent;
#[path = "common/idc_panel.rs"]
mod idc_panel;

use http::StatusCode;
use idc_panel::Panel;
use serde_json::{Value, json};
use thorn_data::migrations::{MIGRATIONS, POSTGRES_MIGRATIONS};
use thorn_data::{Database, DbKind};

const GIFTS: &str = "/api/v1/gifts";

/// Makes cards that each have their own code.
async fn issue(p: &Panel, effect: Value, count: i64, more: Value) -> (Value, Vec<String>) {
    let mut req = json!({ "effect": effect, "count": count });
    for (key, value) in more.as_object().unwrap() {
        req[key] = value.clone();
    }
    let (status, v) = p.call("POST", GIFTS, &p.admin, req).await;
    assert_eq!(status, StatusCode::CREATED, "{v}");
    let codes = v["codes"].as_array().unwrap();
    let codes = codes.iter().map(|c| c.as_str().unwrap().into()).collect();
    (v["gift"]["id"].clone(), codes)
}

async fn redeem(p: &Panel, who: &str, code: &str, target: Value) -> (StatusCode, Value) {
    let req = json!({ "code": code, "target": target });
    p.call("POST", "/api/v1/portal/gifts/redeem", who, req)
        .await
}

async fn preview(p: &Panel, who: &str, code: &str) -> Value {
    let uri = "/api/v1/portal/gifts/preview";
    let (status, v) = p.call("POST", uri, who, json!({ "code": code })).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v
}

async fn mine(p: &Panel, who: &str) -> Value {
    p.call("GET", "/api/v1/portal/gifts", who, Value::Null)
        .await
        .1
}

async fn plan(p: &Panel, name: &str, traffic: Value) -> Value {
    let req = json!({ "slug": name, "name": name, "price_cents": 1000, "currency": "CNY",
                      "duration_days": 30, "traffic_limit_bytes": traffic });
    let uri = "/api/v1/subscriptions/plans";
    let (status, v) = p.call("POST", uri, &p.admin, req).await;
    assert_eq!(status, StatusCode::CREATED, "{v}");
    v["id"].clone()
}

async fn cards(p: &Panel, gift: &Value) -> Vec<Value> {
    let uri = format!("{GIFTS}/{gift}/cards");
    let (status, v) = p.call("GET", &uri, &p.admin, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["total"], v["items"].as_array().unwrap().len());
    v["items"].as_array().unwrap().clone()
}

fn count(p: &Panel, sql: &str) -> i64 {
    let row = p.state.db.query_one(sql, &[]).unwrap().unwrap();
    row.get_i64(0).unwrap()
}

#[tokio::test]
async fn a_balance_card_pays_once() {
    let p = Panel::new().await;
    let bob = p.register("bob").await;
    let money = json!({ "kind": "balance", "cents": 5000, "currency": "cny" });
    let (gift, codes) = issue(&p, money.clone(), 3, json!({ "per_user_limit": 1 })).await;
    assert_eq!(codes.len(), 3);
    assert!(codes.iter().all(|c| c.len() == 19), "{codes:?}");
    for code in &codes {
        let kept = format!("SELECT COUNT(*) FROM gift_cards WHERE code_hash LIKE '%{code}%'");
        assert_eq!(count(&p, &kept), 0, "only a hash is kept");
    }

    // Looking at a card does not spend it.
    let seen = preview(&p, &p.alice, &codes[0]).await;
    assert_eq!(seen["effect"]["cents"], 5000);
    assert_eq!(seen["effect"]["currency"], "CNY");
    assert_eq!(seen["problem"], Value::Null);
    assert_eq!(p.balance().await, 0);

    // Everybody at once: one gets it, and the money comes once.
    let sloppy = codes[0].to_lowercase().replace('-', " ");
    let (a, b, c) = tokio::join!(
        redeem(&p, &p.alice, &codes[0], Value::Null),
        redeem(&p, &bob, &codes[0], Value::Null),
        redeem(&p, &p.alice, &sloppy, Value::Null),
    );
    let done = [&a, &b, &c]
        .iter()
        .filter(|r| r.0 == StatusCode::OK)
        .count();
    assert_eq!(done, 1, "{a:?} {b:?} {c:?}");
    assert_eq!(count(&p, "SELECT SUM(cents) FROM balances"), 5000);
    assert_eq!(
        count(
            &p,
            "SELECT COUNT(*) FROM balance_entries WHERE kind = 'gift' AND cents = 5000"
        ),
        1
    );

    // One of each batch per user, as it says.
    let winner = if b.0 == StatusCode::OK {
        &bob
    } else {
        &p.alice
    };
    let (status, v) = redeem(&p, winner, &codes[1], Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
    assert!(preview(&p, winner, &codes[1]).await["problem"].is_string());
    assert_eq!(
        mine(&p, winner).await["redemptions"][0]["effect"]["cents"],
        5000
    );

    // Who had it, and what a code belongs to.
    let list = cards(&p, &gift).await;
    let used: Vec<_> = list.iter().filter(|c| c["state"] == "used").collect();
    assert_eq!(used.len(), 1);
    assert_eq!(used[0]["tail"], codes[0][15..]);
    let uri = format!("{GIFTS}/lookup");
    let (_, v) = p
        .call("POST", &uri, &p.admin, json!({ "code": codes[0] }))
        .await;
    assert_eq!(
        (&v["card"]["state"], &v["gift"]["used"]),
        (&json!("used"), &json!(1))
    );

    // It is not income.
    let (_, stats) = p
        .call("GET", "/api/v1/dashboard/overview", &p.admin, Value::Null)
        .await;
    assert!(!stats.to_string().contains("5000"), "{stats}");

    // Money is never behind a code for everybody, and cards that are out keep their value.
    let shared = json!({ "effect": money, "code": "MONEY", "per_user_limit": 1 });
    let (status, _) = p.call("POST", GIFTS, &p.admin, shared).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut dearer = json!({ "effect": money });
    dearer["effect"]["cents"] = json!(9_999_999);
    let uri = format!("{GIFTS}/{gift}");
    let (status, _) = p.call("PUT", &uri, &p.admin, dearer).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A void card is as good as none; a used one cannot be taken back.
    let card = |tail: &str| list.iter().find(|c| c["tail"] == *tail).unwrap()["id"].clone();
    let void = async |tail: &str| {
        let uri = format!("{GIFTS}/{gift}/cards/{}/void", card(tail));
        p.call("POST", &uri, &p.admin, Value::Null).await
    };
    assert_eq!(void(&codes[2][15..]).await.0, StatusCode::OK);
    assert_eq!(void(&codes[0][15..]).await.0, StatusCode::CONFLICT);
    let carol = p.register("carol").await;
    let (status, _) = redeem(&p, &carol, &codes[2], Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Nor does a batch that is switched off or gone work; what was redeemed stays.
    let off = json!({ "effect": money, "enabled": false });
    let (status, v) = p.call("PUT", &uri, &p.admin, off).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let (status, _) = redeem(&p, &carol, &codes[1], Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = p.call("DELETE", &uri, &p.admin, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(count(&p, "SELECT COUNT(*) FROM gift_cards"), 0);
    assert_eq!(
        mine(&p, winner).await["redemptions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(count(&p, "SELECT SUM(cents) FROM balances"), 5000);
}

#[tokio::test]
async fn a_traffic_card_is_not_spent_for_nothing() {
    let p = Panel::new().await;
    let reset = |scope: &str| json!({ "kind": "traffic_reset", "scope": scope });
    let (_, codes) = issue(&p, reset("plans"), 1, json!({})).await;
    let refused = async |why: &str| {
        let seen = preview(&p, &p.alice, &codes[0]).await;
        assert!(seen["problem"].as_str().unwrap().contains(why), "{seen}");
        let (status, _) = redeem(&p, &p.alice, &codes[0], Value::Null).await;
        assert_eq!(status, StatusCode::CONFLICT, "{why}");
    };
    refused("还没有套餐").await;

    let buy = async |plan: &Value| {
        let order = json!({ "plan_id": plan, "payment_provider": "manual" });
        let (status, v) = p
            .call("POST", "/api/v1/portal/orders", &p.alice, order)
            .await;
        assert_eq!(status, StatusCode::CREATED, "{v}");
        let no = v["order_no"].as_str().unwrap();
        let uri = format!("/api/v1/subscriptions/orders/{no}/confirm");
        assert_eq!(
            p.call("POST", &uri, &p.admin, json!({})).await.0,
            StatusCode::OK
        );
    };
    buy(&plan(&p, "endless", Value::Null).await).await;
    refused("不限流量").await;
    buy(&plan(&p, "small", json!(1000)).await).await;
    refused("没有用过").await;
    p.sql("UPDATE user_subscriptions SET used_up = 600, used_down = 500, status = 'suspended'");
    refused("已停用").await;
    p.sql("UPDATE user_subscriptions SET status = 'expired'");
    refused("已到期").await;
    p.sql("UPDATE user_subscriptions SET status = 'quota_exceeded'");

    let seen = preview(&p, &p.alice, &codes[0]).await;
    assert_eq!(
        seen["targets"],
        json!([{ "id": "", "name": "small", "used_bytes": 1100 }])
    );
    let (status, v) = redeem(&p, &p.alice, &codes[0], Value::Null).await;
    assert_eq!((status, &v["target"]), (StatusCode::OK, &json!("small")));
    let fresh = "SELECT COUNT(*) FROM user_subscriptions
                 WHERE used_up + used_down = 0 AND status = 'active'";
    assert_eq!(count(&p, fresh), 1);
    p.sql("UPDATE user_subscriptions SET used_up = 1");
    refused("已经用过").await;

    // One code for everybody needs to know how often.
    let shared = json!({ "effect": reset("plans"), "code": "MAY" });
    let (status, _) = p.call("POST", GIFTS, &p.admin, shared.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut once = shared;
    once["per_user_limit"] = json!(1);
    assert_eq!(
        p.call("POST", GIFTS, &p.admin, once).await.0,
        StatusCode::CREATED
    );
    assert_eq!(
        redeem(&p, &p.alice, "may", Value::Null).await.0,
        StatusCode::OK
    );
    p.sql("UPDATE user_subscriptions SET used_up = 1");
    assert_eq!(
        redeem(&p, &p.alice, "may", Value::Null).await.0,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn a_traffic_card_for_a_machine_of_ones_own() {
    let p = Panel::new().await;
    let reset = json!({ "kind": "traffic_reset", "scope": "servers" });
    let (_, codes) = issue(&p, reset, 3, json!({})).await;
    assert!(preview(&p, &p.alice, &codes[0]).await["problem"].is_string());
    let first = p.buy().await;
    p.active().await;
    p.sql("UPDATE idc.instances SET traffic_used = 7");
    let (status, v) = redeem(&p, &p.alice, &codes[0], Value::Null).await;
    assert_eq!(status, StatusCode::OK, "the only one: {v}");
    assert_eq!(count(&p, "SELECT traffic_used FROM idc.instances"), 0);

    // With more than one it has to be said which, and it has to be one's own.
    let (status, order) = p.portal(&p.alice, "POST", "orders", p.order()).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let second = p.confirm(&order).await;
    p.until("both run", async || {
        count(
            &p,
            "SELECT COUNT(*) FROM idc.instances WHERE status = 'active'",
        ) == 2
    })
    .await;
    p.sql("UPDATE idc.instances SET traffic_used = 7");
    let seen = preview(&p, &p.alice, &codes[1]).await;
    assert_eq!(seen["targets"].as_array().unwrap().len(), 2);
    let (status, _) = redeem(&p, &p.alice, &codes[1], Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let bob = p.register("bob").await;
    let (status, _) = redeem(&p, &bob, &codes[1], json!(first)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = redeem(&p, &p.alice, &codes[1], json!(second)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        count(
            &p,
            "SELECT COUNT(*) FROM idc.instances WHERE traffic_used = 7"
        ),
        1
    );
}

#[tokio::test]
async fn a_discount_waits_in_the_account_for_an_order() {
    let p = Panel::new().await;
    let bob = p.register("bob").await;
    let plan = plan(&p, "pro", json!(1000)).await;
    let half = json!({ "kind": "discount", "unit": "percent", "value": 50, "scope": "plans" });
    let (gift, codes) = issue(&p, half, 2, json!({})).await;

    let (status, _) = redeem(&p, &p.alice, &codes[0], Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cards(&p, &gift).await[1]["state"], "held");
    let (status, _) = redeem(&p, &p.alice, &codes[0], Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT, "already there");
    let held = mine(&p, &p.alice).await["held"][0].clone();
    assert_eq!(held["label"], format!("****-{}", &codes[0][15..]));

    let quote = async |who: &str, card: Value| {
        let mut req = card;
        req["plan_id"] = plan.clone();
        p.call("POST", "/api/v1/portal/gifts/quote", who, req).await
    };
    let order = async |who: &str, card: Value| {
        let mut req = card;
        req["plan_id"] = plan.clone();
        req["payment_provider"] = json!("manual");
        p.call("POST", "/api/v1/portal/orders", who, req).await
    };
    // Nobody else can use it, neither by its code nor by its number.
    for card in [
        json!({ "code": codes[0] }),
        json!({ "card_id": held["id"] }),
    ] {
        assert_eq!(quote(&bob, card).await.0, StatusCode::BAD_REQUEST);
    }
    let (_, v) = quote(&p.alice, json!({ "card_id": held["id"] })).await;
    assert_eq!(v["amount_cents"], 500, "{v}");
    let (status, bought) = order(&p.alice, json!({ "card_id": held["id"] })).await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    assert_eq!(
        (&bought["amount_cents"], &bought["coupon_code"]),
        (&json!(500), &held["label"])
    );
    assert_eq!(mine(&p, &p.alice).await["held"], json!([]));
    let (status, _) = order(&p.alice, json!({ "coupon_code": codes[0] })).await;
    assert_eq!(status, StatusCode::CONFLICT, "once");

    // A cancelled order gives the card back.
    let no = bought["order_no"].as_str().unwrap();
    let uri = format!("/api/v1/portal/orders/{no}/cancel");
    p.call("POST", &uri, &p.alice, Value::Null).await;
    assert_eq!(mine(&p, &p.alice).await["held"][0]["id"], held["id"]);
    let both = tokio::join!(
        order(&p.alice, json!({ "card_id": held["id"] })),
        order(&p.alice, json!({ "coupon_code": codes[0] })),
    );
    let done = [both.0.0, both.1.0]
        .iter()
        .filter(|s| **s == StatusCode::CREATED)
        .count();
    assert_eq!(done, 1);

    // The code works at the checkout too, but only for what the card is for.
    let (status, _) = order(&bob, json!({ "coupon_code": codes[1] })).await;
    assert_eq!(status, StatusCode::CREATED);
    let money = json!({ "kind": "balance", "cents": 1, "currency": "CNY" });
    let (_, money) = issue(&p, money, 1, json!({})).await;
    let (status, v) = quote(&bob, json!({ "code": money[0] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(v["message"].as_str().unwrap().contains("用户中心"), "{v}");
    let uri = format!("{GIFTS}/{gift}/uses");
    let (_, uses) = p.call("GET", &uri, &p.admin, Value::Null).await;
    assert_eq!(
        (&uses["total"], &uses["items"][0]["discount_cents"]),
        (&json!(2), &json!(500))
    );
}

#[tokio::test]
async fn whoever_managed_coupons_cannot_make_money() {
    let p = Panel::new().await;
    let grants: Vec<_> = [
        "admin:read",
        "coupons:read",
        "coupons:create",
        "coupons:update",
        "coupons:delete",
    ]
    .iter()
    .map(|code| json!({ "code": code, "effect": "allow" }))
    .collect();
    let group = json!({ "slug": "sales", "name": "sales", "grants": grants });
    let (status, group) = p.call("POST", "/api/v1/groups", &p.admin, group).await;
    assert!(status.is_success(), "{group}");
    let user = json!({ "username": "sally", "display_name": "sally", "password": "sally-password",
                       "group_id": group["id"], "enabled": true });
    let (status, v) = p.call("POST", "/api/v1/users", &p.admin, user).await;
    assert!(status.is_success(), "{v}");
    let login = json!({ "username": "sally", "password": "sally-password", "target": "admin" });
    let (status, v) = p.call("POST", "/api/v1/auth/login", "", login).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let sally = v["token"].as_str().unwrap().to_string();

    let half = json!({ "kind": "discount", "unit": "percent", "value": 50, "scope": "plans" });
    let money = json!({ "kind": "balance", "cents": 100, "currency": "CNY" });
    let make = |effect: &Value| json!({ "effect": effect, "count": 1 });
    let (status, v) = p.call("POST", GIFTS, &sally, make(&half)).await;
    assert_eq!(status, StatusCode::CREATED, "{v}");
    let discount = v["gift"]["id"].clone();
    assert_eq!(
        p.call("POST", GIFTS, &sally, make(&money)).await.0,
        StatusCode::FORBIDDEN
    );
    let (id, _) = issue(&p, money.clone(), 1, json!({})).await;
    for (method, uri, body) in [
        ("POST", format!("{GIFTS}/{id}/cards"), json!({ "count": 1 })),
        ("PUT", format!("{GIFTS}/{id}"), json!({ "effect": half })),
        ("POST", format!("{GIFTS}/{id}/cards/1/void"), Value::Null),
        ("DELETE", format!("{GIFTS}/{id}"), Value::Null),
    ] {
        let (status, v) = p.call(method, &uri, &sally, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri} {v}");
    }
    // Nor turn a discount into money.
    let uri = format!("{GIFTS}/{discount}");
    let (status, _) = p
        .call("PUT", &uri, &sally, json!({ "effect": money }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        p.call("GET", GIFTS, &p.alice, Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
}

/// The panel as it was before gift cards, brought up to date.
#[test]
fn coupons_become_gift_cards() {
    let conn: Database = db::test_db();
    let all = match conn.kind() {
        DbKind::Postgres => POSTGRES_MIGRATIONS,
        DbKind::Sqlite => MIGRATIONS,
    };
    let at = all.iter().position(|m| m.version == 37).unwrap();
    for m in &all[..at] {
        conn.exec_batch(m.sql).unwrap();
    }
    conn.exec_batch(
        "INSERT INTO users (id, username, display_name, password_hash, group_id, created_at, updated_at)
         SELECT 7, 'alice', 'Alice', 'x', MIN(id), 0, 0 FROM permission_groups;
         INSERT INTO sub_plans (id, slug, name, created_at, updated_at) VALUES (3, 'p', 'P', 0, 0);
         INSERT INTO coupons (id, code, name, kind, value, plan_ids_json, max_uses, per_user_limit,
            starts_at, expires_at, enabled, created_at, updated_at, stackable, per_month, max_months)
         VALUES (5, 'SPRING', '春', 'amount', 300, '[3]', 9, 1, 10, 20, 0, 11, 12, 1, 1, 6),
                (6, 'HALF', '', 'percent', 50, '[]', NULL, NULL, NULL, NULL, 1, 11, 12, 0, 0, NULL);
         INSERT INTO sub_orders (id, order_no, user_id, plan_id, amount_cents, currency,
            payment_provider, status, paid_at, created_at, updated_at, coupon_id, coupon_code,
            discount_cents, months)
         VALUES (9, 'N1', 7, 3, 100, 'USD', 'alipay', 'paid', 11, 12, 13, 5, 'SPRING', 300, 6);
         INSERT INTO balance_entries (user_id, currency, cents, balance, kind, created_at)
         VALUES (7, 'CNY', 5, 5, 'topup', 1);",
    )
    .unwrap();
    conn.transaction(|tx| tx.exec_batch(all[at].sql)).unwrap();

    let text = |sql: &str| {
        let row = conn.query_one(sql, &[]).unwrap().unwrap();
        row.get_string(0).unwrap()
    };
    let effect = |id: i64| -> Value {
        let sql = format!("SELECT effect_json FROM gift_batches WHERE id = {id}");
        serde_json::from_str(&text(&sql)).unwrap()
    };
    assert_eq!(
        effect(5),
        json!({ "kind": "discount", "unit": "amount", "value": 300, "per_month": true,
                "max_months": 6, "scope": "plans", "plan_ids": [3], "product_ids": [],
                "stackable": true })
    );
    assert_eq!(effect(6)["unit"], "percent");
    assert_eq!(effect(6)["max_months"], Value::Null);
    let kept = "SELECT code || name || max_uses || per_user_limit || starts_at || expires_at
        || enabled || created_at || updated_at FROM gift_batches WHERE id = 5";
    assert_eq!(text(kept), "SPRING春91102001112");
    let order = "SELECT order_no || user_id || amount_cents || currency || coupon_id || coupon_code
        || discount_cents || months FROM sub_orders WHERE id = 9";
    assert_eq!(text(order), "N17100USD5SPRING3006");
    // New ones get new ids, and the new kind of entry fits.
    conn.exec_batch(
        "INSERT INTO gift_batches (kind, effect_json, created_at, updated_at) VALUES ('x', '{}', 0, 0);
         INSERT INTO balance_entries (user_id, currency, cents, balance, kind, created_at)
         VALUES (7, 'CNY', 5, 10, 'gift', 1);
         DELETE FROM gift_batches WHERE id = 5;",
    )
    .unwrap();
    let left = "SELECT COUNT(*) || '/' || MAX(id) FROM gift_batches";
    assert_eq!(text(left), "2/7");
    let order = "SELECT coupon_code || COALESCE(coupon_id, 0) FROM sub_orders";
    assert_eq!(text(order), "SPRING0");
    let who = "SELECT COUNT(*) || MIN(g.slug) FROM permission_group_permissions p
        JOIN permission_groups g ON g.id = p.group_id WHERE permission_code LIKE 'gifts:%'";
    assert_eq!(text(who), "3administrators");
}
