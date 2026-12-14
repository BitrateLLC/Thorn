//! Official-spec multi-client subscription renderer supporting:
//! - Mihomo / Clash Meta (`dialer-proxy` chained relay, pure-Rust YAML)
//! - sing-box (`detour` chained relay, JSON)
//! - Surge (`underlying-proxy` chained relay, `#!MANAGED-CONFIG` INI)
//! - Shadowrocket (Base64 URI list with `chain=` relay parameter)
//! - Generic URI / V2RayN (Base64 or raw newline-separated share URIs)

use crate::modules::subscriptions::projection::{
    is_single_user_only, should_use_vless_vision, ss2022_key_for_method,
};
use crate::shared::rose_schema::derive_reality_public_key;
use crate::shared::security::{base64_encode, url_encode};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use thorn_data::entities::{MachineEntity, NodeEntity, SubEndpointEntity, UserSubscriptionEntity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderMode {
    Full,
    Provider,
}

impl RenderMode {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("provider" | "nodes" | "pure") => Self::Provider,
            _ => Self::Full,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientTarget {
    Mihomo,
    SingBox,
    Surge,
    Shadowrocket,
    Uri,
}

impl ClientTarget {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mihomo => "mihomo",
            Self::SingBox => "singbox",
            Self::Surge => "surge",
            Self::Shadowrocket => "shadowrocket",
            Self::Uri => "uri",
        }
    }

    pub fn content_type(&self) -> &'static str {
        match self {
            Self::Mihomo => "text/yaml; charset=utf-8",
            Self::SingBox => "application/json; charset=utf-8",
            Self::Surge | Self::Shadowrocket | Self::Uri => "text/plain; charset=utf-8",
        }
    }

    pub fn file_ext(&self) -> &'static str {
        match self {
            Self::Mihomo => "yaml",
            Self::SingBox => "json",
            Self::Surge => "conf",
            Self::Shadowrocket | Self::Uri => "txt",
        }
    }

    pub fn parse(raw: Option<&str>, user_agent: Option<&str>) -> Self {
        if let Some(t) = raw.map(str::trim).filter(|s| !s.is_empty()) {
            match t.to_ascii_lowercase().as_str() {
                "mihomo" | "clash" | "clashmeta" | "clash-meta" | "stash" => return Self::Mihomo,
                "singbox" | "sing-box" | "sfa" | "sfi" | "sfm" => return Self::SingBox,
                "surge" => return Self::Surge,
                "shadowrocket" | "rocket" => return Self::Shadowrocket,
                "uri" | "v2ray" | "v2rayn" | "v2rayng" | "base64" => return Self::Uri,
                _ => {}
            }
        }
        if let Some(ua) = user_agent {
            let lower = ua.to_ascii_lowercase();
            if lower.contains("clash")
                || lower.contains("mihomo")
                || lower.contains("stash")
                || lower.contains("flclash")
            {
                return Self::Mihomo;
            }
            if lower.contains("sing-box")
                || lower.contains("singbox")
                || lower.contains("sfa")
                || lower.contains("sfi")
                || lower.contains("sfm")
            {
                return Self::SingBox;
            }
            if lower.contains("surge") {
                return Self::Surge;
            }
            if lower.contains("shadowrocket") {
                return Self::Shadowrocket;
            }
        }
        Self::Uri
    }
}

pub fn default_template(client_type: &str) -> Option<(&'static str, &'static str)> {
    match client_type {
        "mihomo" => Some((
            "Mihomo (Clash Meta) 默认模板",
            r#"mixed-port: 7890
allow-lan: false
mode: rule
log-level: info
ipv6: true
unified-delay: true
tcp-concurrent: true

dns:
  enable: true
  enhanced-mode: fake-ip
  fake-ip-range: 198.18.0.1/16
  nameserver:
    - https://doh.pub/dns-query
    - https://dns.alidns.com/dns-query
  fallback:
    - https://1.1.1.1/dns-query
    - https://8.8.8.8/dns-query

proxies:
{{PROXIES}}

proxy-groups:
  - name: "🚀 节点选择"
    type: select
    proxies:
      - "♻️ 自动选择"
      - DIRECT
{{PROXY_NAMES}}

  - name: "♻️ 自动选择"
    type: url-test
    url: http://www.gstatic.com/generate_204
    interval: 300
    tolerance: 50
    proxies:
{{URLTEST_NAMES}}

rules:
  - GEOIP,LAN,DIRECT,no-resolve
  - GEOIP,CN,DIRECT,no-resolve
  - MATCH,🚀 节点选择
"#,
        )),
        "singbox" => Some((
            "sing-box 默认模板",
            r#"{
  "log": {
    "level": "info",
    "timestamp": true
  },
  "dns": {
    "servers": [
      { "type": "https", "tag": "dns-remote", "server": "1.1.1.1", "detour": "🚀 节点选择" },
      { "type": "https", "tag": "dns-local", "server": "223.5.5.5" }
    ],
    "final": "dns-remote"
  },
  "inbounds": [
    {
      "type": "mixed",
      "tag": "mixed-in",
      "listen": "127.0.0.1",
      "listen_port": 7890
    }
  ],
  "outbounds": [
    {
      "type": "selector",
      "tag": "🚀 节点选择",
      "outbounds": ["♻️ 自动选择", "direct"{{PROXY_TAGS_COMMA}}],
      "default": "♻️ 自动选择"
    },
    {
      "type": "urltest",
      "tag": "♻️ 自动选择",
      "outbounds": [{{PROXY_TAGS}}],
      "url": "http://www.gstatic.com/generate_204",
      "interval": "5m"
    }{{OUTBOUNDS_COMMA}},
    { "type": "direct", "tag": "direct" }
  ],
  "route": {
    "rules": [
      { "ip_is_private": true, "outbound": "direct" }
    ],
    "final": "🚀 节点选择",
    "default_domain_resolver": "dns-local",
    "auto_detect_interface": true
  }
}
"#,
        )),
        "surge" => Some((
            "Surge 默认模板",
            r#"#!MANAGED-CONFIG {{SUB_URL}} interval=43200 strict=false

[General]
loglevel = notify
dns-server = 223.5.5.5, 119.29.29.29, system
skip-proxy = 127.0.0.1, 192.168.0.0/16, 10.0.0.0/8, 172.16.0.0/12, localhost, *.local

[Proxy]
DIRECT = direct
{{PROXIES}}

[Proxy Group]
🚀 节点选择 = select, ♻️ 自动选择, DIRECT{{PROXY_NAMES_COMMA}}
♻️ 自动选择 = url-test{{URLTEST_NAMES_COMMA}}, url=http://www.gstatic.com/generate_204, interval=300, tolerance=50

[Rule]
IP-CIDR,127.0.0.0/8,DIRECT,no-resolve
IP-CIDR,10.0.0.0/8,DIRECT,no-resolve
IP-CIDR,172.16.0.0/12,DIRECT,no-resolve
IP-CIDR,192.168.0.0/16,DIRECT,no-resolve
GEOIP,CN,DIRECT
FINAL,🚀 节点选择,dns-failed
"#,
        )),
        _ => None,
    }
}

/// Same routing as the default sing-box template in the DNS syntax used before 1.12.
/// sing-box 1.14 refuses that syntax, while releases before 1.12 do not know the new one.
pub const LEGACY_SINGBOX_TEMPLATE: &str = r#"{
  "log": {
    "level": "info",
    "timestamp": true
  },
  "dns": {
    "servers": [
      { "tag": "dns-remote", "address": "https://1.1.1.1/dns-query", "detour": "🚀 节点选择" },
      { "tag": "dns-local", "address": "https://223.5.5.5/dns-query", "detour": "direct" }
    ],
    "rules": [
      { "outbound": "any", "server": "dns-local" }
    ],
    "final": "dns-remote"
  },
  "inbounds": [
    {
      "type": "mixed",
      "tag": "mixed-in",
      "listen": "127.0.0.1",
      "listen_port": 7890
    }
  ],
  "outbounds": [
    {
      "type": "selector",
      "tag": "🚀 节点选择",
      "outbounds": ["♻️ 自动选择", "direct"{{PROXY_TAGS_COMMA}}],
      "default": "♻️ 自动选择"
    },
    {
      "type": "urltest",
      "tag": "♻️ 自动选择",
      "outbounds": [{{PROXY_TAGS}}],
      "url": "http://www.gstatic.com/generate_204",
      "interval": "5m"
    }{{OUTBOUNDS_COMMA}},
    { "type": "direct", "tag": "direct" }
  ],
  "route": {
    "rules": [
      { "ip_is_private": true, "outbound": "direct" }
    ],
    "final": "🚀 节点选择",
    "auto_detect_interface": true
  }
}
"#;

/// Version following `name` in a User-Agent, e.g. (1, 11, 4) in `SFI (sing-box 1.11.4; ...)`.
fn core_version(user_agent: Option<&str>, name: &str) -> Option<(u32, u32, u32)> {
    let ua = user_agent?.to_ascii_lowercase();
    let (_, rest) = ua.split_once(name)?;
    let mut parts = rest
        .trim_start_matches([' ', '/', 'v'])
        .split(|c: char| !c.is_ascii_digit())
        .map(str::parse::<u32>);
    let major = parts.next()?.ok()?;
    let minor = parts.next()?.ok()?;
    Some((major, minor, parts.next().and_then(Result::ok).unwrap_or(0)))
}

/// Whether the User-Agent names a sing-box core older than 1.12, e.g. `SFI (sing-box 1.11.4; ...)`.
pub fn is_legacy_singbox(user_agent: Option<&str>) -> bool {
    core_version(user_agent, "sing-box").is_some_and(|v| v < (1, 12, 0))
}

/// Whether the User-Agent names a core that predates Snell v6. Such a core rejects the whole
/// profile over one unknown proxy. Apps that only report their own version are assumed current.
fn lacks_snell_v6(target: ClientTarget, user_agent: Option<&str>) -> bool {
    let older = |name, min| core_version(user_agent, name).is_some_and(|v| v < min);
    match target {
        ClientTarget::SingBox => older("sing-box", (1, 14, 0)),
        ClientTarget::Mihomo => older("mihomo/", (1, 19, 34)) || older("clash.meta/", (1, 19, 34)),
        _ => false,
    }
}

/// Resolved hop data ready to compile into any proxy client format.
#[derive(Debug, Clone)]
pub struct ResolvedHop {
    pub node: NodeEntity,
    pub config: Value,
    pub server: String,
    pub port: u16,
    pub sni: Option<String>,
    pub fingerprint: Option<String>,
    pub skip_cert_verify: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedEndpoint {
    pub endpoint: SubEndpointEntity,
    pub hops: Vec<ResolvedHop>,
    pub overrides: Value,
}

pub fn resolve_machine_host(machine: &MachineEntity) -> Option<String> {
    if let Some(h) = machine
        .public_host
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(h.to_string());
    }
    if let Some(v4) = machine
        .ipv4
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(v4.to_string());
    }
    if let Some(v6) = machine
        .ipv6
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(v6.to_string());
    }
    machine.remote_addr.as_deref().and_then(|addr| {
        if let Some(rest) = addr.strip_prefix('[') {
            rest.split_once(']').map(|(ip, _)| ip.to_string())
        } else {
            addr.rsplit_once(':')
                .map(|(ip, _)| ip.to_string())
                .or_else(|| Some(addr.to_string()))
        }
    })
}

/// Resolves one published line, or explains (for the administrator) why clients will not get it.
pub fn resolve_endpoint(
    ep: &SubEndpointEntity,
    nodes_by_id: &HashMap<i64, NodeEntity>,
    machines_by_id: &HashMap<String, MachineEntity>,
) -> Result<ResolvedEndpoint, String> {
    if !ep.enabled {
        return Err("线路已停用".into());
    }
    let mut hop_ids: Vec<i64> = serde_json::from_str(&ep.chain_node_ids_json).unwrap_or_default();
    if hop_ids.is_empty() {
        hop_ids.extend(ep.node_id);
    }
    if hop_ids.is_empty() {
        return Err("线路没有关联节点".into());
    }
    // Forward routes: clients dial the entry machine's relay listener, which carries their
    // traffic to the landing node unchanged.
    // External entries are reached through the host/port override like any entry hop.
    let relay_entry = if ep.mode == super::forward::MODE && !ep.relay_external {
        let relay = ep
            .relay_node_id
            .and_then(|id| nodes_by_id.get(&id))
            .ok_or("中转入口已不存在（入口机器被删除？），请重新保存线路")?;
        if !relay.enabled {
            return Err("中转入口已停用".into());
        }
        let machine = machines_by_id
            .get(&relay.machine_id)
            .ok_or("中转入口所属机器不存在")?;
        let host = resolve_machine_host(machine).ok_or_else(|| {
            format!(
                "入口机器「{}」没有可用地址：Agent 从未上线，也没有填写客户端连接域名 / 公网 IP",
                machine.name
            )
        })?;
        Some((host, relay.port))
    } else {
        None
    };
    let mut hops = Vec::with_capacity(hop_ids.len());
    for (idx, nid) in hop_ids.iter().enumerate() {
        let node = nodes_by_id
            .get(nid)
            .ok_or_else(|| format!("节点 #{nid} 已被删除"))?;
        if !node.enabled {
            return Err(format!("节点「{}」已禁用", node.name));
        }
        let machine = machines_by_id
            .get(&node.machine_id)
            .ok_or_else(|| format!("节点「{}」所属机器不存在", node.name))?;
        let is_entry = idx == 0;
        let is_exit = idx + 1 == hop_ids.len();
        let mut config: Value = serde_json::from_str(&node.config_json)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        // The agent never carries subscription users on this node, so a link would not work.
        if is_single_user_only(&node.protocol, &config) {
            return Err(format!("节点「{}」的加密方式不支持多用户", node.name));
        }
        // The stored public key is optional and hand-editable, but clients drop the whole
        // profile over a missing or malformed one. The private key is the source of truth.
        if let Some(reality) = config.get_mut("reality").and_then(Value::as_object_mut)
            && let Some(public_key) = reality
                .get("private_key")
                .and_then(Value::as_str)
                .and_then(derive_reality_public_key)
        {
            reality.insert("public_key".into(), Value::String(public_key));
        }

        // Host/port override applies to entry hop (for single-hop direct, entry == exit).
        let host_override = ep
            .host_override
            .as_deref()
            .map(str::trim)
            .filter(|s| is_entry && !s.is_empty())
            .map(ToOwned::to_owned);
        let entry_relay = relay_entry.as_ref().filter(|_| is_entry);
        let server = host_override
            .or_else(|| entry_relay.map(|(host, _)| host.clone()))
            .or_else(|| resolve_machine_host(machine))
            .ok_or_else(|| {
                format!(
                    "机器「{}」没有可用地址：Agent 从未上线，也没有填写客户端连接域名 / 公网 IP",
                    machine.name
                )
            })?;
        let port = if is_entry {
            ep.port_override
                .or(entry_relay.map(|(_, port)| *port))
                .unwrap_or(node.port)
        } else {
            node.port
        };
        let default_sni = extract_default_sni(&config);
        let sni = if is_exit {
            ep.sni_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or(default_sni)
        } else {
            default_sni
        };
        let fingerprint = if is_exit {
            ep.fingerprint
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        } else {
            None
        };
        hops.push(ResolvedHop {
            node: node.clone(),
            config,
            server,
            port,
            sni,
            fingerprint,
            skip_cert_verify: ep.skip_cert_verify,
        });
    }
    let overrides: Value = serde_json::from_str(&ep.client_overrides_json)
        .unwrap_or_else(|_| Value::Object(Default::default()));
    Ok(ResolvedEndpoint {
        endpoint: ep.clone(),
        hops,
        overrides,
    })
}

/// First hop protocol that cannot be written for a Mihomo or sing-box profile.
pub fn unsupported_protocol<'a>(
    target: ClientTarget,
    user_agent: Option<&str>,
    sub: &UserSubscriptionEntity,
    ep: &'a ResolvedEndpoint,
) -> Option<&'a str> {
    let legacy_singbox = is_legacy_singbox(user_agent);
    let no_snell_v6 = lacks_snell_v6(target, user_agent);
    ep.hops
        .iter()
        .find(|hop| match target {
            ClientTarget::Mihomo | ClientTarget::SingBox
                if no_snell_v6 && is_snell_v6(&hop.node.protocol, &hop.config) =>
            {
                true
            }
            ClientTarget::Mihomo => build_mihomo_hop("", hop, sub, None).is_none(),
            // AnyTLS arrived in sing-box 1.12; an unknown outbound type voids the whole profile.
            ClientTarget::SingBox => {
                (legacy_singbox && hop.node.protocol.eq_ignore_ascii_case("anytls"))
                    || build_singbox_hop("", hop, sub, None).is_none()
            }
            _ => false,
        })
        .map(|hop| hop.node.protocol.as_str())
}

/// A dead line whose name tells the subscriber why a profile has no nodes.
///
/// An empty profile looks valid and sends all traffic out directly, so nobody notices. Plain
/// Shadowsocks is the one protocol that every client format here can express.
pub fn notice_endpoint(text: &str) -> ResolvedEndpoint {
    let node = NodeEntity {
        id: 0,
        machine_id: String::new(),
        name: text.to_string(),
        tag: "notice".into(),
        protocol: "shadowsocks".into(),
        listen: String::new(),
        port: 1,
        enabled: true,
        config_json: String::new(),
        users_json: String::new(),
        runtime_status: String::new(),
        runtime_error: None,
        active_conns: 0,
        total_conns: 0,
        total_up: 0,
        total_down: 0,
        online_users_json: String::new(),
        last_report_at: None,
        created_at: 0,
        updated_at: 0,
    };
    let endpoint = SubEndpointEntity {
        id: 0,
        name: text.to_string(),
        mode: "direct".into(),
        node_id: None,
        chain_node_ids_json: "[]".into(),
        relay_node_id: None,
        relay_proxy_protocol: false,
        relay_external: false,
        relay_trusted_ips_json: "[]".into(),
        host_override: None,
        port_override: None,
        sni_override: None,
        fingerprint: None,
        skip_cert_verify: false,
        rate_multiplier: 1.0,
        sort_order: 0,
        enabled: true,
        client_overrides_json: "{}".into(),
        remark: String::new(),
        created_at: 0,
        updated_at: 0,
    };
    ResolvedEndpoint {
        endpoint,
        hops: vec![ResolvedHop {
            node,
            config: json!({ "method": "aes-128-gcm" }),
            server: "127.0.0.1".into(),
            port: 1,
            sni: None,
            fingerprint: None,
            skip_cert_verify: false,
        }],
        overrides: Value::Object(Default::default()),
    }
}

/// What to tell a subscriber whose client cannot use any line of the plan.
pub fn client_limit_notice(target: ClientTarget, user_agent: Option<&str>) -> &'static str {
    match target {
        ClientTarget::SingBox if lacks_snell_v6(target, user_agent) => {
            "⚠️ 内核太旧，请升级到 sing-box 1.14 以上"
        }
        ClientTarget::Mihomo if lacks_snell_v6(target, user_agent) => {
            "⚠️ 内核太旧，请更新到 mihomo Alpha 版"
        }
        _ => "⚠️ 此客户端不支持套餐里的线路，请换用其他客户端",
    }
}

pub fn build_userinfo_header(sub: &UserSubscriptionEntity) -> String {
    let total = sub.traffic_limit_bytes.unwrap_or(0);
    let expire = sub.expires_at.unwrap_or(0);
    format!(
        "upload={}; download={}; total={}; expire={}",
        sub.used_up, sub.used_down, total, expire
    )
}

pub struct RenderedSubscription {
    pub content_type: &'static str,
    pub body: String,
}

pub fn render_subscription(
    target: ClientTarget,
    mode: RenderMode,
    sub: &UserSubscriptionEntity,
    endpoints: &[ResolvedEndpoint],
    custom_template: Option<&str>,
    sub_url: &str,
    raw_uri: bool,
) -> RenderedSubscription {
    let body = match target {
        ClientTarget::Mihomo => render_mihomo(sub, endpoints, custom_template, mode),
        ClientTarget::SingBox => render_singbox(sub, endpoints, custom_template, mode),
        ClientTarget::Surge => render_surge(sub, endpoints, custom_template, sub_url, mode),
        ClientTarget::Shadowrocket => render_shadowrocket(sub, endpoints, raw_uri),
        ClientTarget::Uri => render_generic_uri(sub, endpoints, raw_uri),
    };
    RenderedSubscription {
        content_type: target.content_type(),
        body,
    }
}

fn extract_default_sni(cfg: &Value) -> Option<String> {
    if let Some(reality) = cfg.get("reality").and_then(Value::as_object) {
        if let Some(sni) = reality
            .get("server_names")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            return Some(sni.trim().to_string());
        }
        if let Some(dest) = reality.get("dest").and_then(Value::as_str) {
            let host = dest.split(':').next().unwrap_or("").trim();
            if !host.is_empty() {
                return Some(host.to_string());
            }
        }
    }
    if let Some(tls) = cfg.get("tls").and_then(Value::as_object) {
        if let Some(sni) = tls
            .get("server_names")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            return Some(sni.trim().to_string());
        }
    }
    None
}

fn ss_client_password(sub: &UserSubscriptionEntity, cfg: &Value) -> (String, String) {
    let method = cfg
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("aes-256-gcm")
        .to_string();
    let user_key = ss2022_key_for_method(sub, &method);
    let is_2022 = method.to_ascii_lowercase().starts_with("2022-blake3-");
    if is_2022 {
        let server_psk = cfg
            .get("password")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let combined = match server_psk {
            Some(spk) => format!("{spk}:{user_key}"),
            None => user_key.to_string(),
        };
        (method, combined)
    } else {
        (method, user_key.to_string())
    }
}

/// Per-user key for clients that can only send a PSK; the node PSK is never put there.
fn snell_client_psk(sub: &UserSubscriptionEntity) -> String {
    sub.proxy_password.clone()
}

fn snell_version_num(proto: &str, cfg: &Value) -> u8 {
    if proto.eq_ignore_ascii_case("snell-v6") {
        return 6;
    }
    match cfg.get("version").and_then(Value::as_u64) {
        Some(v @ 4..=6) => v as u8,
        _ => 5,
    }
}

fn is_snell_v6(proto: &str, cfg: &Value) -> bool {
    matches!(proto.to_ascii_lowercase().as_str(), "snell" | "snell-v6")
        && snell_version_num(proto, cfg) == 6
}

/// Adds the Snell v6 fields, which Mihomo and sing-box name alike.
///
/// Snell encrypts with the PSK shared by the whole node, so every subscriber has to receive it.
/// Rose then identifies the subscriber by `userkey`, which keeps revocation, quotas and
/// accounting per user.
fn insert_snell_v6(
    m: &mut Map<String, Value>,
    cfg: &Value,
    sub: &UserSubscriptionEntity,
) -> Option<()> {
    let psk = cfg.get("psk").and_then(Value::as_str)?;
    m.insert("type".into(), json!("snell"));
    m.insert("version".into(), json!(6));
    m.insert("psk".into(), json!(psk));
    m.insert("userkey".into(), json!(sub.proxy_password));
    // Both ends have to use the same mode.
    if let Some(mode) = cfg.get("mode").and_then(Value::as_str) {
        m.insert("mode".into(), json!(mode.to_ascii_lowercase()));
    }
    Some(())
}

fn merged_client_overrides_map(overrides: &Value, client_key: &str) -> Map<String, Value> {
    let mut merged = Value::Object(Map::new());
    apply_client_overrides(&mut merged, overrides, client_key);
    match merged {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn sanitize_surge_name(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control())
        .map(|c| if c == ',' || c == '=' { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn sanitize_surge_value(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() && c != ',')
        .collect::<String>()
        .trim()
        .to_string()
}

fn is_safe_surge_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn deep_merge_json(target: &mut Value, overlay: &Value) {
    match (target, overlay) {
        (Value::Object(t), Value::Object(o)) => {
            for (k, v) in o {
                if matches!(k.as_str(), "__proto__" | "constructor" | "prototype") {
                    continue;
                }
                if let Some(existing) = t.get_mut(k) {
                    if existing.is_object() && v.is_object() {
                        deep_merge_json(existing, v);
                        continue;
                    }
                }
                t.insert(k.clone(), v.clone());
            }
        }
        (t, o) => *t = o.clone(),
    }
}

fn apply_client_overrides(obj: &mut Value, overrides: &Value, client_key: &str) {
    if let Some(common) = overrides.get("common").filter(|v| v.is_object()) {
        deep_merge_json(obj, common);
    }
    if let Some(specific) = overrides.get(client_key).filter(|v| v.is_object()) {
        deep_merge_json(obj, specific);
    }
}

fn unique_name(desired: &str, used: &mut HashSet<String>) -> String {
    if used.insert(desired.to_string()) {
        return desired.to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{desired} #{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

// ============================================================================
// 1. Mihomo (Clash Meta) YAML Renderer (with `dialer-proxy` chained relay)
// ============================================================================

fn build_mihomo_hop(
    name: &str,
    hop: &ResolvedHop,
    sub: &UserSubscriptionEntity,
    dialer_proxy: Option<&str>,
) -> Option<Value> {
    let proto = hop.node.protocol.to_ascii_lowercase();
    let cfg = &hop.config;
    let mut m = Map::new();
    m.insert("name".into(), json!(name));
    m.insert("server".into(), json!(hop.server));
    m.insert("port".into(), json!(hop.port));

    let has_reality = cfg.get("reality").is_some_and(Value::is_object);
    let has_tls = has_reality || cfg.get("tls").is_some_and(Value::is_object);
    let fp = hop
        .fingerprint
        .as_deref()
        .unwrap_or(if has_reality { "chrome" } else { "" });

    match proto.as_str() {
        "vless" => {
            m.insert("type".into(), json!("vless"));
            m.insert("uuid".into(), json!(sub.proxy_uuid));
            m.insert("udp".into(), json!(true));
            if should_use_vless_vision(cfg) {
                m.insert("flow".into(), json!("xtls-rprx-vision"));
            }
            if has_tls {
                m.insert("tls".into(), json!(true));
                if let Some(sni) = &hop.sni {
                    m.insert("servername".into(), json!(sni));
                }
                if !fp.is_empty() {
                    m.insert("client-fingerprint".into(), json!(fp));
                }
                if hop.skip_cert_verify {
                    m.insert("skip-cert-verify".into(), json!(true));
                }
            }
            if let Some(reality) = cfg.get("reality").and_then(Value::as_object) {
                let mut ro = Map::new();
                if let Some(pbk) = reality.get("public_key").and_then(Value::as_str) {
                    ro.insert("public-key".into(), json!(pbk));
                }
                if let Some(sid) = reality
                    .get("short_ids")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                {
                    ro.insert("short-id".into(), json!(sid));
                }
                m.insert("reality-opts".into(), Value::Object(ro));
            }
            apply_mihomo_transport(&mut m, cfg);
        }
        "vmess" => {
            m.insert("type".into(), json!("vmess"));
            m.insert("uuid".into(), json!(sub.proxy_uuid));
            m.insert("alterId".into(), json!(0));
            m.insert("cipher".into(), json!("auto"));
            m.insert("udp".into(), json!(true));
            if has_tls {
                m.insert("tls".into(), json!(true));
                if let Some(sni) = &hop.sni {
                    m.insert("servername".into(), json!(sni));
                }
                if hop.skip_cert_verify {
                    m.insert("skip-cert-verify".into(), json!(true));
                }
            }
            apply_mihomo_transport(&mut m, cfg);
        }
        "trojan" => {
            m.insert("type".into(), json!("trojan"));
            m.insert("password".into(), json!(sub.proxy_password));
            m.insert("udp".into(), json!(true));
            if let Some(sni) = &hop.sni {
                m.insert("sni".into(), json!(sni));
            }
            if !fp.is_empty() {
                m.insert("client-fingerprint".into(), json!(fp));
            }
            if hop.skip_cert_verify {
                m.insert("skip-cert-verify".into(), json!(true));
            }
            if let Some(reality) = cfg.get("reality").and_then(Value::as_object) {
                let mut ro = Map::new();
                if let Some(pbk) = reality.get("public_key").and_then(Value::as_str) {
                    ro.insert("public-key".into(), json!(pbk));
                }
                if let Some(sid) = reality
                    .get("short_ids")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                {
                    ro.insert("short-id".into(), json!(sid));
                }
                m.insert("reality-opts".into(), Value::Object(ro));
            }
            apply_mihomo_transport(&mut m, cfg);
        }
        "shadowsocks" => {
            let (cipher, password) = ss_client_password(sub, cfg);
            m.insert("type".into(), json!("ss"));
            m.insert("cipher".into(), json!(cipher));
            m.insert("password".into(), json!(password));
            m.insert(
                "udp".into(),
                json!(cfg.get("udp").and_then(Value::as_bool).unwrap_or(true)),
            );
        }
        "hysteria2" => {
            m.insert("type".into(), json!("hysteria2"));
            m.insert("password".into(), json!(sub.proxy_password));
            if let Some(sni) = &hop.sni {
                m.insert("sni".into(), json!(sni));
            }
            if hop.skip_cert_verify {
                m.insert("skip-cert-verify".into(), json!(true));
            }
            if let Some(sal) = cfg
                .get("salamander")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                m.insert("obfs".into(), json!("salamander"));
                m.insert("obfs-password".into(), json!(sal));
            }
            if let Some(alpn) = cfg
                .get("tls")
                .and_then(|t| t.get("alpn"))
                .and_then(Value::as_array)
            {
                if !alpn.is_empty() {
                    m.insert("alpn".into(), Value::Array(alpn.clone()));
                }
            }
        }
        "tuic" => {
            m.insert("type".into(), json!("tuic"));
            m.insert("uuid".into(), json!(sub.proxy_uuid));
            m.insert("password".into(), json!(sub.proxy_password));
            m.insert("congestion-controller".into(), json!("bbr"));
            m.insert("udp-relay-mode".into(), json!("native"));
            if let Some(sni) = &hop.sni {
                m.insert("sni".into(), json!(sni));
            }
            if hop.skip_cert_verify {
                m.insert("skip-cert-verify".into(), json!(true));
            }
            m.insert(
                "alpn".into(),
                cfg.get("tls")
                    .and_then(|t| t.get("alpn"))
                    .cloned()
                    .unwrap_or_else(|| json!(["h3"])),
            );
        }
        "anytls" => {
            m.insert("type".into(), json!("anytls"));
            m.insert("password".into(), json!(sub.proxy_password));
            m.insert("udp".into(), json!(true));
            if let Some(sni) = &hop.sni {
                m.insert("sni".into(), json!(sni));
            }
            if !fp.is_empty() {
                m.insert("client-fingerprint".into(), json!(fp));
            }
            if hop.skip_cert_verify {
                m.insert("skip-cert-verify".into(), json!(true));
            }
        }
        "snell" | "snell-v6" if is_snell_v6(&proto, cfg) => {
            insert_snell_v6(&mut m, cfg, sub)?;
            m.insert("udp".into(), json!(true));
        }
        "snell" => {
            // Mihomo speaks v4 to v5 servers and accepts `userkey` on v6 only.
            m.insert("type".into(), json!("snell"));
            m.insert("psk".into(), json!(snell_client_psk(sub)));
            m.insert("version".into(), json!(4));
            m.insert("udp".into(), json!(true));
            if let Some(obfs) = cfg
                .get("obfs")
                .and_then(Value::as_str)
                .filter(|s| *s == "http" || *s == "tls")
            {
                m.insert("obfs-opts".into(), json!({ "mode": obfs }));
            }
        }
        "socks" | "mixed" => {
            m.insert("type".into(), json!("socks5"));
            m.insert("username".into(), json!(format!("sub:{}", sub.user_id)));
            m.insert("password".into(), json!(sub.proxy_password));
            m.insert("udp".into(), json!(true));
            if has_tls {
                m.insert("tls".into(), json!(true));
                if hop.skip_cert_verify {
                    m.insert("skip-cert-verify".into(), json!(true));
                }
            }
        }
        "http" => {
            m.insert("type".into(), json!("http"));
            m.insert("username".into(), json!(format!("sub:{}", sub.user_id)));
            m.insert("password".into(), json!(sub.proxy_password));
            if has_tls {
                m.insert("tls".into(), json!(true));
                if let Some(sni) = &hop.sni {
                    m.insert("sni".into(), json!(sni));
                }
                if hop.skip_cert_verify {
                    m.insert("skip-cert-verify".into(), json!(true));
                }
            }
        }
        _ => return None,
    }

    if let Some(dp) = dialer_proxy {
        m.insert("dialer-proxy".into(), json!(dp));
    }

    Some(Value::Object(m))
}

fn apply_mihomo_transport(m: &mut Map<String, Value>, cfg: &Value) {
    let Some(tr) = cfg.get("transport").and_then(Value::as_object) else {
        return;
    };
    let tr_type = tr
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("tcp")
        .to_ascii_lowercase();
    match tr_type.as_str() {
        "ws" | "httpupgrade" => {
            m.insert("network".into(), json!("ws"));
            let mut opts = Map::new();
            if let Some(path) = tr.get("path").and_then(Value::as_str) {
                opts.insert("path".into(), json!(path));
            }
            if let Some(host) = tr
                .get("host")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                opts.insert("headers".into(), json!({ "Host": host }));
            }
            if tr_type == "httpupgrade" {
                opts.insert("v2ray-http-upgrade".into(), json!(true));
            }
            m.insert("ws-opts".into(), Value::Object(opts));
        }
        "grpc" => {
            m.insert("network".into(), json!("grpc"));
            let mut opts = Map::new();
            if let Some(sn) = tr.get("service_name").and_then(Value::as_str) {
                opts.insert("grpc-service-name".into(), json!(sn));
            }
            m.insert("grpc-opts".into(), Value::Object(opts));
        }
        "h2" => {
            m.insert("network".into(), json!("h2"));
            let mut opts = Map::new();
            if let Some(path) = tr.get("path").and_then(Value::as_str) {
                opts.insert("path".into(), json!(path));
            }
            if let Some(hosts) = tr.get("hosts").and_then(Value::as_array) {
                opts.insert("host".into(), Value::Array(hosts.clone()));
            }
            m.insert("h2-opts".into(), Value::Object(opts));
        }
        _ => {}
    }
}

fn render_mihomo(
    sub: &UserSubscriptionEntity,
    endpoints: &[ResolvedEndpoint],
    custom_template: Option<&str>,
    mode: RenderMode,
) -> String {
    let mut used_names = HashSet::new();
    let mut all_proxies: Vec<Value> = Vec::new();
    let mut selectable_names: Vec<String> = Vec::new();

    for ep in endpoints {
        let hop_count = ep.hops.len();
        let mut prev_name: Option<String> = None;
        let mut built_chain: Vec<Value> = Vec::with_capacity(hop_count);
        let mut chain_ok = true;

        for (idx, hop) in ep.hops.iter().enumerate() {
            let is_exit = idx + 1 == hop_count;
            let raw_name = if is_exit {
                ep.endpoint.name.clone()
            } else {
                format!("[中转] {} #{}", ep.endpoint.name, idx + 1)
            };
            let name = unique_name(&raw_name, &mut used_names);
            let Some(mut proxy_val) = build_mihomo_hop(&name, hop, sub, prev_name.as_deref())
            else {
                chain_ok = false;
                break;
            };
            if is_exit {
                apply_client_overrides(&mut proxy_val, &ep.overrides, "mihomo");
            }
            built_chain.push(proxy_val);
            prev_name = Some(name);
        }

        if chain_ok {
            if let Some(exit_name) = prev_name {
                selectable_names.push(exit_name);
                all_proxies.extend(built_chain);
            }
        }
    }

    let proxies_yaml = if all_proxies.is_empty() {
        "  []".to_string()
    } else {
        all_proxies
            .iter()
            .map(|p| render_yaml_list_item(p, 2))
            .collect::<Vec<_>>()
            .join("\n")
    };

    if mode == RenderMode::Provider {
        return if all_proxies.is_empty() {
            "proxies: []\n".to_string()
        } else {
            format!("proxies:\n{proxies_yaml}\n")
        };
    }

    let names_yaml = selectable_names
        .iter()
        .map(|n| format!("      - {}", yaml_quote(n)))
        .collect::<Vec<_>>()
        .join("\n");
    let urltest_yaml = if selectable_names.is_empty() {
        "      - DIRECT".to_string()
    } else {
        names_yaml.clone()
    };

    let tpl = custom_template
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_template("mihomo").unwrap().1);

    let rendered = tpl
        .replace("{{PROXIES}}", &proxies_yaml)
        .replace("{{URLTEST_NAMES}}", &urltest_yaml);
    if names_yaml.is_empty() {
        rendered
            .replace("\n{{PROXY_NAMES}}", "")
            .replace("{{PROXY_NAMES}}", "")
    } else {
        rendered.replace("{{PROXY_NAMES}}", &names_yaml)
    }
}

/// JSON double-quoted string is valid YAML 1.2 scalar and safely escapes `\n`, `\r`, `\t`, and control chars.
fn yaml_quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

fn yaml_key(k: &str) -> String {
    if !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        k.to_string()
    } else {
        yaml_quote(k)
    }
}

fn render_yaml_scalar(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => yaml_quote(s),
        _ => "null".to_string(),
    }
}

fn render_yaml_list_item(v: &Value, indent: usize) -> String {
    let pad = " ".repeat(indent);
    let inner_pad = " ".repeat(indent + 2);
    match v {
        Value::Object(map) => {
            let mut lines = Vec::new();
            let mut first = true;
            // Emit canonical keys first for readability
            let preferred = ["name", "type", "server", "port"];
            let mut emitted = HashSet::new();
            for key in preferred {
                if let Some(val) = map.get(key) {
                    emitted.insert(key);
                    let prefix = if first {
                        first = false;
                        format!("{pad}- ")
                    } else {
                        inner_pad.clone()
                    };
                    push_yaml_kv(&mut lines, &prefix, &inner_pad, key, val, indent + 2);
                }
            }
            for (k, val) in map {
                if emitted.contains(k.as_str()) {
                    continue;
                }
                let prefix = if first {
                    first = false;
                    format!("{pad}- ")
                } else {
                    inner_pad.clone()
                };
                push_yaml_kv(&mut lines, &prefix, &inner_pad, k, val, indent + 2);
            }
            lines.join("\n")
        }
        _ => format!("{pad}- {}", render_yaml_scalar(v)),
    }
}

fn push_yaml_kv(
    lines: &mut Vec<String>,
    prefix: &str,
    _base_pad: &str,
    key: &str,
    val: &Value,
    key_indent: usize,
) {
    let safe_key = yaml_key(key);
    match val {
        Value::Object(sub_map) => {
            if sub_map.is_empty() {
                lines.push(format!("{prefix}{safe_key}: {{}}"));
            } else {
                lines.push(format!("{prefix}{safe_key}:"));
                let child_pad = " ".repeat(key_indent + 2);
                for (ck, cv) in sub_map {
                    push_yaml_kv(lines, &child_pad, &child_pad, ck, cv, key_indent + 2);
                }
            }
        }
        Value::Array(arr) => {
            if arr.is_empty() {
                lines.push(format!("{prefix}{safe_key}: []"));
            } else {
                lines.push(format!("{prefix}{safe_key}:"));
                let item_pad = " ".repeat(key_indent + 2);
                for item in arr {
                    if item.is_object() {
                        lines.push(render_yaml_list_item(item, key_indent + 2));
                    } else {
                        lines.push(format!("{item_pad}- {}", render_yaml_scalar(item)));
                    }
                }
            }
        }
        _ => {
            lines.push(format!("{prefix}{safe_key}: {}", render_yaml_scalar(val)));
        }
    }
}

// ============================================================================
// 2. sing-box JSON Renderer (with `detour` chained relay)
// ============================================================================

fn build_singbox_hop(
    tag: &str,
    hop: &ResolvedHop,
    sub: &UserSubscriptionEntity,
    detour: Option<&str>,
) -> Option<Value> {
    let proto = hop.node.protocol.to_ascii_lowercase();
    let cfg = &hop.config;
    let mut m = Map::new();
    m.insert("tag".into(), json!(tag));
    m.insert("server".into(), json!(hop.server));
    m.insert("server_port".into(), json!(hop.port));

    let has_reality = cfg.get("reality").is_some_and(Value::is_object);
    let has_tls = has_reality || cfg.get("tls").is_some_and(Value::is_object);

    match proto.as_str() {
        "vless" => {
            m.insert("type".into(), json!("vless"));
            m.insert("uuid".into(), json!(sub.proxy_uuid));
            m.insert("packet_encoding".into(), json!("xudp"));
            if should_use_vless_vision(cfg) {
                m.insert("flow".into(), json!("xtls-rprx-vision"));
            }
            if has_tls {
                m.insert("tls".into(), build_singbox_tls(hop, cfg, false));
            }
            if let Some(tr) = build_singbox_transport(cfg) {
                m.insert("transport".into(), tr);
            }
        }
        "vmess" => {
            m.insert("type".into(), json!("vmess"));
            m.insert("uuid".into(), json!(sub.proxy_uuid));
            m.insert("security".into(), json!("auto"));
            m.insert("alter_id".into(), json!(0));
            if has_tls {
                m.insert("tls".into(), build_singbox_tls(hop, cfg, false));
            }
            if let Some(tr) = build_singbox_transport(cfg) {
                m.insert("transport".into(), tr);
            }
        }
        "trojan" => {
            m.insert("type".into(), json!("trojan"));
            m.insert("password".into(), json!(sub.proxy_password));
            m.insert("tls".into(), build_singbox_tls(hop, cfg, false));
            if let Some(tr) = build_singbox_transport(cfg) {
                m.insert("transport".into(), tr);
            }
        }
        "shadowsocks" => {
            let (method, password) = ss_client_password(sub, cfg);
            m.insert("type".into(), json!("shadowsocks"));
            m.insert("method".into(), json!(method));
            m.insert("password".into(), json!(password));
        }
        "hysteria2" => {
            m.insert("type".into(), json!("hysteria2"));
            m.insert("password".into(), json!(sub.proxy_password));
            if let Some(sal) = cfg
                .get("salamander")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                m.insert(
                    "obfs".into(),
                    json!({ "type": "salamander", "password": sal }),
                );
            }
            m.insert("tls".into(), build_singbox_tls(hop, cfg, true));
        }
        "tuic" => {
            m.insert("type".into(), json!("tuic"));
            m.insert("uuid".into(), json!(sub.proxy_uuid));
            m.insert("password".into(), json!(sub.proxy_password));
            m.insert("congestion_control".into(), json!("bbr"));
            m.insert("udp_relay_mode".into(), json!("native"));
            m.insert("tls".into(), build_singbox_tls(hop, cfg, true));
        }
        "anytls" => {
            m.insert("type".into(), json!("anytls"));
            m.insert("password".into(), json!(sub.proxy_password));
            m.insert("tls".into(), build_singbox_tls(hop, cfg, false));
        }
        "socks" | "mixed" => {
            m.insert("type".into(), json!("socks"));
            m.insert("version".into(), json!("5"));
            m.insert("username".into(), json!(format!("sub:{}", sub.user_id)));
            m.insert("password".into(), json!(sub.proxy_password));
        }
        "http" => {
            m.insert("type".into(), json!("http"));
            m.insert("username".into(), json!(format!("sub:{}", sub.user_id)));
            m.insert("password".into(), json!(sub.proxy_password));
            if has_tls {
                m.insert("tls".into(), build_singbox_tls(hop, cfg, false));
            }
        }
        "snell" | "snell-v6" if is_snell_v6(&proto, cfg) => insert_snell_v6(&mut m, cfg, sub)?,
        _ => return None,
    }

    if let Some(d) = detour {
        m.insert("detour".into(), json!(d));
    }

    Some(Value::Object(m))
}

fn build_singbox_tls(hop: &ResolvedHop, cfg: &Value, quic: bool) -> Value {
    let mut tls = Map::new();
    tls.insert("enabled".into(), json!(true));
    if let Some(sni) = &hop.sni {
        tls.insert("server_name".into(), json!(sni));
    }
    if hop.skip_cert_verify {
        tls.insert("insecure".into(), json!(true));
    }
    if let Some(alpn) = cfg
        .get("tls")
        .and_then(|t| t.get("alpn"))
        .and_then(Value::as_array)
    {
        if !alpn.is_empty() {
            tls.insert("alpn".into(), Value::Array(alpn.clone()));
        }
    } else if quic {
        tls.insert("alpn".into(), json!(["h3"]));
    }

    let has_reality = cfg.get("reality").is_some_and(Value::is_object);
    let fp = hop
        .fingerprint
        .as_deref()
        .unwrap_or(if has_reality { "chrome" } else { "" });
    // sing-box cannot use uTLS on QUIC outbounds.
    if !quic && !fp.is_empty() {
        tls.insert("utls".into(), json!({ "enabled": true, "fingerprint": fp }));
    }
    if let Some(reality) = cfg.get("reality").and_then(Value::as_object) {
        let mut r = Map::new();
        r.insert("enabled".into(), json!(true));
        if let Some(pbk) = reality.get("public_key").and_then(Value::as_str) {
            r.insert("public_key".into(), json!(pbk));
        }
        if let Some(sid) = reality
            .get("short_ids")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
        {
            r.insert("short_id".into(), json!(sid));
        }
        tls.insert("reality".into(), Value::Object(r));
    }
    Value::Object(tls)
}

fn build_singbox_transport(cfg: &Value) -> Option<Value> {
    let tr = cfg.get("transport").and_then(Value::as_object)?;
    let tr_type = tr
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("tcp")
        .to_ascii_lowercase();
    let mut out = Map::new();
    match tr_type.as_str() {
        "ws" => {
            out.insert("type".into(), json!("ws"));
            if let Some(path) = tr.get("path").and_then(Value::as_str) {
                out.insert("path".into(), json!(path));
            }
            if let Some(host) = tr
                .get("host")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                out.insert("headers".into(), json!({ "Host": host }));
            }
            Some(Value::Object(out))
        }
        "httpupgrade" => {
            out.insert("type".into(), json!("httpupgrade"));
            if let Some(path) = tr.get("path").and_then(Value::as_str) {
                out.insert("path".into(), json!(path));
            }
            if let Some(host) = tr
                .get("host")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                out.insert("host".into(), json!(host));
            }
            Some(Value::Object(out))
        }
        "grpc" => {
            out.insert("type".into(), json!("grpc"));
            if let Some(sn) = tr.get("service_name").and_then(Value::as_str) {
                out.insert("service_name".into(), json!(sn));
            }
            Some(Value::Object(out))
        }
        "h2" => {
            out.insert("type".into(), json!("http"));
            if let Some(path) = tr.get("path").and_then(Value::as_str) {
                out.insert("path".into(), json!(path));
            }
            if let Some(hosts) = tr.get("hosts").and_then(Value::as_array) {
                out.insert("host".into(), Value::Array(hosts.clone()));
            }
            Some(Value::Object(out))
        }
        _ => None,
    }
}

fn render_singbox(
    sub: &UserSubscriptionEntity,
    endpoints: &[ResolvedEndpoint],
    custom_template: Option<&str>,
    mode: RenderMode,
) -> String {
    let mut used_tags = HashSet::new();
    let mut outbounds: Vec<Value> = Vec::new();
    let mut selectable_tags: Vec<String> = Vec::new();

    for ep in endpoints {
        let hop_count = ep.hops.len();
        let mut prev_tag: Option<String> = None;
        let mut chain_vals: Vec<Value> = Vec::with_capacity(hop_count);
        let mut chain_ok = true;

        for (idx, hop) in ep.hops.iter().enumerate() {
            let is_exit = idx + 1 == hop_count;
            let raw_tag = if is_exit {
                ep.endpoint.name.clone()
            } else {
                format!("relay-{}-hop-{}", ep.endpoint.id, idx + 1)
            };
            let tag = unique_name(&raw_tag, &mut used_tags);
            let Some(mut ob) = build_singbox_hop(&tag, hop, sub, prev_tag.as_deref()) else {
                chain_ok = false;
                break;
            };
            if is_exit {
                apply_client_overrides(&mut ob, &ep.overrides, "singbox");
            }
            chain_vals.push(ob);
            prev_tag = Some(tag);
        }

        if chain_ok {
            if let Some(exit_tag) = prev_tag {
                selectable_tags.push(exit_tag);
                outbounds.extend(chain_vals);
            }
        }
    }

    if mode == RenderMode::Provider {
        return serde_json::to_string_pretty(&json!({ "outbounds": outbounds }))
            .unwrap_or_else(|_| "{\"outbounds\":[]}".to_string());
    }

    let tags_json_items: Vec<String> = selectable_tags
        .iter()
        .map(|t| serde_json::to_string(t).unwrap_or_else(|_| "\"\"".into()))
        .collect();
    let proxy_tags = if tags_json_items.is_empty() {
        "\"direct\"".to_string()
    } else {
        tags_json_items.join(", ")
    };
    let proxy_tags_comma = if tags_json_items.is_empty() {
        String::new()
    } else {
        format!(", {}", tags_json_items.join(", "))
    };
    let outbounds_comma = if outbounds.is_empty() {
        String::new()
    } else {
        let formatted: Vec<String> = outbounds
            .iter()
            .filter_map(|v| serde_json::to_string_pretty(v).ok())
            .map(|block| {
                block
                    .lines()
                    .map(|l| format!("    {l}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect();
        format!(",\n{}", formatted.join(",\n"))
    };

    let tpl = custom_template
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_template("singbox").unwrap().1);

    tpl.replace("{{PROXY_TAGS_COMMA}}", &proxy_tags_comma)
        .replace("{{PROXY_TAGS}}", &proxy_tags)
        .replace("{{OUTBOUNDS_COMMA}}", &outbounds_comma)
}

// ============================================================================
// 3. Surge INI Renderer (with `underlying-proxy` chained relay)
// ============================================================================

fn build_surge_hop_line(
    name: &str,
    hop: &ResolvedHop,
    sub: &UserSubscriptionEntity,
    underlying_proxy: Option<&str>,
    overrides: Option<&Value>,
) -> Option<String> {
    let proto = hop.node.protocol.to_ascii_lowercase();
    let cfg = &hop.config;
    let has_tls = cfg.get("tls").is_some_and(Value::is_object);
    let mut parts: Vec<String> = Vec::new();

    match proto.as_str() {
        "snell" | "snell-v6" => {
            parts.push("snell".into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!(
                "psk={}",
                sanitize_surge_value(&snell_client_psk(sub))
            ));
            parts.push(format!("version={}", snell_version_num(&proto, cfg)));
            parts.push("udp-relay=true".into());
            if let Some(obfs) = cfg
                .get("obfs")
                .and_then(Value::as_str)
                .filter(|s| *s == "http" || *s == "tls")
            {
                parts.push(format!("obfs={obfs}"));
            }
        }
        "trojan" => {
            parts.push("trojan".into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!(
                "password={}",
                sanitize_surge_value(&sub.proxy_password)
            ));
            if let Some(sni) = &hop.sni {
                parts.push(format!("sni={}", sanitize_surge_value(sni)));
            }
            if hop.skip_cert_verify {
                parts.push("skip-cert-verify=true".into());
            }
            apply_surge_ws(&mut parts, cfg);
        }
        "vmess" => {
            parts.push("vmess".into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!(
                "username={}",
                sanitize_surge_value(&sub.proxy_uuid)
            ));
            parts.push("vmess-aead=true".into());
            if has_tls {
                parts.push("tls=true".into());
                if let Some(sni) = &hop.sni {
                    parts.push(format!("sni={}", sanitize_surge_value(sni)));
                }
                if hop.skip_cert_verify {
                    parts.push("skip-cert-verify=true".into());
                }
            }
            apply_surge_ws(&mut parts, cfg);
        }
        "shadowsocks" => {
            let (method, password) = ss_client_password(sub, cfg);
            parts.push("ss".into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!("encrypt-method={}", sanitize_surge_value(&method)));
            parts.push(format!("password={}", sanitize_surge_value(&password)));
            parts.push("udp-relay=true".into());
        }
        "tuic" => {
            parts.push("tuic-v5".into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!("uuid={}", sanitize_surge_value(&sub.proxy_uuid)));
            parts.push(format!(
                "password={}",
                sanitize_surge_value(&sub.proxy_password)
            ));
            parts.push("congestion-controller=bbr".into());
            if let Some(sni) = &hop.sni {
                parts.push(format!("sni={}", sanitize_surge_value(sni)));
            }
            if hop.skip_cert_verify {
                parts.push("skip-cert-verify=true".into());
            }
        }
        "hysteria2" => {
            parts.push("hysteria2".into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!(
                "password={}",
                sanitize_surge_value(&sub.proxy_password)
            ));
            if let Some(sni) = &hop.sni {
                parts.push(format!("sni={}", sanitize_surge_value(sni)));
            }
            if hop.skip_cert_verify {
                parts.push("skip-cert-verify=true".into());
            }
            if let Some(sal) = cfg
                .get("salamander")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                parts.push("obfs=salamander".into());
                parts.push(format!("obfs-password={}", sanitize_surge_value(sal)));
            }
        }
        "anytls" => {
            parts.push("anytls".into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!(
                "password={}",
                sanitize_surge_value(&sub.proxy_password)
            ));
            if let Some(sni) = &hop.sni {
                parts.push(format!("sni={}", sanitize_surge_value(sni)));
            }
            if hop.skip_cert_verify {
                parts.push("skip-cert-verify=true".into());
            }
        }
        "socks" | "mixed" => {
            parts.push(if has_tls { "socks5-tls" } else { "socks5" }.into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!("username=sub:{}", sub.user_id));
            parts.push(format!(
                "password={}",
                sanitize_surge_value(&sub.proxy_password)
            ));
        }
        "http" => {
            parts.push(if has_tls { "https" } else { "http" }.into());
            parts.push(sanitize_surge_value(&hop.server));
            parts.push(hop.port.to_string());
            parts.push(format!("username=sub:{}", sub.user_id));
            parts.push(format!(
                "password={}",
                sanitize_surge_value(&sub.proxy_password)
            ));
        }
        _ => return None,
    }

    if let Some(up) = underlying_proxy {
        parts.push(format!("underlying-proxy={}", sanitize_surge_name(up)));
    }

    if let Some(ov_val) = overrides {
        let merged = merged_client_overrides_map(ov_val, "surge");
        for (k, v) in merged {
            if !is_safe_surge_key(&k) {
                continue;
            }
            let val_str = match v {
                Value::String(s) => sanitize_surge_value(&s),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            parts.push(format!("{k}={val_str}"));
        }
    }

    Some(format!(
        "{} = {}",
        sanitize_surge_name(name),
        parts.join(", ")
    ))
}

fn apply_surge_ws(parts: &mut Vec<String>, cfg: &Value) {
    let Some(tr) = cfg.get("transport").and_then(Value::as_object) else {
        return;
    };
    if tr
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|t| t.eq_ignore_ascii_case("ws"))
    {
        parts.push("ws=true".into());
        if let Some(path) = tr.get("path").and_then(Value::as_str) {
            parts.push(format!("ws-path={}", sanitize_surge_value(path)));
        }
        if let Some(host) = tr
            .get("host")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            parts.push(format!("ws-headers=Host:{}", sanitize_surge_value(host)));
        }
    }
}

fn render_surge(
    sub: &UserSubscriptionEntity,
    endpoints: &[ResolvedEndpoint],
    custom_template: Option<&str>,
    sub_url: &str,
    mode: RenderMode,
) -> String {
    let mut used_names = HashSet::new();
    let mut lines: Vec<String> = Vec::new();
    let mut selectable_names: Vec<String> = Vec::new();

    for ep in endpoints {
        let hop_count = ep.hops.len();
        let mut prev_name: Option<String> = None;
        let mut chain_lines: Vec<String> = Vec::with_capacity(hop_count);
        let mut chain_ok = true;

        for (idx, hop) in ep.hops.iter().enumerate() {
            let is_exit = idx + 1 == hop_count;
            let clean_base = sanitize_surge_name(&ep.endpoint.name);
            let raw_name = if is_exit {
                clean_base
            } else {
                format!("[中转] {} #{}", clean_base, idx + 1)
            };
            let name = unique_name(&raw_name, &mut used_names);
            let Some(line) = build_surge_hop_line(
                &name,
                hop,
                sub,
                prev_name.as_deref(),
                if is_exit { Some(&ep.overrides) } else { None },
            ) else {
                chain_ok = false;
                break;
            };
            chain_lines.push(line);
            prev_name = Some(name);
        }

        if chain_ok {
            if let Some(exit_name) = prev_name {
                selectable_names.push(exit_name);
                lines.extend(chain_lines);
            }
        } else {
            lines.push(format!(
                "# skipped '{}' (contains protocol not natively supported by Surge)",
                sanitize_surge_name(&ep.endpoint.name)
            ));
        }
    }

    if mode == RenderMode::Provider {
        return if lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", lines.join("\n"))
        };
    }

    let names_comma = if selectable_names.is_empty() {
        String::new()
    } else {
        format!(", {}", selectable_names.join(", "))
    };
    let urltest_comma = if selectable_names.is_empty() {
        ", DIRECT".to_string()
    } else {
        names_comma.clone()
    };

    let safe_sub_url: String = sub_url
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect();

    let tpl = custom_template
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_template("surge").unwrap().1);

    tpl.replace("{{SUB_URL}}", &safe_sub_url)
        .replace("{{PROXIES}}", &lines.join("\n"))
        .replace("{{PROXY_NAMES_COMMA}}", &names_comma)
        .replace("{{URLTEST_NAMES_COMMA}}", &urltest_comma)
}

// ============================================================================
// 4 & 5. Shadowrocket & Generic URI (Base64) Renderers
// ============================================================================

fn format_host_for_uri(host: &str) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    }
}

fn build_share_uri(
    name: &str,
    hop: &ResolvedHop,
    sub: &UserSubscriptionEntity,
    chain_prev: Option<&str>,
    extra_params: Option<&Map<String, Value>>,
    is_shadowrocket: bool,
) -> Option<String> {
    let proto = hop.node.protocol.to_ascii_lowercase();
    let cfg = &hop.config;
    let host = format_host_for_uri(&hop.server);
    let port = hop.port;
    let has_reality = cfg.get("reality").is_some_and(Value::is_object);
    let has_tls = has_reality || cfg.get("tls").is_some_and(Value::is_object);

    let mut q: Vec<(String, String)> = Vec::new();

    let uri = match proto.as_str() {
        "vless" => {
            q.push(("encryption".into(), "none".into()));
            if should_use_vless_vision(cfg) {
                q.push(("flow".into(), "xtls-rprx-vision".into()));
            }
            let tr_type = cfg
                .get("transport")
                .and_then(|t| t.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("tcp")
                .to_ascii_lowercase();
            q.push(("type".into(), tr_type.clone()));
            append_uri_transport_params(&mut q, cfg, &tr_type);

            if has_reality {
                q.push(("security".into(), "reality".into()));
                if let Some(sni) = &hop.sni {
                    q.push(("sni".into(), sni.clone()));
                }
                let fp = hop.fingerprint.as_deref().unwrap_or("chrome");
                q.push(("fp".into(), fp.into()));
                if let Some(reality) = cfg.get("reality").and_then(Value::as_object) {
                    if let Some(pbk) = reality.get("public_key").and_then(Value::as_str) {
                        q.push(("pbk".into(), pbk.into()));
                    }
                    if let Some(sid) = reality
                        .get("short_ids")
                        .and_then(Value::as_array)
                        .and_then(|a| a.first())
                        .and_then(Value::as_str)
                    {
                        q.push(("sid".into(), sid.into()));
                    }
                }
            } else if has_tls {
                q.push(("security".into(), "tls".into()));
                if let Some(sni) = &hop.sni {
                    q.push(("sni".into(), sni.clone()));
                }
                if let Some(fp) = &hop.fingerprint {
                    q.push(("fp".into(), fp.clone()));
                }
                if hop.skip_cert_verify {
                    q.push(("allowInsecure".into(), "1".into()));
                }
            } else {
                q.push(("security".into(), "none".into()));
            }
            if is_shadowrocket {
                if let Some(prev) = chain_prev {
                    q.push(("chain".into(), prev.into()));
                }
            }
            append_extra_uri_params(&mut q, extra_params);
            format!(
                "vless://{}@{host}:{port}?{}#{}",
                url_encode(&sub.proxy_uuid),
                encode_query(&q),
                url_encode(name)
            )
        }
        "vmess" => {
            let tr = cfg.get("transport").and_then(Value::as_object);
            let net = tr
                .and_then(|t| t.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("tcp")
                .to_ascii_lowercase();
            let path = tr
                .and_then(|t| t.get("path"))
                .or_else(|| tr.and_then(|t| t.get("service_name")))
                .and_then(Value::as_str)
                .unwrap_or("");
            let host_hdr = tr
                .and_then(|t| t.get("host"))
                .and_then(Value::as_str)
                .unwrap_or("");

            if is_shadowrocket {
                // Shadowrocket native VMess URI supports chain=, allowInsecure, and custom query overrides.
                let cred =
                    base64_encode(format!("auto:{}@{host}:{port}", sub.proxy_uuid).as_bytes());
                q.push(("remarks".into(), name.to_string()));
                q.push(("alterId".into(), "0".into()));
                if has_tls {
                    q.push(("tls".into(), "1".into()));
                    if let Some(sni) = &hop.sni {
                        q.push(("peer".into(), sni.clone()));
                    }
                    if hop.skip_cert_verify {
                        q.push(("allowInsecure".into(), "1".into()));
                    }
                }
                if net == "ws" {
                    q.push(("obfs".into(), "websocket".into()));
                    if !path.is_empty() {
                        q.push(("path".into(), path.into()));
                    }
                    if !host_hdr.is_empty() {
                        q.push(("obfsParam".into(), host_hdr.into()));
                    }
                } else if net == "grpc" {
                    q.push(("obfs".into(), "grpc".into()));
                    if !path.is_empty() {
                        q.push(("path".into(), path.into()));
                    }
                }
                if let Some(prev) = chain_prev {
                    q.push(("chain".into(), prev.into()));
                }
                append_extra_uri_params(&mut q, extra_params);
                format!("vmess://{cred}?{}", encode_query(&q))
            } else {
                let mut vmess_map = Map::new();
                vmess_map.insert("v".into(), json!("2"));
                vmess_map.insert("ps".into(), json!(name));
                vmess_map.insert("add".into(), json!(hop.server));
                vmess_map.insert("port".into(), json!(port.to_string()));
                vmess_map.insert("id".into(), json!(sub.proxy_uuid));
                vmess_map.insert("aid".into(), json!("0"));
                vmess_map.insert("scy".into(), json!("auto"));
                vmess_map.insert("net".into(), json!(net));
                vmess_map.insert("type".into(), json!("none"));
                vmess_map.insert("host".into(), json!(host_hdr));
                vmess_map.insert("path".into(), json!(path));
                vmess_map.insert("tls".into(), json!(if has_tls { "tls" } else { "" }));
                vmess_map.insert("sni".into(), json!(hop.sni.as_deref().unwrap_or("")));
                vmess_map.insert("fp".into(), json!(hop.fingerprint.as_deref().unwrap_or("")));
                if let Some(extra) = extra_params {
                    for (k, v) in extra {
                        if !matches!(k.as_str(), "__proto__" | "constructor" | "prototype") {
                            vmess_map.insert(k.clone(), v.clone());
                        }
                    }
                }
                format!(
                    "vmess://{}",
                    base64_encode(Value::Object(vmess_map).to_string().as_bytes())
                )
            }
        }
        "trojan" => {
            let tr_type = cfg
                .get("transport")
                .and_then(|t| t.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("tcp")
                .to_ascii_lowercase();
            q.push(("type".into(), tr_type.clone()));
            append_uri_transport_params(&mut q, cfg, &tr_type);
            q.push((
                "security".into(),
                if has_reality { "reality" } else { "tls" }.into(),
            ));
            if let Some(sni) = &hop.sni {
                q.push(("sni".into(), sni.clone()));
            }
            if hop.skip_cert_verify {
                q.push(("allowInsecure".into(), "1".into()));
            }
            if is_shadowrocket {
                if let Some(prev) = chain_prev {
                    q.push(("chain".into(), prev.into()));
                }
            }
            append_extra_uri_params(&mut q, extra_params);
            format!(
                "trojan://{}@{host}:{port}?{}#{}",
                url_encode(&sub.proxy_password),
                encode_query(&q),
                url_encode(name)
            )
        }
        "shadowsocks" => {
            let (method, password) = ss_client_password(sub, cfg);
            let userinfo = base64_encode(format!("{method}:{password}").as_bytes());
            if is_shadowrocket {
                if let Some(prev) = chain_prev {
                    q.push(("chain".into(), prev.into()));
                }
            }
            append_extra_uri_params(&mut q, extra_params);
            if q.is_empty() {
                format!("ss://{userinfo}@{host}:{port}#{}", url_encode(name))
            } else {
                format!(
                    "ss://{userinfo}@{host}:{port}/?{}#{}",
                    encode_query(&q),
                    url_encode(name)
                )
            }
        }
        "hysteria2" => {
            if let Some(sni) = &hop.sni {
                q.push(("sni".into(), sni.clone()));
            }
            if hop.skip_cert_verify {
                q.push(("insecure".into(), "1".into()));
            }
            if let Some(sal) = cfg
                .get("salamander")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                q.push(("obfs".into(), "salamander".into()));
                q.push(("obfs-password".into(), sal.into()));
            }
            if is_shadowrocket {
                if let Some(prev) = chain_prev {
                    q.push(("chain".into(), prev.into()));
                }
            }
            append_extra_uri_params(&mut q, extra_params);
            format!(
                "hysteria2://{}@{host}:{port}/?{}#{}",
                url_encode(&sub.proxy_password),
                encode_query(&q),
                url_encode(name)
            )
        }
        "tuic" => {
            q.push(("congestion_control".into(), "bbr".into()));
            q.push(("alpn".into(), "h3".into()));
            if let Some(sni) = &hop.sni {
                q.push(("sni".into(), sni.clone()));
            }
            if hop.skip_cert_verify {
                q.push(("allow_insecure".into(), "1".into()));
            }
            if is_shadowrocket {
                if let Some(prev) = chain_prev {
                    q.push(("chain".into(), prev.into()));
                }
            }
            append_extra_uri_params(&mut q, extra_params);
            format!(
                "tuic://{}:{}@{host}:{port}/?{}#{}",
                url_encode(&sub.proxy_uuid),
                url_encode(&sub.proxy_password),
                encode_query(&q),
                url_encode(name)
            )
        }
        "anytls" => {
            if let Some(sni) = &hop.sni {
                q.push(("sni".into(), sni.clone()));
            }
            if hop.skip_cert_verify {
                q.push(("insecure".into(), "1".into()));
            }
            if is_shadowrocket {
                if let Some(prev) = chain_prev {
                    q.push(("chain".into(), prev.into()));
                }
            }
            append_extra_uri_params(&mut q, extra_params);
            let qs = if q.is_empty() {
                String::new()
            } else {
                format!("?{}", encode_query(&q))
            };
            format!(
                "anytls://{}@{host}:{port}{qs}#{}",
                url_encode(&sub.proxy_password),
                url_encode(name)
            )
        }
        "snell" if is_shadowrocket => {
            q.push(("version".into(), "4".into()));
            if let Some(prev) = chain_prev {
                q.push(("chain".into(), prev.into()));
            }
            append_extra_uri_params(&mut q, extra_params);
            format!(
                "snell://{}@{host}:{port}?{}#{}",
                url_encode(&snell_client_psk(sub)),
                encode_query(&q),
                url_encode(name)
            )
        }
        "socks" | "mixed" => {
            let userinfo =
                base64_encode(format!("sub:{}:{}", sub.user_id, sub.proxy_password).as_bytes());
            format!("socks://{userinfo}@{host}:{port}#{}", url_encode(name))
        }
        _ => return None,
    };

    Some(uri)
}

fn append_uri_transport_params(q: &mut Vec<(String, String)>, cfg: &Value, tr_type: &str) {
    let Some(tr) = cfg.get("transport").and_then(Value::as_object) else {
        return;
    };
    match tr_type {
        "ws" | "httpupgrade" | "xhttp" => {
            if let Some(path) = tr.get("path").and_then(Value::as_str) {
                q.push(("path".into(), path.into()));
            }
            if let Some(host) = tr
                .get("host")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                q.push(("host".into(), host.into()));
            }
            if tr_type == "xhttp" {
                if let Some(mode) = tr.get("mode").and_then(Value::as_str) {
                    q.push(("mode".into(), mode.into()));
                }
            }
        }
        "grpc" => {
            if let Some(sn) = tr.get("service_name").and_then(Value::as_str) {
                q.push(("serviceName".into(), sn.into()));
            }
        }
        _ => {}
    }
}

fn append_extra_uri_params(q: &mut Vec<(String, String)>, extra: Option<&Map<String, Value>>) {
    let Some(map) = extra else {
        return;
    };
    for (k, v) in map {
        let s = match v {
            Value::String(s) => s.clone(),
            Value::Bool(b) => if *b { "1" } else { "0" }.to_string(),
            Value::Number(n) => n.to_string(),
            _ => continue,
        };
        q.push((k.clone(), s));
    }
}

fn encode_query(params: &[(String, String)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn render_shadowrocket(
    sub: &UserSubscriptionEntity,
    endpoints: &[ResolvedEndpoint],
    raw: bool,
) -> String {
    let mut used_names = HashSet::new();
    let mut uris: Vec<String> = Vec::new();
    for ep in endpoints {
        let hop_count = ep.hops.len();
        let mut prev_name: Option<String> = None;
        let mut chain_uris: Vec<String> = Vec::with_capacity(hop_count);
        let mut ok = true;
        let extra_map = merged_client_overrides_map(&ep.overrides, "shadowrocket");
        let extra = (!extra_map.is_empty()).then_some(&extra_map);

        for (idx, hop) in ep.hops.iter().enumerate() {
            let is_exit = idx + 1 == hop_count;
            let raw_name = if is_exit {
                ep.endpoint.name.clone()
            } else {
                format!("[中转] {} #{}", ep.endpoint.name, idx + 1)
            };
            let name = unique_name(&raw_name, &mut used_names);
            let Some(uri) = build_share_uri(
                &name,
                hop,
                sub,
                prev_name.as_deref(),
                if is_exit { extra } else { None },
                true,
            ) else {
                ok = false;
                break;
            };
            chain_uris.push(uri);
            prev_name = Some(name);
        }
        if ok {
            uris.extend(chain_uris);
        }
    }
    let joined = uris.join("\n");
    if raw {
        joined
    } else {
        base64_encode(joined.as_bytes())
    }
}

fn render_generic_uri(
    sub: &UserSubscriptionEntity,
    endpoints: &[ResolvedEndpoint],
    raw: bool,
) -> String {
    let mut used_names = HashSet::new();
    let mut uris: Vec<String> = Vec::new();
    for ep in endpoints {
        // Generic V2Ray Base64 URI lists do not support client-side proxy chains; skip multi-hop chains.
        if ep.hops.len() != 1 {
            continue;
        }
        let name = unique_name(&ep.endpoint.name, &mut used_names);
        let extra_map = merged_client_overrides_map(&ep.overrides, "uri");
        let extra = (!extra_map.is_empty()).then_some(&extra_map);
        if let Some(uri) = build_share_uri(&name, &ep.hops[0], sub, None, extra, false) {
            uris.push(uri);
        }
    }
    let joined = uris.join("\n");
    if raw {
        joined
    } else {
        base64_encode(joined.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_singbox_is_detected_from_user_agent() {
        for ua in [
            "SFI/1.11.4 (Build 1; sing-box 1.11.4; language zh_CN)",
            "sing-box/1.8.0",
        ] {
            assert!(is_legacy_singbox(Some(ua)), "{ua}");
        }
        for ua in [
            "SFA (sing-box 1.12.0; language zh_CN)",
            "SFA (sing-box 1.14.9; language zh_CN)",
            "SFA (sing-box unknown)",
            "clash-verge/v1.0.0",
        ] {
            assert!(!is_legacy_singbox(Some(ua)), "{ua}");
        }
        assert!(!is_legacy_singbox(None));
    }

    #[test]
    fn snell_v6_is_withheld_from_cores_that_reject_it() {
        for (target, ua) in [
            (
                ClientTarget::SingBox,
                "SFA (sing-box 1.13.9; language zh_CN)",
            ),
            (ClientTarget::Mihomo, "mihomo/1.19.33"),
            (ClientTarget::Mihomo, "clash.meta/v1.18.10"),
        ] {
            assert!(lacks_snell_v6(target, Some(ua)), "{ua}");
        }
        for (target, ua) in [
            (
                ClientTarget::SingBox,
                "SFA (sing-box 1.14.0; language zh_CN)",
            ),
            (ClientTarget::Mihomo, "mihomo/1.19.34"),
            (ClientTarget::Mihomo, "clash.meta/alpha-06f7624"),
            // The app's own version says nothing about the core it bundles.
            (ClientTarget::Mihomo, "clash-verge/v1.0.0"),
        ] {
            assert!(!lacks_snell_v6(target, Some(ua)), "{ua}");
        }
        assert!(!lacks_snell_v6(ClientTarget::SingBox, None));
    }
}
