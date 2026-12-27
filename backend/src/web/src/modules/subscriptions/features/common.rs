use crate::AppState;
use crate::modules::subscriptions::contracts::{
    EndpointHopView, EndpointRelayView, SubEndpointView, SubOrderView, SubPlanView,
    UpsertEndpointReq, UpsertPlanReq, UserSubscriptionView,
};
use crate::modules::subscriptions::forward;
use crate::modules::subscriptions::projection::{
    effective_limits, endpoint_hop_ids, is_subscription_effectively_active, plan_endpoint_ids,
};
use crate::modules::subscriptions::renderer::{
    ClientTarget, LEGACY_SINGBOX_TEMPLATE, RenderMode, build_userinfo_header, client_limit_notice,
    is_legacy_singbox, notice_endpoint, render_subscription, resolve_endpoint,
    unsupported_protocol,
};
use crate::modules::subscriptions::terms::{self, PlanBilling, Term, TrafficReset};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{
    generate_base64_bytes, generate_random_password, generate_sub_token, generate_uuid_v4,
};
use chrono::Utc;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use thorn_data::entities::{
    MachineEntity, NodeEntity, SubEndpointEntity, SubOrderEntity, SubPlanEntity,
    UserSubscriptionEntity,
};

pub(super) const VALID_TEMPLATE_CLIENTS: &[&str] = &["mihomo", "singbox", "surge"];
pub(super) const MAX_PENDING_ORDERS_PER_USER: usize = 5;
const MAX_PRICE_CENTS: i64 = 10_000_000_000;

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
    /// `forward` routes only.
    pub relay: Option<ValidatedRelay>,
    pub chain_json: String,
    pub host_override: Option<String>,
    pub port_override: Option<u16>,
    pub sni_override: Option<String>,
    pub fingerprint: Option<String>,
    pub skip_cert_verify: bool,
    pub rate_multiplier: f64,
    pub sort_order: Option<i64>,
    pub enabled: bool,
    pub client_overrides_json: String,
    pub remark: String,
}

/// The routes a plan offers, in the order set on the routes page rather than the order
/// they were ticked in.
pub(super) fn plan_routes(
    state: &AppState,
    plan: Option<&SubPlanEntity>,
) -> AppResult<Vec<SubEndpointEntity>> {
    let offered: HashSet<i64> = plan
        .map(plan_endpoint_ids)
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut routes = state.subscriptions.list_endpoints()?;
    routes.retain(|ep| offered.contains(&ep.id));
    Ok(routes)
}

/// Checks the plans a route should join exist; `None` means "leave membership alone".
pub(super) fn validate_plan_ids(
    state: &AppState,
    plan_ids: Option<&[i64]>,
) -> AppResult<Option<Vec<i64>>> {
    let Some(ids) = plan_ids else { return Ok(None) };
    let mut out: Vec<i64> = Vec::with_capacity(ids.len());
    for &id in ids {
        state.subscriptions.require_plan(id)?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(Some(out))
}

/// How a forward route is entered.
pub(super) enum ValidatedRelay {
    /// A relay listener the panel keeps on one of its machines.
    Managed {
        entry_machine_id: String,
        port: Option<u16>,
        proxy_protocol: bool,
    },
    /// A forwarder the panel does not run; clients dial the host/port override.
    External {
        proxy_protocol: bool,
        trusted_ips: Vec<String>,
    },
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
    if !matches!(mode.as_str(), "direct" | "chain" | forward::MODE) {
        return Err(AppError::bad_request(
            "mode 仅支持 direct、chain 或 forward",
        ));
    }

    let hop_ids: Vec<i64> = if mode == "direct" || mode == forward::MODE {
        if let Some(nid) = req.node_id {
            vec![nid]
        } else if req.chain_node_ids.len() == 1 {
            req.chain_node_ids.clone()
        } else if mode == forward::MODE {
            return Err(AppError::bad_request("中转线路必须选择 1 个落地节点"));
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
        req.chain_node_ids.clone()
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

    let relay = if mode == forward::MODE {
        let landing = state.nodes.require(hop_ids[0] as u64)?;
        if landing.protocol == "dokodemo" {
            return Err(AppError::bad_request(
                "落地节点不能是 Dokodemo 转发节点，请选择实际提供代理的节点",
            ));
        }
        if forward::managing_route(state, landing.id)?.is_some() {
            return Err(AppError::bad_request("落地节点不能是另一条线路的中转入口"));
        }
        if req.relay_external {
            let host = req.host_override.as_deref().map(str::trim).unwrap_or("");
            if host.is_empty() {
                return Err(AppError::bad_request("外部转发需要填写入口地址"));
            }
            if req.port_override.is_none() {
                return Err(AppError::bad_request("外部转发需要填写入口端口"));
            }
            let trusted_ips = forward::normalize_trusted_ips(&req.relay_trusted_ips)?;
            if req.relay_proxy_protocol {
                if !forward::landing_takes_proxy_protocol(&landing) {
                    return Err(AppError::bad_request(
                        "落地节点无法接收 PROXY protocol（UDP/QUIC、非 TCP 传输或 VLESS Vision），请关闭真实 IP 选项",
                    ));
                }
                if trusted_ips.is_empty() {
                    return Err(AppError::bad_request(
                        "传递真实 IP 需要填写转发的出口 IP，落地只信任这些地址发来的 PROXY 头",
                    ));
                }
            }
            Some(ValidatedRelay::External {
                proxy_protocol: req.relay_proxy_protocol,
                trusted_ips,
            })
        } else {
            let entry = req
                .relay_machine_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::bad_request("中转线路必须选择入口机器"))?;
            let entry = state
                .machines
                .get(entry)?
                .ok_or_else(|| AppError::bad_request(format!("入口机器 {entry} 不存在")))?;
            if entry.machine_id == landing.machine_id {
                return Err(AppError::bad_request(
                    "入口机器和落地节点在同一台机器上，直接用直连线路即可",
                ));
            }
            Some(ValidatedRelay::Managed {
                entry_machine_id: entry.machine_id,
                port: req.relay_port,
                proxy_protocol: req.relay_proxy_protocol,
            })
        }
    } else {
        None
    };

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
        relay,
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
    let relay_external = ep.relay_external && ep.mode == forward::MODE;
    let relay_trusted_ips = forward::external_trusted_ips(&ep);
    let relay = ep
        .relay_node_id
        .filter(|_| ep.mode == forward::MODE)
        .and_then(|id| nodes_by_id.get(&id))
        .map(|n| {
            let m = machines_by_id.get(&n.machine_id);
            let cfg: Value = serde_json::from_str(&n.config_json).unwrap_or_default();
            EndpointRelayView {
                node_id: n.id,
                machine_id: n.machine_id.clone(),
                machine_name: m
                    .map(|x| x.name.clone())
                    .unwrap_or_else(|| n.machine_id.clone()),
                machine_region: m.and_then(|x| x.region.clone()),
                port: n.port,
                target: cfg
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                udp: cfg.get("udp").and_then(Value::as_bool).unwrap_or(false),
                proxy_protocol: cfg
                    .get("send_proxy_protocol")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                enabled: n.enabled,
                online: n.enabled && online.contains(&n.machine_id),
                runtime_status: n.runtime_status.clone(),
                runtime_error: n.runtime_error.clone(),
            }
        });

    SubEndpointView {
        id: ep.id,
        name: ep.name,
        mode: ep.mode,
        node_id: ep.node_id,
        chain_node_ids,
        hops,
        relay,
        relay_proxy_protocol: ep.relay_proxy_protocol,
        relay_external,
        relay_trusted_ips,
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
    pub billing_json: String,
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
    if req.price_cents > MAX_PRICE_CENTS {
        return Err(AppError::bad_request("价格超出允许范围"));
    }
    let duration_days = validate_duration_days(req.duration_days)?;
    let traffic_limit_bytes = validate_opt_traffic_limit(req.traffic_limit_bytes)?;
    let speed_limit_bps = req.speed_limit_bps.filter(|&v| v > 0);
    let device_limit = req.device_limit.filter(|&v| v > 0);
    let billing = req
        .billing
        .validated(req.price_cents, traffic_limit_bytes)?;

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
        billing_json: serde_json::to_string(&billing)
            .map_err(|e| AppError::internal(e.to_string()))?,
    })
}

pub(super) fn to_plan_view(p: SubPlanEntity) -> SubPlanView {
    let endpoint_ids = plan_endpoint_ids(&p);
    let endpoint_count = endpoint_ids.len();
    let billing = PlanBilling::of(&p);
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
        billing,
        created_at: p.created_at,
        updated_at: p.updated_at,
    }
}

/// A plan as payment pages and notifications name it, with the months bought.
pub fn order_title(plan_name: &str, months: i64) -> String {
    if months > 0 {
        format!("{plan_name} · {months} 个月")
    } else {
        plan_name.to_string()
    }
}

pub(super) fn activate_plan_for_user(
    state: &AppState,
    user_id: i64,
    plan: &SubPlanEntity,
    term: Term,
    traffic_override: Option<u64>,
    reset_usage: bool,
) -> AppResult<UserSubscriptionEntity> {
    let now = Utc::now().timestamp();
    let existing = state.subscriptions.get_subscription_by_user(user_id)?;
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

    let activation = terms::grant(
        existing.as_ref(),
        plan,
        term,
        traffic_override,
        reset_usage,
        now,
    );

    let sub = state.subscriptions.upsert_subscription(
        user_id,
        Some(plan.id),
        "active",
        &sub_token,
        &proxy_uuid,
        &proxy_password,
        &ss16,
        &ss32,
        now,
        &activation,
    )?;

    state.sync.changed("subscription activated");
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
    let limits = effective_limits(&s, plan);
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
        speed_limit_bps: limits.speed_bps,
        device_limit: limits.devices,
        own_speed_limit_bps: s.speed_limit_bps,
        own_device_limit: s.device_limit,
        started_at: s.started_at,
        expires_at: s.expires_at,
        reset: TrafficReset::from_columns(&s.reset_kind, s.reset_value),
        next_reset_at: s.next_reset_at,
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
        username: match o.user_id {
            Some(id) => users_by_id.get(&id).cloned().unwrap_or_default(),
            None => o.deleted_username,
        },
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
        coupon_code: o.coupon_code,
        discount_cents: o.discount_cents,
        months: o.months,
    }
}

pub struct SubscriptionOutput {
    pub target: ClientTarget,
    pub content_type: String,
    pub userinfo: String,
    pub body: String,
    /// Lines that made it into `body`.
    pub node_count: usize,
    /// Why lines are missing or unreachable, worded for the administrator.
    pub issues: Vec<String>,
}

/// Addresses that only work inside the machine's own network.
fn is_private_host(host: &str) -> bool {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            let [a, b, ..] = ip.octets();
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || (a == 100 && (64..128).contains(&b))
        }
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        Err(_) => false,
    }
}

/// Legacy DNS servers were removed in sing-box 1.14 and `block` outbounds in 1.13.
fn singbox_profile_is_refused(body: &str) -> bool {
    let Ok(profile) = serde_json::from_str::<Value>(body) else {
        return true;
    };
    let any = |list: &Value, test: fn(&Value) -> bool| {
        list.as_array().is_some_and(|items| items.iter().any(test))
    };
    any(&profile["dns"]["servers"], |s| s.get("address").is_some())
        || any(&profile["outbounds"], |o| o["type"] == "block")
}

pub(super) fn render_for_subscription(
    state: &AppState,
    sub: &UserSubscriptionEntity,
    target_param: Option<&str>,
    mode: RenderMode,
    user_agent: Option<&str>,
    sub_url: &str,
    raw_uri: bool,
) -> AppResult<SubscriptionOutput> {
    let target = ClientTarget::parse(target_param, user_agent);
    let plan = match sub.plan_id {
        Some(pid) => state.subscriptions.get_plan(pid)?,
        None => None,
    };
    let ordered_eps = plan_routes(state, plan.as_ref())?;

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

    let legacy_singbox = target == ClientTarget::SingBox && is_legacy_singbox(user_agent);
    let mut issues = Vec::new();
    if plan.is_none() {
        issues.push("订阅没有关联有效套餐".to_string());
    } else if ordered_eps.is_empty() {
        issues.push("套餐没有包含任何线路，请在「订阅套餐」中勾选线路".to_string());
    }
    let mut client_limited = false;
    let mut resolved = Vec::with_capacity(ordered_eps.len());
    for ep in &ordered_eps {
        let line = match resolve_endpoint(ep, &nodes_by_id, &machines_by_id) {
            Ok(line) => line,
            Err(reason) => {
                issues.push(format!("线路「{}」未下发：{reason}", ep.name));
                continue;
            }
        };
        if let Some(protocol) = unsupported_protocol(target, user_agent, sub, &line) {
            client_limited = true;
            issues.push(format!(
                "线路「{}」未下发：该客户端不支持 {protocol} 协议",
                ep.name
            ));
            continue;
        }
        // Later hops are dialled from the previous hop, so only the entry must be public.
        if let Some(entry) = line.hops.first().filter(|h| is_private_host(&h.server)) {
            issues.push(format!(
                "线路「{}」的地址 {} 是内网地址，外网客户端无法连接，请在机器资料中填写公网地址",
                ep.name, entry.server
            ));
        }
        resolved.push(line);
    }
    let node_count = resolved.len();
    if node_count == 0 {
        resolved.push(notice_endpoint(if client_limited {
            client_limit_notice(target, user_agent)
        } else if ordered_eps.is_empty() {
            "⚠️ 套餐里还没有线路，请联系管理员"
        } else {
            "⚠️ 线路暂时不可用，请联系管理员"
        }));
    }
    let custom_tpl = match mode {
        RenderMode::Full => state
            .subscriptions
            .get_template(target.as_str())?
            .map(|t| t.content)
            .or_else(|| legacy_singbox.then(|| LEGACY_SINGBOX_TEMPLATE.to_string())),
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
    if target == ClientTarget::SingBox
        && mode == RenderMode::Full
        && !legacy_singbox
        && singbox_profile_is_refused(&rendered.body)
    {
        issues.push(
            "自定义 sing-box 模板不是有效 JSON，或使用了新版已移除的写法（DNS address / block 出站），\
             客户端会拒绝整份配置，请在「系统设置」中修改或重置模板"
                .to_string(),
        );
    }
    let userinfo = build_userinfo_header(sub);
    Ok(SubscriptionOutput {
        target,
        content_type: rendered.content_type.to_string(),
        userinfo,
        body: rendered.body,
        node_count,
        issues,
    })
}
