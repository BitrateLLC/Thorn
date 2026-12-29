//! Which instance has which address, and ports of a shared one.

use super::contracts::*;
use super::entities::*;
use super::{Idc, catalog, jobs, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::Tx;
use std::fmt::Write;
use thorn_data::SqlValue;

const MOST_EXTRA: usize = 64;
/// Free, and nobody used it a moment ago: mail servers and firewalls elsewhere may still hold
/// a grudge against the last owner.
const FREE: &str = "pool_id = ?1 AND instance_id IS NULL
    AND (released_at IS NULL OR released_at <= ?2)";

fn rested(tx: &Tx<'_>) -> AppResult<i64> {
    let hours = catalog::load_settings(tx)?.ip_rest_hours;
    Ok(now() - hours * 3600)
}

pub(super) fn count_free(tx: &Tx<'_>, pool_id: i64) -> AppResult<i64> {
    tx.count(
        &format!("SELECT COUNT(*) FROM idc.ips WHERE {FREE}"),
        &[pool_id.into(), rested(tx)?.into()],
    )
}

/// Gives an instance the next free address of a pool; `false` if there is none.
pub(super) fn take(tx: &Tx<'_>, pool: &Pool, instance_id: &str, extra: bool) -> AppResult<bool> {
    let free: Option<Ip> = tx.one(
        // One that still has a name in the DNS only if there is no other.
        &format!("WHERE {FREE} ORDER BY CASE WHEN rdns IS NULL THEN 0 ELSE 1 END, id LIMIT 1"),
        &[pool.id.into(), rested(tx)?.into()],
    )?;
    let Some(ip) = free else { return Ok(false) };
    assign(tx, ip.id, instance_id, extra)?;
    Ok(true)
}

fn assign(tx: &Tx<'_>, ip_id: i64, instance_id: &str, extra: bool) -> AppResult<()> {
    tx.run(
        "UPDATE idc.ips SET instance_id = ?2, extra = ?3, released_at = NULL WHERE id = ?1",
        &[ip_id.into(), instance_id.into(), extra.into()],
    )?;
    Ok(())
}

pub(super) fn release_all(tx: &Tx<'_>, instance_id: &str) -> AppResult<()> {
    release(tx, "instance_id = ?1", instance_id.into())
}

fn release(tx: &Tx<'_>, which: &str, param: SqlValue) -> AppResult<()> {
    tx.run(
        &format!(
            "UPDATE idc.ips SET instance_id = NULL, extra = 0, released_at = ?2 WHERE {which}"
        ),
        &[param, now().into()],
    )?;
    Ok(())
}

/// The address an administrator picked, or the next free one.
fn choose(
    tx: &Tx<'_>,
    pool: &Pool,
    picked: Option<i64>,
    instance_id: &str,
    extra: bool,
) -> AppResult<()> {
    let Some(id) = picked else {
        return if take(tx, pool, instance_id, extra)? {
            Ok(())
        } else {
            Err(AppError::conflict(format!(
                "IP 池「{}」没有空闲地址",
                pool.name
            )))
        };
    };
    let ip: Option<Ip> = tx.one(
        "WHERE id = ?1 AND pool_id = ?2 AND instance_id IS NULL",
        &[id.into(), pool.id.into()],
    )?;
    let ip = ip.ok_or_else(|| AppError::conflict("这个地址已被使用，请刷新后重选"))?;
    assign(tx, ip.id, instance_id, extra)
}

/// Changes the addresses of an instance and has the machine follow.
fn change(
    state: &AppState,
    id: &str,
    f: impl FnOnce(&Tx<'_>, &Instance, Vec<Ip>) -> AppResult<()>,
) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        if instance.status != Status::Active {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        f(tx, &instance, addresses_of(tx, id)?)?;
        tx.run(
            "UPDATE idc.instances SET retry_at = NULL, updated_at = ?2 WHERE id = ?1",
            &[id.into(), now().into()],
        )?;
        Ok(instance.user_id)
    })?;
    jobs::reconcile(state, id)?;
    state.idc.changed(Some(owner));
    Ok(())
}

fn held(ips: &[Ip], ip_id: i64) -> AppResult<&Ip> {
    ips.iter()
        .find(|ip| ip.id == ip_id)
        .ok_or_else(|| AppError::not_found("这台云主机没有这个地址"))
}

pub fn add(state: &AppState, id: &str, req: AddInstanceAddressReq) -> AppResult<()> {
    change(state, id, |tx, instance, ips| {
        let pool = require_pool(tx, req.pool_id)?;
        if pool.cluster_id != instance.cluster_id {
            return Err(AppError::bad_request("IP 池不属于这个集群"));
        }
        if ips.len() > MOST_EXTRA {
            return Err(AppError::conflict(format!(
                "一台云主机最多附加 {MOST_EXTRA} 个地址"
            )));
        }
        // An instance has one card.
        for ip in &ips {
            let has = require_pool(tx, ip.pool_id)?;
            if (&has.bridge, has.vlan) != (&pool.bridge, pool.vlan) {
                return Err(AppError::bad_request("IP 池的网桥与 VLAN 要和现有地址一样"));
            }
        }
        choose(tx, &pool, req.address_id, id, true)
    })
}

pub fn replace(state: &AppState, id: &str, ip_id: i64, picked: Option<i64>) -> AppResult<()> {
    change(state, id, |tx, _, ips| {
        let old = held(&ips, ip_id)?;
        let pool = require_pool(tx, old.pool_id)?;
        choose(tx, &pool, picked, id, old.extra)?;
        release(tx, "id = ?1", old.id.into())
    })
}

pub fn drop_one(state: &AppState, id: &str, ip_id: i64) -> AppResult<()> {
    change(state, id, |tx, _, ips| {
        if !held(&ips, ip_id)?.extra {
            return Err(AppError::conflict("主地址只能更换，不能移除"));
        }
        release(tx, "id = ?1", ip_id.into())
    })
}

// ---- Shared addresses ----

pub(super) fn checked_nat(nat: Option<Nat>, family: i64) -> AppResult<Option<Nat>> {
    let Some(mut nat) = nat else { return Ok(None) };
    if family != 4 {
        return Err(AppError::bad_request("只有 IPv4 池可以共享公网 IP"));
    }
    nat.ip = nat
        .ip
        .trim()
        .parse::<std::net::Ipv4Addr>()
        .map_err(|_| AppError::bad_request("公网 IP 不正确"))?
        .to_string();
    if !(1024..=65_000).contains(&nat.first_port) {
        return Err(AppError::bad_request("起始端口需在 1024~65000 之间"));
    }
    if !(3..=1000).contains(&nat.ports) {
        return Err(AppError::bad_request("每台的端口数需在 3~1000 之间"));
    }
    Ok(Some(nat))
}

/// Gives every address of the pool that has no ports a block of its own. They stay the same
/// from then on, so the rules on the router do too.
pub(super) fn allot_ports(tx: &Tx<'_>, pool_id: i64) -> AppResult<()> {
    let pool = require_pool(tx, pool_id)?;
    let Some(nat) = &pool.nat else {
        tx.run(
            "UPDATE idc.ips SET nat_port = NULL WHERE pool_id = ?1",
            &[pool_id.into()],
        )?;
        return Ok(());
    };
    let ips: Vec<Ip> = tx.list("WHERE pool_id = ?1 ORDER BY id", &[pool_id.into()])?;
    let taken: std::collections::HashSet<i64> = ips.iter().filter_map(|ip| ip.nat_port).collect();
    let mut free = (0..)
        .map(|n| nat.first_port + n * nat.ports)
        .take_while(|port| port + nat.ports - 1 <= 65_535)
        .filter(|port| !taken.contains(port));
    for ip in ips.iter().filter(|ip| ip.nat_port.is_none()) {
        let port = free.next().ok_or_else(|| {
            AppError::bad_request(format!(
                "端口不够分给 {} 个地址，请减少每台的端口数或地址",
                ips.len()
            ))
        })?;
        tx.run(
            "UPDATE idc.ips SET nat_port = ?2 WHERE id = ?1",
            &[ip.id.into(), port.into()],
        )?;
    }
    Ok(())
}

impl Idc {
    /// Rules for nftables on the router (often the node itself) that has the public address.
    pub fn nat_script(&self, pool_id: i64) -> AppResult<NatScriptView> {
        self.tx(|tx| {
            let pool = require_pool(tx, pool_id)?;
            let Some(nat) = &pool.nat else {
                return Err(AppError::bad_request("这个 IP 池没有共享公网 IP"));
            };
            let ips: Vec<Ip> = tx.list("WHERE pool_id = ?1 ORDER BY id", &[pool_id.into()])?;
            let network = catalog::network_of_pool(tx, &pool)?;
            let script = script(pool_id, nat, network.map(|n| n.to_string()), &ips);
            Ok(NatScriptView { script })
        })
    }
}

/// The first port of a block leads to SSH, the second to Remote Desktop, the others to the
/// same port of the machine.
fn script(pool_id: i64, nat: &Nat, network: Option<String>, ips: &[Ip]) -> String {
    let mut out = format!(
        "#!/usr/sbin/nft -f\ntable ip thorn_nat_{pool_id}\ndelete table ip thorn_nat_{pool_id}\n\
         table ip thorn_nat_{pool_id} {{\n    chain prerouting {{\n        \
         type nat hook prerouting priority dstnat;\n"
    );
    for ip in ips {
        let Some(first) = ip.nat_port else { continue };
        let (public, address) = (&nat.ip, &ip.address);
        let (rdp, from, to) = (first + 1, first + 2, first + nat.ports - 1);
        let _ = write!(
            out,
            "        ip daddr {public} tcp dport {first} dnat to {address}:22\n        \
             ip daddr {public} tcp dport {rdp} dnat to {address}:3389\n        \
             ip daddr {public} tcp dport {from}-{to} dnat to {address}\n        \
             ip daddr {public} udp dport {from}-{to} dnat to {address}\n"
        );
    }
    out.push_str("    }\n");
    if let Some(network) = network {
        let _ = write!(
            out,
            "    chain postrouting {{\n        type nat hook postrouting priority srcnat;\n        \
             ip saddr {network} ip daddr != {network} snat to {}\n    }}\n",
            nat.ip
        );
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_router_sends_each_block_to_its_machine() {
        let nat = Nat {
            ip: "203.0.113.5".into(),
            first_port: 10_000,
            ports: 20,
        };
        let ip = |n: i64| Ip {
            id: n,
            pool_id: 1,
            address: format!("10.0.0.{n}"),
            instance_id: None,
            extra: false,
            rdns: None,
            nat_port: Some(10_000 + (n - 2) * 20),
        };
        let text = script(7, &nat, Some("10.0.0.0/24".into()), &[ip(2), ip(3)]);
        for line in [
            "table ip thorn_nat_7 {",
            "ip daddr 203.0.113.5 tcp dport 10000 dnat to 10.0.0.2:22",
            "ip daddr 203.0.113.5 tcp dport 10021 dnat to 10.0.0.3:3389",
            "ip daddr 203.0.113.5 udp dport 10022-10039 dnat to 10.0.0.3",
            "ip saddr 10.0.0.0/24 ip daddr != 10.0.0.0/24 snat to 203.0.113.5",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
        assert_eq!(text.matches('{').count(), text.matches('}').count());
    }
}
