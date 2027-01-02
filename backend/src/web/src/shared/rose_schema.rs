//! Panel-side mirror of the checks `rose-agent` applies when it builds a node
//! (`rose-agent/src/builder.rs`) or its routing (`build_router`).
//!
//! The agent rejects a bad node by marking it `error`, a bad user list pushed through
//! `update_users` only in its own log, and a bad routing object by refusing the whole
//! `sync_nodes` for that machine. Checking the same rules here turns all of those into a
//! `400` at save time. Rules that depend on the agent host (certificate files, whether the
//! key matches the certificate) cannot be checked here and stay with the agent.

use serde_json::{Map, Value};
use std::collections::HashSet;
use std::net::IpAddr;

type Obj = Map<String, Value>;
type Check = Result<(), String>;

const SS_METHODS: &[&str] = &[
    "aes-128-gcm",
    "aes-256-gcm",
    "chacha20-ietf-poly1305",
    "chacha20-poly1305",
    "2022-blake3-aes-128-gcm",
    "2022-blake3-aes-256-gcm",
    "2022-blake3-chacha20-poly1305",
];

/// Fields of a node's `config` and users that let whoever reads them connect as a user or
/// impersonate the server.
const SECRETS: &[&str] = &[
    "auth",
    "key",
    "key_pem",
    "obfs",
    "password",
    "private_key",
    "psk",
    "salamander",
    "seed",
    "uuid",
];

/// Takes the secrets out of a node's `config`, its users, or a whole node spec.
pub fn remove_secrets(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !SECRETS.contains(&key.as_str()));
            map.values_mut().for_each(remove_secrets);
        }
        Value::Array(list) => list.iter_mut().for_each(remove_secrets),
        _ => {}
    }
}

/// Checks a node's `config` and its static `users` the way `rose-agent` will.
pub fn validate_node(protocol: &str, listen: &str, config: &Value, users: &[Value]) -> Check {
    let obj = config
        .as_object()
        .ok_or_else(|| "config must be a JSON object".to_string())?;
    let path = "config";

    opt_u64(obj, "max_connections", path)?;
    opt_u64(obj, "handshake_timeout_secs", path)?;
    let has_tls = present(obj, "tls");
    let has_reality = present(obj, "reality");
    if has_tls && has_reality {
        return Err("cannot enable both 'tls' and 'reality' on the same node".into());
    }
    if has_tls {
        validate_tls(&obj["tls"], "config.tls")?;
    }
    if has_reality {
        validate_reality(&obj["reality"], "config.reality")?;
    }

    match protocol {
        "hysteria" | "hysteria2" | "tuic" | "masque" => {
            if present(obj, "transport") {
                return Err(format!(
                    "protocol '{protocol}' uses built-in QUIC transport and does not accept 'transport'"
                ));
            }
            if !has_tls {
                return Err(format!("config.tls is required for {protocol}"));
            }
            match protocol {
                "hysteria" => {
                    opt_str(obj, "obfs", path)?;
                    opt_bool(obj, "allow_anonymous", path)?;
                }
                "hysteria2" => {
                    opt_str(obj, "salamander", path)?;
                    for key in [
                        "send_bps",
                        "up_mbps",
                        "recv_bps",
                        "down_mbps",
                        "auth_timeout_secs",
                    ] {
                        opt_u64(obj, key, path)?;
                    }
                    opt_bool(obj, "ignore_client_bandwidth", path)?;
                    opt_bool(obj, "udp", path)?;
                }
                "tuic" => {
                    if let Some(cc) = opt_str(obj, "congestion_control", path)? {
                        one_of(
                            &cc.to_ascii_lowercase(),
                            &["", "bbr", "cubic", "new_reno", "newreno", "reno"],
                            "config.congestion_control",
                        )?;
                    }
                }
                _ => {
                    opt_bool(obj, "allow_anonymous", path)?;
                }
            }
        }
        _ => {
            validate_stream_protocol(protocol, listen, obj)?;
            validate_transport(obj, has_tls, has_reality)?;
        }
    }

    validate_users(protocol, config, users)
}

/// Checks a user list for a node of `protocol` (static users, or a full `update_users`).
pub fn validate_users(protocol: &str, config: &Value, users: &[Value]) -> Check {
    let empty = Map::new();
    let cfg = config.as_object().unwrap_or(&empty);
    let ss_method = cfg
        .get("method")
        .and_then(Value::as_str)
        .map(|m| m.trim().to_ascii_lowercase());
    if protocol == "shadowsocks"
        && !users.is_empty()
        && ss_method.as_deref() == Some("2022-blake3-chacha20-poly1305")
    {
        return Err(
            "shadowsocks method 2022-blake3-chacha20-poly1305 does not support multiple users"
                .into(),
        );
    }

    let mut names = HashSet::new();
    let mut credentials = HashSet::new();
    for (i, item) in users.iter().enumerate() {
        let path = format!("users[{i}]");
        let u = item
            .as_object()
            .ok_or_else(|| format!("{path} must be a JSON object"))?;

        // Policy fields every protocol reads (`extract_user_policies`).
        let name = opt_str(u, "name", &path)?;
        let username = opt_str(u, "username", &path)?;
        opt_u64(u, "speed_limit_bps", &path)?;
        opt_u64(u, "device_limit", &path)?;
        for n in [name, username]
            .into_iter()
            .flatten()
            .filter(|n| !n.is_empty())
        {
            if !names.insert(n.to_string()) {
                return Err(format!("{path}: duplicate user name '{n}'"));
            }
        }

        let credential = match protocol {
            "vless" => {
                let id = req_uuid(u, "uuid", &path)?;
                if let Some(flow) = opt_str(u, "flow", &path)? {
                    validate_vless_flow(flow, cfg, &path)?;
                }
                id
            }
            "vmess" => req_uuid(u, "uuid", &path)?,
            "trojan" | "anytls" | "hysteria2" => req_nonempty(u, "password", &path)?.to_string(),
            "shadowsocks" => {
                let pw = req_nonempty(u, "password", &path)?;
                if let Some(method) = ss_method.as_deref().filter(|m| m.starts_with("2022-")) {
                    check_ss2022_key(pw, method, &format!("{path}.password"))?;
                }
                pw.to_string()
            }
            "snell" | "snell-v6" => req_nonempty(u, "key", &path)?.to_string(),
            "hysteria" => req_nonempty(u, "auth", &path)?.to_string(),
            "tuic" => {
                let id = req_uuid(u, "uuid", &path)?;
                req_nonempty(u, "password", &path)?;
                id
            }
            "naive" | "masque" | "socks" | "http" | "mixed" => {
                req_nonempty(u, "username", &path)?;
                req_nonempty(u, "password", &path)?;
                continue;
            }
            _ => continue,
        };
        if !credentials.insert(credential) {
            return Err(format!(
                "{path}: duplicate credential (same uuid/password/key as an earlier user)"
            ));
        }
    }
    Ok(())
}

/// Whether a routing rule opens an address instead of closing one.
pub fn is_allow_rule(rule: &Value) -> bool {
    rule["action"]
        .as_str()
        .is_some_and(|action| action.eq_ignore_ascii_case("allow"))
}

/// Checks a machine's routing object the way `build_router` does.
pub fn validate_routing(routing: &Value) -> Check {
    let obj = routing
        .as_object()
        .ok_or_else(|| "routing must be a JSON object".to_string())?;
    let path = "routing";
    opt_u64(obj, "connect_timeout_secs", path)?;
    opt_bool(obj, "block_private", path)?;
    if let Some(ds) = opt_str(obj, "domain_strategy", path)? {
        one_of(
            &ds.trim().to_ascii_lowercase(),
            &[
                "as_is",
                "asis",
                "ip_if_non_match",
                "ipifnonmatch",
                "",
                "ip_on_demand",
                "ipondemand",
            ],
            "routing.domain_strategy",
        )?;
    }
    let Some(rules) = obj.get("rules").filter(|v| !v.is_null()) else {
        return Ok(());
    };
    let rules = rules
        .as_array()
        .ok_or_else(|| "routing.rules must be a JSON array".to_string())?;
    for (idx, rule) in rules.iter().enumerate() {
        let rpath = format!("routing.rules[{idx}]");
        let r = rule
            .as_object()
            .ok_or_else(|| format!("{rpath} must be a JSON object"))?;
        let action = opt_str(r, "action", &rpath)?.unwrap_or("reject");
        let allow = action.eq_ignore_ascii_case("allow");
        if !allow && !action.eq_ignore_ascii_case("reject") {
            return Err(format!(
                "{rpath}.action: unsupported action '{action}' (only 'reject' and 'allow')"
            ));
        }
        let mut matched = false;
        if let Some(cidr) = opt_str(r, "cidr", &rpath)? {
            check_cidr(cidr, &format!("{rpath}.cidr"))?;
            matched = true;
        }
        for key in ["domain_suffix", "host", "user"] {
            matched |= opt_str(r, key, &rpath)?.is_some();
        }
        matched |= opt_u16(r, "port", &rpath)?.is_some();
        if let Some(range) = r.get("port_range").filter(|v| !v.is_null()) {
            let arr = range
                .as_array()
                .filter(|a| a.len() == 2)
                .ok_or_else(|| format!("{rpath}.port_range must be [start, end]"))?;
            for (i, p) in arr.iter().enumerate() {
                as_u16(p, &format!("{rpath}.port_range[{i}]"))?;
            }
            matched = true;
        }
        if !matched {
            return Err(format!(
                "{rpath}: specify at least one matcher (cidr, domain_suffix, host, port, port_range, user)"
            ));
        }
        // An exception to `block_private`, which the agent takes for addresses only.
        if allow {
            let host_is_ip = opt_str(r, "host", &rpath)?.map(|h| {
                let h = h.trim();
                let bare = h.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
                bare.unwrap_or(h).parse::<std::net::IpAddr>().is_ok()
            });
            let has_address = host_is_ip == Some(true) || opt_str(r, "cidr", &rpath)?.is_some();
            let has_domain =
                host_is_ip == Some(false) || opt_str(r, "domain_suffix", &rpath)?.is_some();
            if !has_address || has_domain {
                return Err(format!(
                    "{rpath}: 'allow' needs an IP address in 'cidr' or 'host', not a domain"
                ));
            }
        }
    }
    Ok(())
}

fn validate_stream_protocol(protocol: &str, listen: &str, obj: &Obj) -> Check {
    let path = "config";
    match protocol {
        // Panel-only: the flow of this node's users.
        "vless" => {
            if let Some(flow) = opt_str(obj, "flow", path)?.filter(|f| *f != "none") {
                validate_vless_flow(flow, obj, path)?;
            }
        }
        "trojan" => {
            if let Some(fb) = obj.get("fallbacks").filter(|v| !v.is_null()) {
                let arr = fb
                    .as_array()
                    .ok_or_else(|| "config.fallbacks must be a JSON array".to_string())?;
                for (i, item) in arr.iter().enumerate() {
                    let fpath = format!("config.fallbacks[{i}]");
                    let f = item
                        .as_object()
                        .ok_or_else(|| format!("{fpath} must be a JSON object"))?;
                    check_endpoint(req_str(f, "dest", &fpath)?, &format!("{fpath}.dest"))?;
                    for key in ["name", "alpn", "path"] {
                        opt_str(f, key, &fpath)?;
                    }
                    if opt_u64(f, "xver", &fpath)?.is_some_and(|x| x > u64::from(u8::MAX)) {
                        return Err(format!("{fpath}.xver out of range"));
                    }
                }
            }
        }
        "shadowsocks" => {
            let method = req_str(obj, "method", path)?.trim().to_ascii_lowercase();
            one_of(&method, SS_METHODS, "config.method")?;
            let password = opt_str(obj, "password", path)?.unwrap_or("");
            if method.starts_with("2022-") {
                check_ss2022_key(password, &method, "config.password")?;
            }
            opt_bool(obj, "udp", path)?;
        }
        "snell" => {
            req_nonempty(obj, "psk", path)?;
            match opt_u64(obj, "version", path)?.unwrap_or(5) {
                4 | 5 => {
                    if let Some(obfs) = opt_str(obj, "obfs", path)? {
                        one_of(
                            &obfs.to_ascii_lowercase(),
                            &["none", "", "http", "tls"],
                            "config.obfs",
                        )?;
                    }
                }
                6 => validate_snell_v6_mode(obj, listen)?,
                other => {
                    return Err(format!(
                        "config.version: unsupported snell version {other} (supported: 4, 5, 6)"
                    ));
                }
            }
        }
        "snell-v6" => {
            if let Some(v) = opt_u64(obj, "version", path)?
                && v != 6
            {
                return Err(format!(
                    "config.version: snell-v6 only supports version 6, got {v}"
                ));
            }
            req_nonempty(obj, "psk", path)?;
            validate_snell_v6_mode(obj, listen)?;
        }
        "dokodemo" => {
            if let Some(target) = opt_str(obj, "target", path)? {
                check_endpoint(target, "config.target")?;
            }
            opt_bool(obj, "udp", path)?;
            opt_bool(obj, "send_proxy_protocol", path)?;
        }
        _ => {}
    }
    Ok(())
}

fn validate_snell_v6_mode(obj: &Obj, listen: &str) -> Check {
    let Some(mode) = opt_str(obj, "mode", "config")? else {
        return Ok(());
    };
    let mode = mode.to_ascii_lowercase();
    one_of(&mode, &["default", "unshaped", "unsafe-raw"], "config.mode")?;
    if mode == "unsafe-raw"
        && !is_loopback(listen)
        && !opt_bool(obj, "allow_unsafe_raw_public", "config")?.unwrap_or(false)
    {
        return Err(
            "config.mode: 'unsafe-raw' disables encryption and PSK authentication; \
                    bind to loopback or set 'allow_unsafe_raw_public': true"
                .into(),
        );
    }
    Ok(())
}

/// Whether a node takes the client's address from a PROXY header or a forwarding header no
/// matter who sends it, so that clients can make one up and slip past device limits.
pub fn trusts_any_source(config: &Value) -> bool {
    let Some(t) = config.get("transport") else {
        return false;
    };
    let filled = |key: &str| {
        t.get(key).and_then(Value::as_array).is_some_and(|a| {
            a.iter()
                .any(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
        })
    };
    let on = |key: &str| t.get(key).and_then(Value::as_bool).unwrap_or(false);
    (on("accept_proxy_protocol")
        || on("detect_proxy_protocol")
        || filled("trusted_x_forwarded_for"))
        && !filled("trusted_proxies")
}

fn validate_transport(obj: &Obj, has_tls: bool, has_reality: bool) -> Check {
    let Some(val) = obj.get("transport").filter(|v| !v.is_null()) else {
        return Ok(());
    };
    let path = "config.transport";
    let t = val
        .as_object()
        .ok_or_else(|| format!("{path} must be a JSON object"))?;
    let kind = opt_str(t, "type", path)?
        .unwrap_or("tcp")
        .to_ascii_lowercase();
    opt_string_vec(t, "trusted_x_forwarded_for", path)?;
    for spec in opt_string_vec(t, "trusted_proxies", path)?.unwrap_or_default() {
        check_trusted_proxy(&spec, &format!("{path}.trusted_proxies"))?;
    }
    let no_outer_security = |kind: &str| -> Check {
        if has_tls || has_reality {
            Err(format!(
                "{path}: {kind} transport does not support top-level 'tls' or 'reality'"
            ))
        } else {
            Ok(())
        }
    };
    match kind.as_str() {
        "tcp" => {
            opt_bool(t, "accept_proxy_protocol", path)?;
            opt_bool(t, "detect_proxy_protocol", path)?;
        }
        "ws" | "httpupgrade" => {
            opt_str(t, "path", path)?;
            opt_str(t, "host", path)?;
        }
        "grpc" => {
            opt_str(t, "service_name", path)?;
            opt_str(t, "authority", path)?;
        }
        "xhttp" => {
            opt_str(t, "path", path)?;
            opt_str(t, "host", path)?;
            if let Some(mode) = opt_str(t, "mode", path)? {
                one_of(
                    &mode.to_ascii_lowercase(),
                    &["auto", "packet-up", "stream-up", "stream-one"],
                    "config.transport.mode",
                )?;
            }
            opt_u64(t, "max_sessions", path)?;
        }
        "h2" => {
            opt_str(t, "path", path)?;
            opt_string_vec(t, "hosts", path)?;
        }
        "quic" => {
            if !has_tls {
                return Err(format!("{path}: quic transport requires 'tls'"));
            }
        }
        "mkcp" => {
            no_outer_security("mkcp")?;
            if let Some(sec) = opt_str(t, "security", path)? {
                one_of(
                    &sec.to_ascii_lowercase(),
                    &["none", "", "original", "aes-128-gcm"],
                    "config.transport.security",
                )?;
            }
            opt_str(t, "seed", path)?;
            if let Some(header) = opt_str(t, "header", path)? {
                let header = header.to_ascii_lowercase();
                one_of(
                    &header,
                    &[
                        "none",
                        "",
                        "srtp",
                        "utp",
                        "wechat-video",
                        "dtls",
                        "wireguard",
                        "dns",
                    ],
                    "config.transport.header",
                )?;
                if header == "dns" {
                    req_str(t, "dns_domain", path)?;
                }
            }
        }
        "obfs" => {
            no_outer_security("obfs")?;
            if let Some(mode) = opt_str(t, "mode", path)? {
                one_of(
                    &mode.to_ascii_lowercase(),
                    &["http", "tls"],
                    "config.transport.mode",
                )?;
            }
        }
        "shadowtls" => {
            no_outer_security("shadowtls")?;
            if let Some(v) = opt_u64(t, "version", path)?
                && !(1..=3).contains(&v)
            {
                return Err(format!("{path}.version: unsupported version {v}"));
            }
            check_endpoint(req_str(t, "handshake", path)?, "config.transport.handshake")?;
            opt_str(t, "password", path)?;
            opt_bool(t, "strict_mode", path)?;
            if let Some(users) = t.get("users").filter(|v| !v.is_null()) {
                let arr = users
                    .as_array()
                    .ok_or_else(|| format!("{path}.users must be a JSON array"))?;
                for (i, item) in arr.iter().enumerate() {
                    let upath = format!("{path}.users[{i}]");
                    let u = item
                        .as_object()
                        .ok_or_else(|| format!("{upath} must be a JSON object"))?;
                    req_str(u, "name", &upath)?;
                    req_str(u, "password", &upath)?;
                }
            }
        }
        other => return Err(format!("{path}.type: unsupported transport '{other}'")),
    }
    Ok(())
}

fn validate_tls(val: &Value, path: &str) -> Check {
    let t = val
        .as_object()
        .ok_or_else(|| format!("{path} must be a JSON object"))?;
    let cert_pem = opt_str(t, "cert_pem", path)?;
    let key_pem = opt_str(t, "key_pem", path)?;
    if let (Some(cert), Some(key)) = (cert_pem, key_pem) {
        if !cert.contains("-----BEGIN CERTIFICATE-----") {
            return Err(format!("{path}.cert_pem: expected a PEM certificate"));
        }
        if !key.contains("PRIVATE KEY-----") {
            return Err(format!("{path}.key_pem: expected a PEM private key"));
        }
    } else {
        // Without both PEM fields the agent reads files on its own host.
        req_nonempty(t, "cert_path", path)?;
        req_nonempty(t, "key_path", path)?;
    }
    opt_string_vec(t, "alpn", path)?;
    opt_string_vec(t, "server_names", path)?;
    Ok(())
}

fn validate_reality(val: &Value, path: &str) -> Check {
    let r = val
        .as_object()
        .ok_or_else(|| format!("{path} must be a JSON object"))?;
    let key = req_str(r, "private_key", path)?;
    match decode_base64(key, true) {
        Some(bytes) if bytes.len() == 32 => {}
        _ => {
            return Err(format!(
                "{path}.private_key: expected a base64url X25519 key (32 bytes)"
            ));
        }
    }
    check_endpoint(req_str(r, "dest", path)?, &format!("{path}.dest"))?;
    let names = opt_string_vec(r, "server_names", path)?.unwrap_or_default();
    if !names.iter().any(|s| !s.trim().is_empty()) {
        return Err(format!(
            "{path}.server_names: at least one non-empty entry is required"
        ));
    }
    for sid in opt_string_vec(r, "short_ids", path)?.unwrap_or_default() {
        if sid.len() % 2 != 0 || sid.len() > 16 || !sid.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "{path}.short_ids: invalid short_id {sid:?} (even-length hex, at most 16 chars)"
            ));
        }
    }
    opt_string_vec(r, "alpn", path)?;
    opt_u64(r, "max_time_diff_secs", path)?;
    opt_u64(r, "dest_connect_timeout_secs", path)?;
    opt_bool(r, "imitate_dest", path)?;
    opt_str(r, "public_key", path)?;
    for key in ["min_client_ver", "max_client_ver"] {
        if let Some(v) = opt_str(r, key, path)? {
            let parts: Vec<&str> = v.trim().split('.').collect();
            if parts.len() > 3 || parts.iter().any(|p| p.parse::<u8>().is_err()) {
                return Err(format!("{path}.{key}: expected x[.y[.z]]"));
            }
        }
    }
    Ok(())
}

fn validate_vless_flow(flow: &str, cfg: &Obj, path: &str) -> Check {
    match flow {
        "" => Ok(()),
        "xtls-rprx-vision" => {
            let secured = present(cfg, "tls") || present(cfg, "reality");
            let transport = cfg.get("transport").filter(|v| !v.is_null());
            let tcp = transport
                .and_then(|t| t.get("type"))
                .and_then(Value::as_str)
                .is_none_or(|k| k.eq_ignore_ascii_case("tcp"));
            let proxy_protocol = ["accept_proxy_protocol", "detect_proxy_protocol"]
                .iter()
                .any(|k| transport.and_then(|t| t.get(*k)).and_then(Value::as_bool) == Some(true));
            if !secured || !tcp {
                Err(format!(
                    "{path}.flow: xtls-rprx-vision requires TCP transport with 'tls' or 'reality'"
                ))
            } else if proxy_protocol {
                Err(format!(
                    "{path}.flow: xtls-rprx-vision cannot be used with PROXY protocol (transport.accept_proxy_protocol / detect_proxy_protocol)"
                ))
            } else {
                Ok(())
            }
        }
        other => Err(format!("{path}.flow: unsupported flow '{other}'")),
    }
}

/// SS2022 keys are base64 of exactly the method's key length, or that many raw bytes.
fn check_ss2022_key(key: &str, method: &str, path: &str) -> Check {
    let len = if method == "2022-blake3-aes-128-gcm" {
        16
    } else {
        32
    };
    let decoded = decode_base64(key.trim(), false).map(|b| b.len());
    if decoded == Some(len) || key.len() == len {
        Ok(())
    } else {
        Err(format!(
            "{path}: {method} needs a {len}-byte key in base64 (e.g. `openssl rand -base64 {len}`)"
        ))
    }
}

fn check_endpoint(s: &str, path: &str) -> Check {
    let t = s.trim();
    let (host, port) = if let Some(rest) = t.strip_prefix('[') {
        rest.split_once("]:")
            .ok_or_else(|| format!("{path}: expected [ipv6]:port, got '{s}'"))?
    } else {
        t.rsplit_once(':')
            .ok_or_else(|| format!("{path}: expected host:port, got '{s}'"))?
    };
    match port.parse::<u16>() {
        Ok(p) if p != 0 && !host.is_empty() => Ok(()),
        _ => Err(format!(
            "{path}: expected host:port with a port 1-65535, got '{s}'"
        )),
    }
}

fn check_cidr(cidr: &str, path: &str) -> Check {
    let err = || format!("{path}: invalid CIDR '{cidr}'");
    let (ip, len) = cidr.split_once('/').ok_or_else(err)?;
    let ip: IpAddr = ip
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .map_err(|_| err())?;
    let len: u8 = len.parse().map_err(|_| err())?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    if len > max {
        return Err(err());
    }
    Ok(())
}

/// Mirrors `rose_core::TrustedProxyNet::parse`: a bare IP or `ip/prefix`, no brackets.
fn check_trusted_proxy(spec: &str, path: &str) -> Check {
    let err = || format!("{path}: invalid IP/CIDR '{spec}'");
    let t = spec.trim();
    let (ip, prefix) = match t.split_once('/') {
        Some((a, b)) => (a.trim(), Some(b.trim())),
        None => (t, None),
    };
    let ip: IpAddr = ip.parse().map_err(|_| err())?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    match prefix.map(str::parse::<u8>) {
        None => Ok(()),
        Some(Ok(p)) if p <= max => Ok(()),
        _ => Err(err()),
    }
}

fn is_loopback(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost") || h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Accepts a hyphenated (8-4-4-4-12) or compact 32-hex UUID, as `rose_core::Uuid` does.
fn req_uuid(obj: &Obj, key: &str, path: &str) -> Result<String, String> {
    let s = req_str(obj, key, path)?;
    let compact: String = match s.len() {
        32 => s.to_string(),
        36 if [8, 13, 18, 23].iter().all(|&i| s.as_bytes()[i] == b'-') => s.replace('-', ""),
        _ => String::new(),
    };
    if compact.len() == 32 && compact.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(compact.to_ascii_lowercase())
    } else {
        Err(format!("{path}.{key}: invalid UUID '{s}'"))
    }
}

/// Public key matching a Reality `private_key`, base64url without padding as clients expect it.
pub fn derive_reality_public_key(private_key: &str) -> Option<String> {
    let secret: [u8; 32] = decode_base64(private_key.trim(), true)?.try_into().ok()?;
    let public = x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(secret));
    let encoded = crate::shared::security::base64_encode(public.as_bytes());
    Some(
        encoded
            .trim_end_matches('=')
            .replace('+', "-")
            .replace('/', "_"),
    )
}

fn decode_base64(input: &str, url_safe: bool) -> Option<Vec<u8>> {
    let trimmed = input.trim_end_matches('=');
    let mut out = Vec::with_capacity(trimmed.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0u8);
    for b in trimmed.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' if !url_safe => 62,
            b'/' if !url_safe => 63,
            b'-' if url_safe => 62,
            b'_' if url_safe => 63,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    (bits < 6).then_some(out)
}

fn present(obj: &Obj, key: &str) -> bool {
    obj.get(key).is_some_and(|v| !v.is_null())
}

fn one_of(value: &str, allowed: &[&str], path: &str) -> Check {
    if allowed.contains(&value) {
        Ok(())
    } else {
        let shown: Vec<&str> = allowed.iter().copied().filter(|a| !a.is_empty()).collect();
        Err(format!(
            "{path}: unsupported value '{value}' (expected one of {})",
            shown.join(", ")
        ))
    }
}

fn opt_str<'a>(obj: &'a Obj, key: &str, path: &str) -> Result<Option<&'a str>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("{path}.{key}: expected string")),
    }
}

fn req_str<'a>(obj: &'a Obj, key: &str, path: &str) -> Result<&'a str, String> {
    opt_str(obj, key, path)?.ok_or_else(|| format!("{path}.{key} is required"))
}

fn req_nonempty<'a>(obj: &'a Obj, key: &str, path: &str) -> Result<&'a str, String> {
    let s = req_str(obj, key, path)?;
    if s.trim().is_empty() {
        return Err(format!("{path}.{key} must not be empty"));
    }
    Ok(s)
}

fn opt_bool(obj: &Obj, key: &str, path: &str) -> Result<Option<bool>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_bool()
            .map(Some)
            .ok_or_else(|| format!("{path}.{key}: expected boolean")),
    }
}

fn opt_u64(obj: &Obj, key: &str, path: &str) -> Result<Option<u64>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("{path}.{key}: expected non-negative integer")),
    }
}

fn as_u16(v: &Value, path: &str) -> Result<u16, String> {
    v.as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .ok_or_else(|| format!("{path}: expected a port 0-65535"))
}

fn opt_u16(obj: &Obj, key: &str, path: &str) -> Result<Option<u16>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => as_u16(v, &format!("{path}.{key}")).map(Some),
    }
}

fn opt_string_vec(obj: &Obj, key: &str, path: &str) -> Result<Option<Vec<String>>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let arr = v
                .as_array()
                .ok_or_else(|| format!("{path}.{key}: expected array of strings"))?;
            arr.iter()
                .enumerate()
                .map(|(i, s)| {
                    s.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| format!("{path}.{key}[{i}]: expected string"))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Some)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const UUID: &str = "11111111-1111-1111-1111-111111111111";

    fn reality() -> Value {
        json!({ "private_key": KEY, "dest": "www.example.com:443", "server_names": ["www.example.com"] })
    }

    #[test]
    fn accepts_typical_nodes() {
        let tls = json!({ "cert_path": "/c.pem", "key_path": "/k.pem" });
        let cases = [
            (
                "vless",
                json!({ "reality": reality() }),
                json!([{ "uuid": UUID, "flow": "xtls-rprx-vision", "name": "a" }]),
            ),
            (
                "vmess",
                json!({ "transport": { "type": "ws", "path": "/ray" } }),
                json!([{ "uuid": UUID.replace('-', "") }]),
            ),
            (
                "trojan",
                json!({ "tls": tls }),
                json!([{ "password": "p" }]),
            ),
            (
                "shadowsocks",
                json!({ "method": "2022-blake3-aes-128-gcm", "password": "AAAAAAAAAAAAAAAAAAAAAA==" }),
                json!([{ "password": "BBBBBBBBBBBBBBBBBBBBBA==" }]),
            ),
            (
                "hysteria2",
                json!({ "tls": tls }),
                json!([{ "password": "p", "speed_limit_bps": 1000 }]),
            ),
            (
                "tuic",
                json!({ "tls": tls, "congestion_control": "BBR" }),
                json!([{ "uuid": UUID, "password": "p" }]),
            ),
            (
                "snell",
                json!({ "psk": "x", "version": 6, "mode": "unshaped" }),
                json!([{ "key": "k" }]),
            ),
            (
                "socks",
                json!({}),
                json!([{ "username": "u", "password": "p" }]),
            ),
            (
                "vless",
                json!({ "transport": { "type": "mkcp", "header": "dns", "dns_domain": "a.com" } }),
                json!([]),
            ),
        ];
        for (proto, cfg, users) in cases {
            let users = users.as_array().unwrap().clone();
            assert_eq!(
                validate_node(proto, "0.0.0.0", &cfg, &users),
                Ok(()),
                "{proto} {cfg}"
            );
        }
    }

    #[test]
    fn trusted_proxies_follow_rose_parsing() {
        let node = |tp: Value| {
            validate_node(
                "vmess",
                "0.0.0.0",
                &json!({ "transport": { "type": "ws", "trusted_proxies": tp } }),
                &[json!({ "uuid": UUID })],
            )
        };
        assert!(
            node(json!([
                "10.0.0.0/8",
                "173.245.48.0/20",
                "::1",
                "2001:db8::/32"
            ]))
            .is_ok()
        );
        assert!(node(json!(["10.0.0.0/33"])).is_err());
        assert!(node(json!(["[::1]"])).is_err());
        assert!(node(json!(["example.com"])).is_err());
    }

    #[test]
    fn client_addresses_from_anyone_are_noticed() {
        let open = |t: Value| trusts_any_source(&json!({ "transport": t }));
        assert!(open(
            json!({ "type": "tcp", "accept_proxy_protocol": true })
        ));
        assert!(open(
            json!({ "type": "tcp", "detect_proxy_protocol": true, "trusted_proxies": [] })
        ));
        assert!(open(
            json!({ "type": "ws", "trusted_x_forwarded_for": ["X-Real-IP"] })
        ));
        assert!(!open(
            json!({ "type": "ws", "trusted_x_forwarded_for": ["X-Real-IP"], "trusted_proxies": ["::/0"] })
        ));
        assert!(!open(
            json!({ "type": "ws", "trusted_x_forwarded_for": [" "] })
        ));
        assert!(!open(
            json!({ "type": "tcp", "accept_proxy_protocol": false })
        ));
        assert!(!trusts_any_source(&json!({})));
    }

    #[test]
    fn rejects_what_the_agent_rejects() {
        let tls = json!({ "cert_path": "/c.pem", "key_path": "/k.pem" });
        let cases = [
            (
                "vless",
                json!({}),
                json!([{ "uuid": "not-a-uuid" }]),
                "invalid UUID",
            ),
            (
                "vless",
                json!({ "transport": { "type": "ws" }, "tls": tls }),
                json!([{ "uuid": UUID, "flow": "xtls-rprx-vision" }]),
                "requires TCP",
            ),
            (
                "vless",
                json!({ "transport": { "type": "ws" }, "tls": tls, "flow": "xtls-rprx-vision" }),
                json!([]),
                "requires TCP",
            ),
            (
                "vless",
                json!({ "tls": tls, "flow": "xtls-rprx-direct" }),
                json!([]),
                "unsupported flow",
            ),
            (
                "vless",
                json!({ "reality": { "private_key": "short", "dest": "a:443", "server_names": ["a"] } }),
                json!([]),
                "X25519",
            ),
            (
                "vless",
                json!({ "reality": { "private_key": KEY, "dest": "a:443" } }),
                json!([]),
                "server_names",
            ),
            (
                "vless",
                json!({ "transport": { "type": "quic" } }),
                json!([]),
                "requires 'tls'",
            ),
            (
                "vless",
                json!({ "tls": tls, "transport": { "type": "mkcp" } }),
                json!([]),
                "does not support",
            ),
            (
                "vless",
                json!({ "transport": { "type": "mkcp", "header": "dns" } }),
                json!([]),
                "dns_domain",
            ),
            (
                "vless",
                json!({ "transport": { "type": "xhttp", "mode": "" } }),
                json!([]),
                "transport.mode",
            ),
            (
                "vless",
                json!({ "transport": { "type": "kcp" } }),
                json!([]),
                "unsupported transport",
            ),
            (
                "trojan",
                json!({ "tls": { "cert_pem": "x" } }),
                json!([]),
                "cert_path",
            ),
            (
                "trojan",
                json!({}),
                json!([{ "password": "" }]),
                "must not be empty",
            ),
            (
                "trojan",
                json!({}),
                json!([{ "password": "a" }, { "password": "a" }]),
                "duplicate credential",
            ),
            (
                "trojan",
                json!({}),
                json!([{ "name": "x", "password": "a" }, { "name": "x", "password": "b" }]),
                "duplicate user name",
            ),
            (
                "shadowsocks",
                json!({ "method": "rc4" }),
                json!([]),
                "config.method",
            ),
            (
                "shadowsocks",
                json!({ "method": "2022-blake3-aes-256-gcm", "password": "short" }),
                json!([]),
                "32-byte key",
            ),
            (
                "shadowsocks",
                json!({ "method": "2022-blake3-chacha20-poly1305", "password": KEY }),
                json!([{ "password": "p" }]),
                "multiple users",
            ),
            ("snell", json!({}), json!([]), "psk is required"),
            (
                "snell-v6",
                json!({ "psk": "x", "mode": "unsafe-raw" }),
                json!([]),
                "unsafe-raw",
            ),
            ("hysteria2", json!({}), json!([]), "tls is required"),
            (
                "hysteria",
                json!({ "tls": tls }),
                json!([{ "password": "p" }]),
                "auth is required",
            ),
            (
                "naive",
                json!({}),
                json!([{ "password": "p" }]),
                "username is required",
            ),
            (
                "socks",
                json!({}),
                json!([{ "username": "u", "password": "p", "device_limit": -1 }]),
                "device_limit",
            ),
        ];
        for (proto, cfg, users, want) in cases {
            let users = users.as_array().unwrap().clone();
            let err = validate_node(proto, "0.0.0.0", &cfg, &users).expect_err(want);
            assert!(
                err.contains(want),
                "{proto} {cfg}: got '{err}', want '{want}'"
            );
        }
        let raw = json!({ "psk": "x", "mode": "unsafe-raw" });
        assert_eq!(validate_node("snell-v6", "127.0.0.1", &raw, &[]), Ok(()));
    }

    #[test]
    fn routing_follows_build_router() {
        assert_eq!(validate_routing(&json!({ "rules": [] })), Ok(()));
        assert_eq!(validate_routing(&json!({ "block_private": false })), Ok(()));
        assert_eq!(
            validate_routing(&json!({
                "domain_strategy": "IP_ON_DEMAND",
                "rules": [
                    { "cidr": "10.0.0.0/8", "port": 22 },
                    { "domain_suffix": "ads.example" },
                    { "port_range": [6881, 6889], "action": "Reject" },
                    { "user": "sub:1" },
                    { "host": "203.0.113.5", "port": 443, "action": "allow" },
                    { "host": "[2001:db8::5]", "action": "allow" },
                    { "cidr": "10.0.0.5/32", "user": "sub:1", "action": "Allow" }
                ]
            })),
            Ok(())
        );
        for (routing, want) in [
            (json!([]), "JSON object"),
            (json!({ "block_private": "no" }), "block_private"),
            (
                json!({ "domain_strategy": "prefer_ipv4" }),
                "domain_strategy",
            ),
            (
                json!({ "rules": [{ "cidr": "10.0.0.0/8", "action": "direct" }] }),
                "only 'reject' and 'allow'",
            ),
            (
                json!({ "rules": [{ "port": 443, "action": "allow" }] }),
                "needs an IP address",
            ),
            (
                json!({ "rules": [{ "host": "panel.example", "action": "allow" }] }),
                "needs an IP address",
            ),
            (
                json!({ "rules": [{ "cidr": "10.0.0.0/8", "domain_suffix": "a.example", "action": "allow" }] }),
                "needs an IP address",
            ),
            (
                json!({ "rules": [{ "action": "reject" }] }),
                "at least one matcher",
            ),
            (
                json!({ "rules": [{ "cidr": "10.0.0.0/33" }] }),
                "invalid CIDR",
            ),
            (json!({ "rules": [{ "port": 70000 }] }), "port"),
            (json!({ "rules": [{ "port_range": [1] }] }), "port_range"),
            (json!({ "rules": {} }), "JSON array"),
        ] {
            let err = validate_routing(&routing).expect_err(want);
            assert!(err.contains(want), "{routing}: got '{err}', want '{want}'");
        }
    }

    #[test]
    fn reality_public_key_is_derived_from_private_key() {
        // Expected value computed with `openssl pkey -pubout`.
        assert_eq!(
            derive_reality_public_key("dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqwXf7pR25LCo").as_deref(),
            Some("KVPpfcoSKfl8YAvsLBf-6qs1zkvt9msdQvFqRJ3FwF8")
        );
        assert!(derive_reality_public_key("short").is_none());
    }
}
