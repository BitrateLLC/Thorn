use crate::AppState;
use crate::modules::subscriptions::contracts::{
    EndpointHopView, SubEndpointView, SubOrderView, SubPlanView, UpsertEndpointReq, UpsertPlanReq,
    UserSubscriptionView,
};
use crate::modules::subscriptions::projection::{
    endpoint_hop_ids, is_subscription_effectively_active, plan_endpoint_ids, sync_online_node_users,
};
use crate::modules::subscriptions::renderer::{
    ClientTarget, RenderMode, build_userinfo_header, render_subscription, resolve_endpoints,
};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{
    generate_base64_bytes, generate_random_password, generate_sub_token, generate_uuid_v4,
};
use chrono::Utc;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use thorn_data::entities::{
    MachineEntity, NodeEntity, SubEndpointEntity, SubOrderEntity, SubPlanEntity,
    UserSubscriptionEntity,
};

pub(super) const VALID_TEMPLATE_CLIENTS: &[&str] = &["mihomo", "singbox", "surge"];
pub(super) const MAX_PENDING_ORDERS_PER_USER: usize = 5;

pub(super) fn validate_opt_traffic_limit(raw: Option<u64>) -> AppResult<Option<u64>> {
    match raw {
        None | Some(0) => Ok(None),
        Some(v) if v > i64::MAX as u64 => Err(AppError::bad_request("流量上限超出允许范围")),
        Some(v) => Ok(Some(v)),
    }
}

pub(super) fn validate_duration_days(days: i64) -> AppResult<i64> {
    if !(0..=36_500).contains(&days) {
        return Err(AppError::bad_request(
            "有效天数需在 0~36500 之间（0 表示永久）",
        ));
    }
    Ok(days)
}

pub(super) struct ValidatedEndpoint {
    pub name: String,
    pub mode: String,
    pub exit_node_id: Option<i64>,
    pub chain_json: String,
    pub host_override: Option<String>,
    pub port_override: Option<u16>,
    pub sni_override: Option<String>,
    pub fingerprint: Option<String>,
    pub skip_cert_verify: bool,
    pub rate_multiplier: f64,
    pub sort_order: i64,
    pub enabled: bool,
    pub client_overrides_json: String,
    pub remark: String,
}

pub(super) fn validate_endpoint_req(
    state: &AppState,
    req: UpsertEndpointReq,
) -> AppResult<ValidatedEndpoint> {
    let name = req.name.trim().to_string();
    if name.is_empty() || name.len() > 120 {
        return Err(AppError::bad_request("线路名称长度需在 1~120 字符之间"));
    }
    let mode = req.mode.trim().to_ascii_lowercase();
    if mode != "direct" && mode != "chain" {
        return Err(AppError::bad_request("mode 仅支持 direct 或 chain"));
    }

    let hop_ids: Vec<i64> = if mode == "direct" {
        if let Some(nid) = req.node_id {
            vec![nid]
        } else if req.chain_node_ids.len() == 1 {
            req.chain_node_ids
        } else {
            return Err(AppError::bad_request("直连线路必须选择 1 个物理节点"));
        }
    } else {
        if req.chain_node_ids.len() < 2 {
            return Err(AppError::bad_request(
                "链式 Relay 线路至少需要选择 2 个物理节点（前置中转 -> 落地出口）",
            ));
        }
        if req.chain_node_ids.len() > 5 {
            return Err(AppError::bad_request("链式 Relay 线路最多支持 5 跳"));
        }
        req.chain_node_ids
    };

    let mut seen = HashSet::new();
    for &nid in &hop_ids {
        if !seen.insert(nid) {
            return Err(AppError::bad_request(format!(
                "链式代理中不能重复出现同一个物理节点 #{nid}"
            )));
        }
        if nid <= 0 || state.nodes.get(nid as u64)?.is_none() {
            return Err(AppError::bad_request(format!("物理节点 #{nid} 不存在")));
        }
    }

    if !req.rate_multiplier.is_finite() || req.rate_multiplier <= 0.0 || req.rate_multiplier > 100.0
    {
        return Err(AppError::bad_request("倍率必须在 (0, 100] 范围内"));
    }
    if let Some(port) = req.port_override {
        if port == 0 {
            return Err(AppError::bad_request("覆写端口必须为 1~65535"));
        }
    }
    if !req.client_overrides.is_object() {
        return Err(AppError::bad_request(
            "client_overrides 必须是 JSON 对象（如 {\"mihomo\": {...}}）",
        ));
    }

    let clean_opt = |s: Option<String>| -> Option<String> {
        s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    };

    Ok(ValidatedEndpoint {
        name,
        mode,
        exit_node_id: hop_ids.last().copied(),
        chain_json: serde_json::to_string(&hop_ids).unwrap_or_else(|_| "[]".into()),
        host_override: clean_opt(req.host_override),
        port_override: req.port_override,
        sni_override: clean_opt(req.sni_override),
        fingerprint: clean_opt(req.fingerprint),
        skip_cert_verify: req.skip_cert_verify,
        rate_multiplier: req.rate_multiplier,
        sort_order: req.sort_order,
        enabled: req.enabled,
        client_overrides_json: serde_json::to_string(&req.client_overrides)
            .unwrap_or_else(|_| "{}".into()),
        remark: req.remark.trim().to_string(),
    })
}

pub(super) async fn get_endpoint_view(
    state: &AppState,
    ep: SubEndpointEntity,
) -> AppResult<SubEndpointView> {
    let nodes = state.nodes.list(None)?;
    let machines = state.machines.list()?;
    let online = state.hub.online_machines().await;
    let nodes_by_id: HashMap<i64, NodeEntity> = nodes.into_iter().map(|n| (n.id, n)).collect();
    let machines_by_id: HashMap<String, MachineEntity> = machines
        .into_iter()
        .map(|m| (m.machine_id.clone(), m))
        .collect();
    Ok(to_endpoint_view(ep, &nodes_by_id, &machines_by_id, &online))
}

pub(super) fn to_endpoint_view(
    ep: SubEndpointEntity,
    nodes_by_id: &HashMap<i64, NodeEntity>,
    machines_by_id: &HashMap<String, MachineEntity>,
    online: &HashSet<String>,
) -> SubEndpointView {
    let chain_node_ids = endpoint_hop_ids(&ep);
    let hops = chain_node_ids
        .iter()
        .filter_map(|nid| {
            let n = nodes_by_id.get(nid)?;
            let m = machines_by_id.get(&n.machine_id);
            Some(EndpointHopView {
                node_id: n.id,
                machine_id: n.machine_id.clone(),
                machine_name: m
                    .map(|x| x.name.clone())
                    .unwrap_or_else(|| n.machine_id.clone()),
                machine_region: m.and_then(|x| x.region.clone()),
                node_name: n.name.clone(),
                protocol: n.protocol.clone(),
                port: n.port,
                enabled: n.enabled,
                online: n.enabled && online.contains(&n.machine_id),
            })
        })
        .collect();
    let client_overrides: Value = serde_json::from_str(&ep.client_overrides_json)
        .unwrap_or_else(|_| Value::Object(Default::default()));

    SubEndpointView {
        id: ep.id,
        name: ep.name,
        mode: ep.mode,
        node_id: ep.node_id,
        chain_node_ids,
        hops,
        host_override: ep.host_override,
        port_override: ep.port_override,
        sni_override: ep.sni_override,
        fingerprint: ep.fingerprint,
        skip_cert_verify: ep.skip_cert_verify,
        rate_multiplier: ep.rate_multiplier,
        sort_order: ep.sort_order,
        enabled: ep.enabled,
        client_overrides,
        remark: ep.remark,
        created_at: ep.created_at,
        updated_at: ep.updated_at,
    }
}

pub(super) struct ValidatedPlan {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub price_cents: i64,
    pub currency: String,
    pub duration_days: i64,
    pub traffic_limit_bytes: Option<u64>,
    pub speed_limit_bps: Option<u64>,
    pub device_limit: Option<u32>,
    pub endpoint_ids_json: String,
    pub visible: bool,
    pub enabled: bool,
    pub sort_order: i64,
}

pub(super) fn validate_plan_req(state: &AppState, req: UpsertPlanReq) -> AppResult<ValidatedPlan> {
    let slug = req.slug.trim().to_ascii_lowercase();
    if slug.is_empty()
        || slug.len() > 64
        || !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::bad_request(
            "套餐标识 slug 仅支持 1~64 位字母、数字、-、_",
        ));
    }
    let name = req.name.trim().to_string();
    if name.is_empty() || name.len() > 100 {
        return Err(AppError::bad_request("套餐名称长度需在 1~100 字符之间"));
    }
    if req.price_cents < 0 {
        return Err(AppError::bad_request("价格不能为负数"));
    }
    let duration_days = validate_duration_days(req.duration_days)?;
    let traffic_limit_bytes = validate_opt_traffic_limit(req.traffic_limit_bytes)?;
    let speed_limit_bps = req.speed_limit_bps.filter(|&v| v > 0);
    let device_limit = req.device_limit.filter(|&v| v > 0);

    let mut clean_eps = Vec::new();
    let mut seen = HashSet::new();
    for eid in req.endpoint_ids {
        if seen.insert(eid) {
            let _ = state.subscriptions.require_endpoint(eid)?;
            clean_eps.push(eid);
        }
    }
    let currency = req.currency.trim().to_ascii_uppercase();
    let currency = if currency.is_empty() {
        "CNY".to_string()
    } else {
        currency
    };

    Ok(ValidatedPlan {
        slug,
        name,
        description: req.description.trim().to_string(),
        price_cents: req.price_cents,
        currency,
        duration_days,
        traffic_limit_bytes,
        speed_limit_bps,
        device_limit,
        endpoint_ids_json: serde_json::to_string(&clean_eps).unwrap_or_else(|_| "[]".into()),
        visible: req.visible,
        enabled: req.enabled,
        sort_order: req.sort_order,
    })
}

pub(super) fn to_plan_view(p: SubPlanEntity) -> SubPlanView {
    let endpoint_ids = plan_endpoint_ids(&p);
    let endpoint_count = endpoint_ids.len();
    SubPlanView {
        id: p.id,
        slug: p.slug,
        name: p.name,
        description: p.description,
        price_cents: p.price_cents,
        currency: p.currency,
        duration_days: p.duration_days,
        traffic_limit_bytes: p.traffic_limit_bytes,
        speed_limit_bps: p.speed_limit_bps,
        device_limit: p.device_limit,
        endpoint_ids,
        endpoint_count,
        visible: p.visible,
        enabled: p.enabled,
        sort_order: p.sort_order,
        created_at: p.created_at,
        updated_at: p.updated_at,
    }
}

pub(super) async fn activate_plan_for_user(
    state: &AppState,
    user_id: i64,
    plan: &SubPlanEntity,
    duration_override: Option<i64>,
    traffic_override: Option<u64>,
    reset_usage: bool,
) -> AppResult<UserSubscriptionEntity> {
    let now = Utc::now().timestamp();
    let existing = state.subscriptions.get_subscription_by_user(user_id)?;
    let duration_days = duration_override.unwrap_or(plan.duration_days).max(0);
    let expires_at = if duration_days == 0 {
        None
    } else {
        let base = existing
            .as_ref()
            .filter(|e| e.plan_id == Some(plan.id) && e.expires_at.is_some_and(|exp| exp > now))
            .and_then(|e| e.expires_at)
            .unwrap_or(now);
        Some(base.saturating_add(duration_days * 86_400))
    };

    let sub_token = existing
        .as_ref()
        .map(|e| e.sub_token.clone())
        .unwrap_or_else(generate_sub_token);
    let proxy_uuid = existing
        .as_ref()
        .map(|e| e.proxy_uuid.clone())
        .unwrap_or_else(generate_uuid_v4);
    let proxy_password = existing
        .as_ref()
        .map(|e| e.proxy_password.clone())
        .unwrap_or_else(|| generate_random_password(24));
    let ss16 = existing
        .as_ref()
        .map(|e| e.ss2022_key_16.clone())
        .unwrap_or_else(|| generate_base64_bytes(16));
    let ss32 = existing
        .as_ref()
        .map(|e| e.ss2022_key_32.clone())
        .unwrap_or_else(|| generate_base64_bytes(32));

    let traffic_limit = traffic_override
        .or(plan.traffic_limit_bytes)
        .filter(|&v| v > 0);
    let should_reset = reset_usage
        || existing
            .as_ref()
            .is_some_and(|e| e.plan_id != Some(plan.id) || e.status != "active");

    let sub = state.subscriptions.upsert_subscription(
        user_id,
        Some(plan.id),
        "active",
        &sub_token,
        &proxy_uuid,
        &proxy_password,
        &ss16,
        &ss32,
        traffic_limit,
        plan.speed_limit_bps,
        plan.device_limit,
        now,
        expires_at,
        should_reset,
    )?;

    let _ = sync_online_node_users(state, None, "subscription activated").await;
    Ok(sub)
}

pub(super) fn to_sub_view(
    s: UserSubscriptionEntity,
    username: Option<&str>,
    display_name: Option<&str>,
    plan: Option<&SubPlanEntity>,
    now: i64,
) -> UserSubscriptionView {
    let effective_active = is_subscription_effectively_active(&s, now);
    UserSubscriptionView {
        id: s.id,
        user_id: s.user_id,
        username: username.unwrap_or("").to_string(),
        display_name: display_name.unwrap_or("").to_string(),
        plan_id: s.plan_id,
        plan_name: plan.map(|p| p.name.clone()),
        status: s.status,
        effective_active,
        sub_token: s.sub_token,
        proxy_uuid: s.proxy_uuid,
        traffic_limit_bytes: s.traffic_limit_bytes,
        used_up: s.used_up,
        used_down: s.used_down,
        speed_limit_bps: s.speed_limit_bps,
        device_limit: s.device_limit,
        started_at: s.started_at,
        expires_at: s.expires_at,
        endpoint_count: plan.map(|p| plan_endpoint_ids(p).len()).unwrap_or(0),
        created_at: s.created_at,
        updated_at: s.updated_at,
    }
}

pub(super) fn to_order_view(
    o: SubOrderEntity,
    users_by_id: &HashMap<i64, String>,
    plans_by_id: &HashMap<i64, String>,
) -> SubOrderView {
    let meta: Value = serde_json::from_str(&o.metadata_json).unwrap_or(Value::Null);
    let payment_instructions = meta
        .get("instructions")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let checkout_url = meta
        .get("checkout_url")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    SubOrderView {
        id: o.id,
        order_no: o.order_no,
        user_id: o.user_id,
        username: users_by_id.get(&o.user_id).cloned().unwrap_or_default(),
        plan_id: o.plan_id,
        plan_name: plans_by_id.get(&o.plan_id).cloned().unwrap_or_default(),
        amount_cents: o.amount_cents,
        currency: o.currency,
        payment_provider: o.payment_provider,
        provider_trade_no: o.provider_trade_no,
        status: o.status,
        paid_at: o.paid_at,
        payment_instructions,
        checkout_url,
        created_at: o.created_at,
        updated_at: o.updated_at,
    }
}

pub(super) fn render_for_subscription(
    state: &AppState,
    sub: &UserSubscriptionEntity,
    target_param: Option<&str>,
    mode: RenderMode,
    user_agent: Option<&str>,
    sub_url: &str,
    raw_uri: bool,
) -> AppResult<(ClientTarget, String, String, String)> {
    let target = ClientTarget::parse(target_param, user_agent);
    let plan = match sub.plan_id {
        Some(pid) => state.subscriptions.get_plan(pid)?,
        None => None,
    };
    let allowed_ep_ids: Vec<i64> = plan.as_ref().map(plan_endpoint_ids).unwrap_or_default();
    let all_endpoints = state.subscriptions.list_endpoints()?;
    let ep_by_id: HashMap<i64, SubEndpointEntity> =
        all_endpoints.into_iter().map(|e| (e.id, e)).collect();

    let ordered_eps: Vec<SubEndpointEntity> = allowed_ep_ids
        .into_iter()
        .filter_map(|id| ep_by_id.get(&id).cloned())
        .collect();

    let nodes_by_id: HashMap<i64, NodeEntity> = state
        .nodes
        .list(None)?
        .into_iter()
        .map(|n| (n.id, n))
        .collect();
    let machines_by_id: HashMap<String, MachineEntity> = state
        .machines
        .list()?
        .into_iter()
        .map(|m| (m.machine_id.clone(), m))
        .collect();

    let resolved = resolve_endpoints(&ordered_eps, &nodes_by_id, &machines_by_id);
    let custom_tpl = match mode {
        RenderMode::Full => state
            .subscriptions
            .get_template(target.as_str())?
            .map(|t| t.content),
        RenderMode::Provider => None,
    };
    let rendered = render_subscription(
        target,
        mode,
        sub,
        &resolved,
        custom_tpl.as_deref(),
        sub_url,
        raw_uri,
    );
    let userinfo = build_userinfo_header(sub);
    Ok((
        target,
        rendered.content_type.to_string(),
        userinfo,
        rendered.body,
    ))
}
