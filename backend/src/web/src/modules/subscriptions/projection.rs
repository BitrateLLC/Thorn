//! Mode-A user projection engine: merges per-node static users (`nodes.users_json`) with
//! active subscription users (`sub:<user_id>`) across direct endpoints and every hop of relay chains.

use crate::AppState;
use crate::shared::errors::AppResult;
use crate::shared::rose_protocol::PanelMessage;
use chrono::Utc;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use thorn_data::entities::{NodeEntity, SubEndpointEntity, SubPlanEntity, UserSubscriptionEntity};

pub fn endpoint_hop_ids(ep: &SubEndpointEntity) -> Vec<i64> {
    let parsed: Vec<i64> = serde_json::from_str(&ep.chain_node_ids_json).unwrap_or_default();
    if !parsed.is_empty() {
        return parsed;
    }
    ep.node_id.into_iter().collect()
}

pub fn plan_endpoint_ids(plan: &SubPlanEntity) -> Vec<i64> {
    serde_json::from_str(&plan.endpoint_ids_json).unwrap_or_default()
}

pub fn is_subscription_effectively_active(sub: &UserSubscriptionEntity, now: i64) -> bool {
    if sub.status != "active" {
        return false;
    }
    if let Some(exp) = sub.expires_at {
        if exp <= now {
            return false;
        }
    }
    if let Some(limit) = sub.traffic_limit_bytes {
        if sub.used_up.saturating_add(sub.used_down) >= limit {
            return false;
        }
    }
    true
}

pub fn ss2022_key_for_method<'a>(sub: &'a UserSubscriptionEntity, method: &str) -> &'a str {
    match method.trim().to_ascii_lowercase().as_str() {
        "2022-blake3-aes-128-gcm" => sub.ss2022_key_16.as_str(),
        "2022-blake3-aes-256-gcm" | "2022-blake3-chacha20-poly1305" => sub.ss2022_key_32.as_str(),
        _ => sub.proxy_password.as_str(),
    }
}

/// Vision is only offered on REALITY over plain TCP. Rose rejects `xtls-rprx-vision` users
/// when the TCP transport accepts or detects PROXY protocol, so such nodes get flow-less users.
pub fn should_use_vless_vision(node_config: &Value) -> bool {
    let has_reality = node_config.get("reality").is_some_and(Value::is_object);
    if !has_reality {
        return false;
    }
    let transport = node_config.get("transport").filter(|t| !t.is_null());
    let tr_type = transport
        .and_then(|t| t.get("type"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".to_string());
    let proxy_protocol = ["accept_proxy_protocol", "detect_proxy_protocol"]
        .iter()
        .any(|k| transport.and_then(|t| t.get(*k)).and_then(Value::as_bool) == Some(true));
    tr_type == "tcp" && !proxy_protocol
}

/// Shadowsocks `2022-blake3-chacha20-poly1305` has no multi-user (EIH) mode, so Rose refuses
/// any user list on it. Such nodes cannot carry subscription users: they are left out of
/// user projection and of rendered subscriptions.
pub fn is_single_user_only(protocol: &str, node_config: &Value) -> bool {
    protocol.trim().eq_ignore_ascii_case("shadowsocks")
        && node_config
            .get("method")
            .and_then(Value::as_str)
            .is_some_and(|m| {
                m.trim()
                    .eq_ignore_ascii_case("2022-blake3-chacha20-poly1305")
            })
}

pub fn project_subscription_user(
    sub: &UserSubscriptionEntity,
    protocol: &str,
    node_config: &Value,
) -> Option<Value> {
    if is_single_user_only(protocol, node_config) {
        return None;
    }
    let tag = format!("sub:{}", sub.user_id);
    let mut map = Map::new();
    match protocol.trim().to_ascii_lowercase().as_str() {
        "vless" => {
            map.insert("name".into(), Value::String(tag));
            map.insert("uuid".into(), Value::String(sub.proxy_uuid.clone()));
            if should_use_vless_vision(node_config) {
                map.insert("flow".into(), Value::String("xtls-rprx-vision".into()));
            }
        }
        "vmess" => {
            map.insert("name".into(), Value::String(tag));
            map.insert("uuid".into(), Value::String(sub.proxy_uuid.clone()));
        }
        "trojan" | "anytls" | "hysteria2" => {
            map.insert("name".into(), Value::String(tag));
            map.insert("password".into(), Value::String(sub.proxy_password.clone()));
        }
        "shadowsocks" => {
            let method = node_config
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("");
            let pw = ss2022_key_for_method(sub, method);
            map.insert("name".into(), Value::String(tag));
            map.insert("password".into(), Value::String(pw.to_string()));
        }
        "snell" | "snell-v6" => {
            map.insert("name".into(), Value::String(tag));
            map.insert("key".into(), Value::String(sub.proxy_password.clone()));
        }
        "hysteria" => {
            map.insert("name".into(), Value::String(tag));
            map.insert("auth".into(), Value::String(sub.proxy_password.clone()));
        }
        "tuic" => {
            map.insert("name".into(), Value::String(tag));
            map.insert("uuid".into(), Value::String(sub.proxy_uuid.clone()));
            map.insert("password".into(), Value::String(sub.proxy_password.clone()));
        }
        "naive" | "masque" | "socks" | "http" | "mixed" => {
            map.insert("username".into(), Value::String(tag));
            map.insert("password".into(), Value::String(sub.proxy_password.clone()));
        }
        "dokodemo" => return None,
        _ => {
            map.insert("name".into(), Value::String(tag));
            map.insert("password".into(), Value::String(sub.proxy_password.clone()));
        }
    }

    if let Some(speed) = sub.speed_limit_bps {
        if speed > 0 {
            map.insert("speed_limit_bps".into(), Value::from(speed));
        }
    }
    if let Some(dev) = sub.device_limit {
        if dev > 0 {
            map.insert("device_limit".into(), Value::from(dev));
        }
    }
    Some(Value::Object(map))
}

/// Snapshot of active subscription projections for O(1) lookup per physical node.
pub struct SubscriptionProjection {
    subs_by_node: HashMap<i64, Vec<UserSubscriptionEntity>>,
}

impl SubscriptionProjection {
    pub fn build(state: &AppState) -> AppResult<Self> {
        let now = Utc::now().timestamp();
        let endpoints = state.subscriptions.list_endpoints()?;
        let plans = state.subscriptions.list_plans(false)?;
        let subs = state.subscriptions.list_subscriptions()?;
        let enabled_users: HashSet<i64> = state
            .iam
            .list_users()?
            .into_iter()
            .filter(|u| u.enabled)
            .map(|u| u.id)
            .collect();

        let ep_hops: HashMap<i64, Vec<i64>> = endpoints
            .into_iter()
            .filter(|e| e.enabled)
            .map(|e| {
                let hops = endpoint_hop_ids(&e);
                (e.id, hops)
            })
            .collect();

        // Disabling a plan prevents new purchases/grants, but existing active subscriptions
        // continue to be honored until expiry/quota/suspension (consistent with /sub/:token).
        let plan_nodes: HashMap<i64, HashSet<i64>> = plans
            .into_iter()
            .map(|p| {
                let mut node_ids = HashSet::new();
                for ep_id in plan_endpoint_ids(&p) {
                    if let Some(hops) = ep_hops.get(&ep_id) {
                        for &nid in hops {
                            node_ids.insert(nid);
                        }
                    }
                }
                (p.id, node_ids)
            })
            .collect();

        let mut subs_by_node: HashMap<i64, Vec<UserSubscriptionEntity>> = HashMap::new();
        for sub in subs {
            if !enabled_users.contains(&sub.user_id)
                || !is_subscription_effectively_active(&sub, now)
            {
                continue;
            }
            let Some(plan_id) = sub.plan_id else {
                continue;
            };
            let Some(node_ids) = plan_nodes.get(&plan_id) else {
                continue;
            };
            for &nid in node_ids {
                subs_by_node.entry(nid).or_default().push(sub.clone());
            }
        }

        // Keep deterministic ordering by user_id across syncs so Rose structural/user fingerprints stay stable.
        for list in subs_by_node.values_mut() {
            list.sort_by_key(|s| s.user_id);
        }

        Ok(Self { subs_by_node })
    }

    /// Merges the node's static manual users (`nodes.users_json`) with active projected subscription users.
    pub fn merged_users_for_node(&self, node: &NodeEntity, node_config: &Value) -> Vec<Value> {
        let mut merged: Vec<Value> = serde_json::from_str(&node.users_json).unwrap_or_default();
        let Some(active_subs) = self.subs_by_node.get(&node.id) else {
            return merged;
        };

        let mut existing_tags: HashSet<String> = merged
            .iter()
            .filter_map(|u| {
                u.get("name")
                    .or_else(|| u.get("username"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
            })
            .collect();

        for sub in active_subs {
            let tag = format!("sub:{}", sub.user_id);
            if existing_tags.contains(&tag) {
                continue;
            }
            if let Some(projected) = project_subscription_user(sub, &node.protocol, node_config) {
                existing_tags.insert(tag);
                merged.push(projected);
            }
        }
        merged
    }
}

/// Pushes zero-downtime `update_users` frames to all online Rose Agents (or a filtered set of machines).
pub async fn sync_online_node_users(
    state: &AppState,
    machine_filter: Option<&HashSet<String>>,
    reason: &str,
) -> AppResult<usize> {
    let projection = SubscriptionProjection::build(state)?;
    let online = state.hub.online_machines().await;
    if online.is_empty() {
        return Ok(0);
    }

    let nodes = state.nodes.list(None)?;
    let mut pushed_nodes = 0usize;
    let mut touched_machines: HashSet<String> = HashSet::new();

    for node in &nodes {
        if !node.enabled || !online.contains(&node.machine_id) {
            continue;
        }
        if let Some(filter) = machine_filter {
            if !filter.contains(&node.machine_id) {
                continue;
            }
        }
        let config: Value = serde_json::from_str(&node.config_json)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        let users = projection.merged_users_for_node(node, &config);
        let ok = state
            .hub
            .send(
                &node.machine_id,
                PanelMessage::UpdateUsers {
                    node_id: node.id as u64,
                    users,
                },
            )
            .await;
        if ok {
            pushed_nodes += 1;
            touched_machines.insert(node.machine_id.clone());
        }
    }

    for mid in touched_machines {
        state.logs.append(
            &mid,
            "update_users",
            None,
            format!("subscription user projection synced ({reason})"),
        );
    }
    Ok(pushed_nodes)
}

/// Computes the effective billing multiplier for `(user_id, node_id)`:
/// - Distributes each endpoint's `rate_multiplier` evenly across all hops in its chain
///   (`rate_multiplier / hops.len()`), taking the maximum weight if a physical node is shared
///   across multiple endpoints in the user's plan.
/// - Normal end-to-end traffic across a k-hop chain sums cleanly to `1 × rate_multiplier`
///   without double-counting, while EVERY hop carries a strictly positive weight (`> 0.0`) so
///   a client that strips `dialer-proxy`/`detour` to connect directly to an entry relay node
///   can never bypass quota accounting.
/// - Stale/disabled users fall back to `1.0` so self-healing eviction always fires.
pub struct BillingWeightMap {
    /// `(user_id, node_id) -> billing multiplier`
    weights: HashMap<(i64, i64), f64>,
}

impl BillingWeightMap {
    pub fn build(state: &AppState) -> AppResult<Self> {
        let now = Utc::now().timestamp();
        let endpoints = state.subscriptions.list_endpoints()?;
        let plans = state.subscriptions.list_plans(false)?;
        let subs = state.subscriptions.list_subscriptions()?;
        let enabled_users: HashSet<i64> = state
            .iam
            .list_users()?
            .into_iter()
            .filter(|u| u.enabled)
            .map(|u| u.id)
            .collect();

        let ep_by_id: HashMap<i64, SubEndpointEntity> = endpoints
            .into_iter()
            .filter(|e| e.enabled)
            .map(|e| (e.id, e))
            .collect();
        let plan_by_id: HashMap<i64, SubPlanEntity> =
            plans.into_iter().map(|p| (p.id, p)).collect();

        let mut weights: HashMap<(i64, i64), f64> = HashMap::new();
        for sub in subs {
            // Only map active enabled subscriptions; stale/disabled users fall back to 1.0
            // so self-healing eviction always fires if they still send traffic on any hop.
            if !enabled_users.contains(&sub.user_id)
                || !is_subscription_effectively_active(&sub, now)
            {
                continue;
            }
            let Some(plan_id) = sub.plan_id else {
                continue;
            };
            let Some(plan) = plan_by_id.get(&plan_id) else {
                continue;
            };
            for ep_id in plan_endpoint_ids(plan) {
                let Some(ep) = ep_by_id.get(&ep_id) else {
                    continue;
                };
                let hops = endpoint_hop_ids(ep);
                if hops.is_empty() {
                    continue;
                }
                let mult = if ep.rate_multiplier.is_finite() && ep.rate_multiplier > 0.0 {
                    ep.rate_multiplier
                } else {
                    1.0
                };
                let per_hop = mult / (hops.len() as f64);
                for nid in hops {
                    let entry = weights.entry((sub.user_id, nid)).or_insert(0.0);
                    if per_hop > *entry {
                        *entry = per_hop;
                    }
                }
            }
        }
        Ok(Self { weights })
    }

    pub fn multiplier(&self, user_id: i64, node_id: i64) -> f64 {
        self.weights
            .get(&(user_id, node_id))
            .copied()
            .unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sub() -> UserSubscriptionEntity {
        UserSubscriptionEntity {
            id: 1,
            user_id: 7,
            plan_id: None,
            status: "active".into(),
            sub_token: "t".into(),
            proxy_uuid: "0f6b9a3c-7c1e-4d6b-9a2f-3c4d5e6f7a8b".into(),
            proxy_password: "pw".into(),
            ss2022_key_16: "AAAAAAAAAAAAAAAAAAAAAA==".into(),
            ss2022_key_32: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".into(),
            traffic_limit_bytes: None,
            used_up: 0,
            used_down: 0,
            speed_limit_bps: None,
            device_limit: None,
            started_at: 0,
            expires_at: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn vision_is_skipped_when_tcp_accepts_proxy_protocol() {
        let reality = json!({ "private_key": "k", "dest": "a:443" });
        assert!(should_use_vless_vision(&json!({ "reality": reality })));
        assert!(should_use_vless_vision(
            &json!({ "reality": reality, "transport": { "type": "tcp" } })
        ));
        assert!(!should_use_vless_vision(&json!({
            "reality": reality,
            "transport": { "type": "tcp", "accept_proxy_protocol": true }
        })));
        assert!(!should_use_vless_vision(
            &json!({ "reality": reality, "transport": { "type": "ws" } })
        ));
        let user = project_subscription_user(
            &sub(),
            "vless",
            &json!({ "reality": reality, "transport": { "accept_proxy_protocol": true } }),
        )
        .unwrap();
        assert!(user.get("flow").is_none());
    }

    #[test]
    fn single_user_shadowsocks_gets_no_subscription_users() {
        let chacha = json!({ "method": "2022-blake3-chacha20-poly1305", "password": "x" });
        assert!(is_single_user_only("shadowsocks", &chacha));
        assert!(project_subscription_user(&sub(), "shadowsocks", &chacha).is_none());

        let aes = json!({ "method": "2022-blake3-aes-256-gcm", "password": "x" });
        assert!(!is_single_user_only("shadowsocks", &aes));
        let user = project_subscription_user(&sub(), "shadowsocks", &aes).unwrap();
        assert_eq!(user["password"], json!(sub().ss2022_key_32));
    }
}
