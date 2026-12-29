//! Names for addresses (PTR records), kept in a PowerDNS server through its HTTP API.

use super::contracts::{RdnsSettingsView, SaveRdnsReq};
use super::entities::*;
use super::instances::Caller;
use super::{Idc, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::http_client;
use crate::shared::tx::{Tx, json};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::IpAddr;

const KEY: &str = "idc_rdns";
const TTL: u32 = 3600;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// Base address of the API, such as `http://127.0.0.1:8081`; off if empty.
    url: String,
    key: String,
}

fn load(tx: &Tx<'_>) -> AppResult<Settings> {
    let raw = tx.text(
        "SELECT value FROM system_settings WHERE key = ?1",
        &[KEY.into()],
    )?;
    raw.map_or(Ok(Settings::default()), |raw| {
        serde_json::from_str(&raw).map_err(|e| AppError::internal(e.to_string()))
    })
}

pub(super) fn is_on(tx: &Tx<'_>) -> AppResult<bool> {
    Ok(!load(tx)?.url.is_empty())
}

impl Idc {
    pub fn rdns_settings(&self) -> AppResult<RdnsSettingsView> {
        let settings = self.tx(load)?;
        Ok(RdnsSettingsView {
            url: settings.url,
            key_set: !settings.key.is_empty(),
        })
    }

    pub fn save_rdns_settings(&self, req: SaveRdnsReq) -> AppResult<()> {
        let url = req.url.trim().trim_end_matches('/').to_string();
        let given = req.key.trim().to_string();
        let web = url.starts_with("http://") || url.starts_with("https://");
        if !url.is_empty() && (!web || url.contains(char::is_whitespace)) {
            return Err(AppError::bad_request(
                "PowerDNS 地址需以 http:// 或 https:// 开头",
            ));
        }
        self.tx(|tx| {
            let old = load(tx)?;
            // Whoever may change this cannot see the key, so it must not follow to another
            // server.
            let key = match given.as_str() {
                "" if url.is_empty() => String::new(),
                "" if old.url == url && !old.key.is_empty() => old.key,
                "" => return Err(AppError::bad_request("请填写 PowerDNS 的 API 密钥")),
                _ => given.clone(),
            };
            let settings = Settings { url, key };
            tx.run(
                "INSERT INTO system_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                &[KEY.into(), json(&settings), now().into()],
            )
        })?;
        Ok(())
    }
}

/// Names an address of an instance, or takes its name away if `name` is empty.
pub async fn set(
    state: &AppState,
    caller: Caller<'_>,
    instance_id: &str,
    ip_id: i64,
    name: &str,
) -> AppResult<()> {
    let name = checked_name(name)?;
    let (settings, instance, ip) = state.idc.tx(|tx| {
        let instance = caller.instance(tx, instance_id)?;
        let ips = addresses_of(tx, instance_id)?;
        let ip = ips.into_iter().find(|ip| ip.id == ip_id);
        let ip = ip.ok_or_else(|| AppError::not_found("这台云主机没有这个地址"))?;
        if ip.nat_port.is_some() {
            return Err(AppError::conflict("共享的公网 IP 不能设置反向解析"));
        }
        Ok((load(tx)?, instance, ip))
    })?;
    if settings.url.is_empty() {
        return Err(AppError::conflict("没有开启反向解析"));
    }
    if !state
        .idc
        .rdns_limiter
        .attempt(&instance.user_id.to_string())
    {
        return Err(AppError::too_many_requests("修改过于频繁，请稍后再试"));
    }
    publish(&settings, &ip.address, name.as_deref()).await?;
    let kept = state.idc.tx(|tx| {
        tx.run(
            "UPDATE idc.ips SET rdns = ?3 WHERE id = ?1 AND instance_id = ?2",
            &[ip_id.into(), instance_id.into(), name.into()],
        )
    })?;
    if kept == 0 {
        // Released meanwhile: the name is not for whoever comes next.
        publish(&settings, &ip.address, None).await?;
    }
    state.idc.changed(Some(instance.user_id));
    Ok(())
}

/// Takes the names of addresses away that nobody has any more.
pub(super) async fn clean_up(state: &AppState) -> AppResult<()> {
    let (settings, left) = state.idc.tx(|tx| {
        let left: Vec<Ip> = tx.list("WHERE instance_id IS NULL AND rdns IS NOT NULL", &[])?;
        Ok((load(tx)?, left))
    })?;
    if settings.url.is_empty() {
        return Ok(());
    }
    for ip in left {
        publish(&settings, &ip.address, None).await?;
        state.idc.tx(|tx| {
            tx.run(
                "UPDATE idc.ips SET rdns = NULL WHERE id = ?1 AND instance_id IS NULL",
                &[ip.id.into()],
            )
        })?;
    }
    Ok(())
}

fn checked_name(raw: &str) -> AppResult<Option<String>> {
    let name = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if name.is_empty() {
        return Ok(None);
    }
    let label = |l: &str| {
        (1..=63).contains(&l.len())
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    if name.len() <= 253 && name.contains('.') && name.split('.').all(label) {
        Ok(Some(name))
    } else {
        Err(AppError::bad_request("域名格式如 mail.example.com"))
    }
}

/// The name of an address in the reverse zones, with the dot at the end.
fn pointer(address: &str) -> AppResult<String> {
    let addr: IpAddr = address
        .parse()
        .map_err(|_| AppError::internal("stored address is invalid"))?;
    Ok(match addr {
        IpAddr::V4(v4) => {
            let [a, b, c, d] = v4.octets();
            format!("{d}.{c}.{b}.{a}.in-addr.arpa.")
        }
        IpAddr::V6(v6) => {
            let digits = format!("{:032x}", v6.to_bits());
            let mut out: String = digits.chars().rev().flat_map(|c| [c, '.']).collect();
            out.push_str("ip6.arpa.");
            out
        }
    })
}

async fn publish(settings: &Settings, address: &str, name: Option<&str>) -> AppResult<()> {
    let failed = |e: String| {
        tracing::warn!(event = "idc.rdns_failed", address, error = %e, "PowerDNS did not take a name");
        AppError::conflict("反向解析服务器没有接受，请联系客服")
    };
    let pointer = pointer(address)?;
    let base = format!("{}/api/v1/servers/localhost/zones", settings.url);
    let client = http_client::outbound();
    let answer = client.get(&base).header("x-api-key", &settings.key);
    let answer = answer.send().await.map_err(|e| failed(e.to_string()))?;
    if !answer.status().is_success() {
        return Err(failed(format!("listing the zones: {}", answer.status())));
    }
    let text = answer.text().await.map_err(|e| failed(e.to_string()))?;
    let zones: Vec<Value> = serde_json::from_str(&text).map_err(|e| failed(e.to_string()))?;
    let zone = zone_of(&pointer, zones.iter().filter_map(|z| z["name"].as_str()))
        .ok_or_else(|| failed(format!("no zone for {pointer}")))?;
    let mut set = serde_json::json!({ "name": pointer, "type": "PTR", "changetype": "DELETE" });
    if let Some(name) = name {
        set["changetype"] = "REPLACE".into();
        set["ttl"] = TTL.into();
        set["records"] = serde_json::json!([{ "content": format!("{name}."), "disabled": false }]);
    }
    let answer = client
        // `/` may stand in the names of zones smaller than a /24; PowerDNS wants it as `=2F`.
        .patch(format!("{base}/{}", zone.replace('/', "=2F")))
        .header("x-api-key", &settings.key)
        .header("content-type", "application/json")
        .body(serde_json::json!({ "rrsets": [set] }).to_string())
        .send()
        .await
        .map_err(|e| failed(e.to_string()))?;
    if answer.status().is_success() {
        Ok(())
    } else {
        Err(failed(format!("changing {zone}: {}", answer.status())))
    }
}

/// The smallest zone that has this name.
fn zone_of<'a>(name: &str, zones: impl Iterator<Item = &'a str>) -> Option<String> {
    zones
        .filter(|z| name == *z || name.ends_with(&format!(".{z}")))
        .max_by_key(|z| z.len())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_have_their_place_in_the_reverse_zones() {
        let v4 = pointer("192.0.2.10").unwrap();
        assert_eq!(v4, "10.2.0.192.in-addr.arpa.");
        let v6 = pointer("2001:db8::1").unwrap();
        assert!(v6.starts_with("1.0.0.0.") && v6.ends_with(".8.b.d.0.1.0.0.2.ip6.arpa."));
        assert_eq!(v6.len(), 32 * 2 + "ip6.arpa.".len());
        let zones = ["0.192.in-addr.arpa.", "2.0.192.in-addr.arpa.", "example."];
        assert_eq!(zone_of(&v4, zones.into_iter()).unwrap(), zones[1]);
        assert_eq!(
            zone_of("10.12.0.192.in-addr.arpa.", zones[1..].iter().copied()),
            None
        );
    }

    #[test]
    fn only_host_names_will_do() {
        assert_eq!(
            checked_name(" Mail.Example.com. ").unwrap().unwrap(),
            "mail.example.com"
        );
        assert_eq!(checked_name("").unwrap(), None);
        for bad in ["host", "a b.com", "-a.com", "a..com", "例子.com"] {
            assert!(checked_name(bad).is_err(), "{bad}");
        }
    }
}
