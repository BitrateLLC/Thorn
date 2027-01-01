//! Which instance has which address, what customers can do about that, and ports of a shared
//! one.

use super::contracts::*;
use super::entities::*;
use super::instances::Caller;
use super::orders::{self, NewOrder};
use super::{Idc, catalog, jobs, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::Tx;
use std::fmt::Write;
use thorn_data::SqlValue;
use thorn_data::entities::UserEntity;

const MOST_EXTRA: usize = 64;
/// An owner may change an address this often: the old one is out of use for a while.
const CHANGE_EVERY_SECS: i64 = 86_400;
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

/// Gives an instance the next free address of a pool; `false` if there is none. One on top of
/// its own has a price a month.
pub(super) fn take(
    tx: &Tx<'_>,
    pool: &Pool,
    instance_id: &str,
    extra: Option<i64>,
) -> AppResult<bool> {
    let free: Option<Ip> = tx.one(
        // One that still has a name in the DNS only if there is no other.
        &format!("WHERE {FREE} ORDER BY CASE WHEN rdns IS NULL THEN 0 ELSE 1 END, id LIMIT 1"),
        &[pool.id.into(), rested(tx)?.into()],
    )?;
    let Some(ip) = free else { return Ok(false) };
    assign(tx, ip.id, instance_id, extra)?;
    Ok(true)
}

fn assign(tx: &Tx<'_>, ip_id: i64, instance_id: &str, extra: Option<i64>) -> AppResult<()> {
    tx.run(
        "UPDATE idc.ips SET instance_id = ?2, extra = ?3, price_cents = ?4, released_at = NULL
         WHERE id = ?1",
        &[
            ip_id.into(),
            instance_id.into(),
            extra.is_some().into(),
            extra.unwrap_or(0).into(),
        ],
    )?;
    Ok(())
}

/// Gives a new instance exactly these, the first of each family as its own.
pub(super) fn give(tx: &Tx<'_>, cluster_id: i64, instance_id: &str, ids: &[i64]) -> AppResult<()> {
    if ids.is_empty() {
        return Err(AppError::bad_request("至少选一个 IP 地址"));
    }
    let (mut ips, mut families) = (Vec::new(), Vec::new());
    for &id in ids {
        let ip: Option<Ip> = tx.one("WHERE id = ?1", &[id.into()])?;
        let ip = ip.ok_or_else(|| AppError::not_found("地址不存在"))?;
        let pool = require_pool(tx, ip.pool_id)?;
        if pool.cluster_id != cluster_id {
            return Err(AppError::bad_request("IP 池不属于这个集群"));
        }
        check_wire(tx, &pool, &ips)?;
        let extra = families.contains(&pool.family).then_some(0);
        families.push(pool.family);
        choose(tx, &pool, Some(id), instance_id, extra)?;
        ips.push(ip);
    }
    Ok(())
}

pub(super) fn release_all(tx: &Tx<'_>, instance_id: &str) -> AppResult<()> {
    release(tx, "instance_id = ?1", instance_id.into())
}

fn release(tx: &Tx<'_>, which: &str, param: SqlValue) -> AppResult<()> {
    tx.run(
        &format!(
            "UPDATE idc.ips SET instance_id = NULL, extra = 0, price_cents = 0, released_at = ?2
             WHERE {which}"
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
    extra: Option<i64>,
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
    caller: Caller<'_>,
    id: &str,
    f: impl FnOnce(&Tx<'_>, &Instance, Vec<Ip>) -> AppResult<()>,
) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = caller.instance(tx, id)?;
        if instance.status != Status::Active {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        f(tx, &instance, addresses_of(tx, id)?)?;
        touch(tx, id)?;
        Ok(instance.user_id)
    })?;
    jobs::reconcile(state, id)?;
    state.idc.changed(Some(owner));
    Ok(())
}

/// The machine is to follow at once, also if something failed before.
fn touch(tx: &Tx<'_>, id: &str) -> AppResult<()> {
    tx.run(
        "UPDATE idc.instances SET retry_at = NULL, updated_at = ?2 WHERE id = ?1",
        &[id.into(), now().into()],
    )?;
    Ok(())
}

fn held(ips: &[Ip], ip_id: i64) -> AppResult<&Ip> {
    ips.iter()
        .find(|ip| ip.id == ip_id)
        .ok_or_else(|| AppError::not_found("这台云主机没有这个地址"))
}

pub fn add(state: &AppState, id: &str, req: AddInstanceAddressReq) -> AppResult<()> {
    if !(0..=DEAREST_CENTS).contains(&req.price_cents) {
        return Err(AppError::bad_request("价格超出允许范围"));
    }
    change(state, Caller::Admin(""), id, |tx, instance, ips| {
        let pool = require_pool(tx, req.pool_id)?;
        if pool.cluster_id != instance.cluster_id {
            return Err(AppError::bad_request("IP 池不属于这个集群"));
        }
        check_wire(tx, &pool, &ips)?;
        choose(tx, &pool, req.address_id, id, Some(req.price_cents))
    })
}

/// An instance has one card for the addresses it is given, and that takes only so many.
fn check_wire(tx: &Tx<'_>, pool: &Pool, ips: &[Ip]) -> AppResult<()> {
    if ips.len() > MOST_EXTRA {
        return Err(AppError::conflict(format!(
            "一台云主机最多附加 {MOST_EXTRA} 个地址"
        )));
    }
    for ip in ips {
        let has = require_pool(tx, ip.pool_id)?;
        if (&has.bridge, has.vlan) != (&pool.bridge, pool.vlan) {
            return Err(AppError::bad_request("IP 池的网桥与 VLAN 要和现有地址一样"));
        }
    }
    Ok(())
}

pub fn replace(state: &AppState, id: &str, ip_id: i64, picked: Option<i64>) -> AppResult<()> {
    change(state, Caller::Admin(""), id, |tx, _, ips| {
        exchange(tx, held(&ips, ip_id)?, id, picked)
    })
}

fn exchange(tx: &Tx<'_>, old: &Ip, id: &str, picked: Option<i64>) -> AppResult<()> {
    let pool = require_pool(tx, old.pool_id)?;
    choose(tx, &pool, picked, id, old.extra.then_some(old.price_cents))?;
    release(tx, "id = ?1", old.id.into())
}

/// Takes a further address away. What was paid for it is not given back.
pub fn drop_one(state: &AppState, caller: Caller<'_>, id: &str, ip_id: i64) -> AppResult<()> {
    change(state, caller, id, |tx, instance, ips| {
        caller.refuse_if_held(instance)?;
        if !held(&ips, ip_id)?.extra {
            return Err(AppError::conflict("主地址只能更换，不能移除"));
        }
        if matches!(caller, Caller::Owner(..)) {
            orders::refuse_others(tx, id, orders::PRICED)?;
        }
        release(tx, "id = ?1", ip_id.into())
    })
}

// ---- What customers do themselves ----

const DEAREST_CENTS: i64 = 10_000_000_000;

pub(super) fn checked_offer(offer: Option<AddressOffer>) -> AppResult<Option<AddressOffer>> {
    let Some(offer) = offer else {
        return Ok(None);
    };
    if offer.price_cents.is_none() && offer.replace_cents.is_none() {
        return Ok(None);
    }
    let fine = offer
        .price_cents
        .is_none_or(|c| (0..=DEAREST_CENTS).contains(&c))
        && offer
            .replace_cents
            .is_none_or(|c| (0..=DEAREST_CENTS).contains(&c))
        && (1..=MOST_EXTRA as i64).contains(&offer.max);
    if !fine {
        return Err(AppError::bad_request(format!(
            "IP 的价格不正确，或每台的数量不在 1~{MOST_EXTRA} 之间"
        )));
    }
    Ok(Some(offer))
}

/// What the owner can do now. `pool` is the one for IPv4 of the product.
pub(super) fn offer_for(product: Option<&Product>, pool: Option<&Pool>) -> Option<AddressOffer> {
    let own = pool.is_some_and(|p| p.nat.is_none());
    product?.addresses.clone().filter(|_| own)
}

/// Where the addresses of an instance come from, and the terms.
fn terms(tx: &Tx<'_>, instance: &Instance) -> AppResult<(Pool, AddressOffer)> {
    let product = require_product(tx, instance.product_id)?;
    let pool = product.ipv4_pool_id.map(|id| require_pool(tx, id));
    let pool = pool.transpose()?;
    let offer = offer_for(Some(&product), pool.as_ref());
    pool.zip(offer)
        .ok_or_else(|| AppError::conflict("这台云主机不能自己加购或更换 IP"))
}

struct Purchase {
    instance: Instance,
    end: i64,
    address: AddressOrder,
}

impl Purchase {
    fn after(&self) -> Instance {
        with_address(&self.instance, &self.address)
    }

    fn amount(&self) -> i64 {
        orders::cost(&self.instance, &self.after(), self.end)
    }
}

/// The instance as it is once it has this address.
fn with_address(instance: &Instance, bought: &AddressOrder) -> Instance {
    Instance {
        addresses_cents: instance.addresses_cents + bought.price_cents,
        ..instance.clone()
    }
}

fn purchase(tx: &Tx<'_>, user: &UserEntity, id: &str) -> AppResult<Purchase> {
    let (instance, end) = orders::upgradable(tx, user, id)?;
    let (pool, offer) = terms(tx, &instance)?;
    let Some(price_cents) = offer.price_cents else {
        return Err(AppError::conflict("这台云主机不能加购 IP"));
    };
    let ips = addresses_of(tx, id)?;
    if ips.iter().filter(|ip| ip.extra).count() as i64 >= offer.max {
        return Err(AppError::conflict(format!("最多加购 {} 个 IP", offer.max)));
    }
    check_wire(tx, &pool, &ips)?;
    if count_free(tx, pool.id)? == 0 {
        return Err(AppError::conflict("暂时没有空闲的 IP 地址"));
    }
    Ok(Purchase {
        instance,
        end,
        address: AddressOrder {
            pool_id: pool.id,
            price_cents,
        },
    })
}

pub fn quote(state: &AppState, user: &UserEntity, id: &str) -> AppResult<AddOnQuoteView> {
    state.idc.tx(|tx| {
        let p = purchase(tx, user, id)?;
        Ok(AddOnQuoteView {
            amount_cents: p.amount(),
            price_cents: p.address.price_cents,
            monthly_cents: p.after().monthly(),
        })
    })
}

pub async fn buy(
    state: &AppState,
    user: &UserEntity,
    id: &str,
    req: BuyAddressReq,
) -> AppResult<OrderView> {
    let make = |tx: &Tx<'_>| {
        let p = purchase(tx, user, id)?;
        orders::refuse_others(tx, id, orders::PRICED)?;
        Ok(NewOrder {
            kind: "address",
            product_id: p.instance.product_id,
            instance_id: Some(id),
            title: format!("加购 IP {}", p.instance.name),
            months: 0,
            amount_cents: p.amount(),
            config: OrderConfig {
                basis: Some(Basis {
                    price_cents: p.instance.monthly(),
                    expires_at: p.end,
                }),
                hourly_cents: p.instance.hourly_cents,
                address: Some(p.address),
                ..OrderConfig::default()
            },
            currency: p.instance.currency,
            offer: None,
        })
    };
    orders::place(state, user, &req.payment_provider, None, make).await
}

/// Gives an instance the address that was paid for.
pub(super) fn hand_over(tx: &Tx<'_>, order: &Order) -> AppResult<orders::Done> {
    let (Some(instance), Some(basis), Some(bought)) = (
        ready(tx, order)?,
        order.config.basis,
        order.config.address.as_ref(),
    ) else {
        return Ok(Err("云主机已删除或正在重装"));
    };
    if instance.monthly() != basis.price_cents {
        return Ok(Err("云主机的配置已经变过"));
    }
    let pool: Option<Pool> = tx.one("WHERE id = ?1", &[bought.pool_id.into()])?;
    let Some(pool) = pool else {
        return Ok(Err("IP 池已删除"));
    };
    if !take(tx, &pool, &instance.id, Some(bought.price_cents))? {
        return Ok(Err("没有空闲的 IP 地址"));
    }
    let after = with_address(&instance, bought);
    orders::set_end(tx, order, &basis, &instance, &after)?;
    touch(tx, &instance.id)?;
    Ok(Ok(instance.id))
}

fn ready(tx: &Tx<'_>, order: &Order) -> AppResult<Option<Instance>> {
    let id = order.instance_id.as_deref().unwrap_or_default();
    tx.one("WHERE i.id = ?1 AND i.status = 'active'", &[id.into()])
}

/// Another address for an owner whose own does not work for them.
pub async fn buy_other(
    state: &AppState,
    user: &UserEntity,
    id: &str,
    ip_id: i64,
    req: BuyAddressReq,
) -> AppResult<OrderView> {
    let make = |tx: &Tx<'_>| {
        let instance = Caller::Owner(user.id, &user.username).instance(tx, id)?;
        if instance.status != Status::Active {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        if instance.held || instance.suspended || instance.expired(now()) {
            return Err(AppError::conflict("云主机已停用"));
        }
        let (pool, offer) = terms(tx, &instance)?;
        let Some(cents) = offer.replace_cents else {
            return Err(AppError::conflict("这台云主机不能自己更换 IP"));
        };
        let ips = addresses_of(tx, id)?;
        let old = held(&ips, ip_id)?;
        if old.pool_id != pool.id {
            return Err(AppError::conflict("这个地址不能自己更换"));
        }
        let changed = instance.address_changed_at.unwrap_or(0);
        if changed + CHANGE_EVERY_SECS > now() {
            return Err(AppError::conflict("每台云主机一天只能更换一次 IP"));
        }
        if count_free(tx, pool.id)? == 0 {
            return Err(AppError::conflict("暂时没有空闲的 IP 地址"));
        }
        orders::refuse_others(tx, id, &["replace_address"])?;
        Ok(NewOrder {
            kind: "replace_address",
            product_id: instance.product_id,
            instance_id: Some(id),
            title: format!("更换 IP {} · {}", instance.name, old.address),
            months: 0,
            amount_cents: cents,
            currency: instance.currency,
            config: OrderConfig {
                replace: Some(ip_id),
                ..OrderConfig::default()
            },
            offer: None,
        })
    };
    orders::place(state, user, &req.payment_provider, None, make).await
}

pub(super) fn hand_over_other(tx: &Tx<'_>, order: &Order) -> AppResult<orders::Done> {
    let (Some(instance), Some(ip_id)) = (ready(tx, order)?, order.config.replace) else {
        return Ok(Err("云主机已删除或正在重装"));
    };
    let ips = addresses_of(tx, &instance.id)?;
    let Ok(old) = held(&ips, ip_id) else {
        return Ok(Err("云主机已经没有这个地址"));
    };
    if count_free(tx, old.pool_id)? == 0 {
        return Ok(Err("没有空闲的 IP 地址"));
    }
    exchange(tx, old, &instance.id, None)?;
    tx.run(
        "UPDATE idc.instances SET address_changed_at = ?2 WHERE id = ?1",
        &[instance.id.as_str().into(), now().into()],
    )?;
    touch(tx, &instance.id)?;
    Ok(Ok(instance.id))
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
            price_cents: 0,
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
