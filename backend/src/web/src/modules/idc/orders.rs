//! Buying, renewing and upgrading instances. Payment goes through the same channels as for
//! subscription plans.

use super::catalog::is_available;
use super::contracts::*;
use super::entities::*;
use super::instances::{Caller, NewInstance, checked_keys, insert, instance_name, usable_image};
use super::{Idc, addresses, disks, hourly, jobs, meters, now, provision};
use crate::AppState;
use crate::modules::balance::{self, ledger};
use crate::modules::gifts::contracts::{QuoteView, Shop};
use crate::modules::gifts::discount::{self, Item};
use crate::modules::gifts::{Choice, is_discount_lost};
use crate::modules::payments::features::{
    FREE_CHANNEL, ResolvedChannel, resolve_channel, start_checkout,
};
use crate::modules::payments::gateway::Invoice;
use crate::modules::subscriptions::terms::{self, PlanBilling};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_order_no;
use crate::shared::tx::{Tx, json};
use thorn_data::entities::UserEntity;

/// Order numbers begin with this, so a payment finds its way here.
const PREFIX: &str = "IDC";
const MAX_PENDING_PER_USER: i64 = 5;
/// Orders that depend on what a machine costs a month, or change that.
pub(super) const PRICED: &[&str] = &["renew", "upgrade", "disk", "address"];
/// What a monthly price is for when time is charged by the second.
const MONTH: i64 = 30 * 86_400;

pub(super) struct NewOrder<'a> {
    pub kind: &'a str,
    pub product_id: i64,
    pub instance_id: Option<&'a str>,
    pub title: String,
    pub months: i64,
    pub amount_cents: i64,
    pub currency: String,
    pub config: OrderConfig,
    /// What the amount comes from, where discounts are taken.
    pub offer: Option<Offer>,
}

/// A monthly price and its rules.
#[derive(Clone)]
pub(super) struct Offer {
    product_id: i64,
    price_cents: i64,
    billing: PlanBilling,
}

impl Offer {
    fn item(&self) -> Item<'_> {
        Item {
            shop: Shop::Servers,
            id: self.product_id,
            price_cents: self.price_cents,
            billing: &self.billing,
        }
    }

    fn amount(&self, months: i64) -> i64 {
        self.billing.price(self.price_cents, months)
    }
}

impl Idc {
    pub fn orders(&self, owner: Option<i64>) -> AppResult<Vec<OrderView>> {
        self.tx(|tx| {
            let list: Vec<Order> = match owner {
                Some(id) => tx.list("WHERE o.user_id = ?1 ORDER BY o.id DESC", &[id.into()])?,
                None => tx.list("ORDER BY o.id DESC", &[])?,
            };
            Ok(list.into_iter().map(view).collect())
        })
    }

    /// Cancels an order that is not paid; `owner` may only cancel their own.
    pub fn cancel_order(&self, order_no: &str, owner: Option<i64>) -> AppResult<OrderView> {
        let order = self.tx(|tx| {
            let order = require(tx, order_no)?;
            if owner.is_some_and(|id| id != order.user_id) {
                return Err(AppError::not_found("订单不存在"));
            }
            if order.status != "pending" {
                return Err(AppError::conflict("订单不是待支付状态"));
            }
            cancel(tx, order_no)?;
            require(tx, order_no)
        })?;
        self.changed(Some(order.user_id));
        Ok(view(order))
    }
}

fn view(o: Order) -> OrderView {
    OrderView {
        id: o.id,
        order_no: o.order_no,
        user_id: o.user_id,
        username: o.username,
        kind: o.kind,
        instance_id: o.instance_id,
        title: o.title,
        months: o.months,
        amount_cents: o.amount_cents,
        currency: o.currency,
        payment_provider: o.provider,
        provider_trade_no: o.provider_trade_no,
        status: o.status,
        checkout_url: o.checkout_url,
        payment_instructions: o.instructions,
        created_at: o.created_at,
        paid_at: o.paid_at,
        coupon_code: o.coupon_code,
        discount_cents: o.discount_cents,
        problem: o.problem,
        refunded_at: o.refunded_at,
        refunded_to_balance: o.refunded_to_balance,
    }
}

fn require(tx: &Tx<'_>, order_no: &str) -> AppResult<Order> {
    tx.one("WHERE o.order_no = ?1", &[order_no.into()])?
        .ok_or_else(|| AppError::not_found("订单不存在"))
}

fn cancel(tx: &Tx<'_>, order_no: &str) -> AppResult<()> {
    tx.run(
        "UPDATE idc.orders SET status = 'cancelled', updated_at = ?2
         WHERE order_no = ?1 AND status = 'pending'",
        &[order_no.into(), now().into()],
    )?;
    Ok(())
}

/// Cancels those that nobody paid since `before`. A payment that comes later still counts.
pub(super) fn cancel_old(tx: &Tx<'_>, before: i64) -> AppResult<()> {
    tx.run(
        "UPDATE idc.orders SET status = 'cancelled', updated_at = ?2
         WHERE status = 'pending' AND created_at <= ?1",
        &[before.into(), now().into()],
    )?;
    Ok(())
}

/// The order with this number, if it is one for an instance.
pub fn find(state: &AppState, order_no: &str) -> AppResult<Option<Order>> {
    if !order_no.starts_with(PREFIX) {
        return Ok(None);
    }
    state
        .idc
        .tx(|tx| tx.one("WHERE o.order_no = ?1", &[order_no.into()]))
}

fn title(name: &str, months: i64) -> String {
    format!("{name} · {months} 个月")
}

/// The product and what it costs, if it is on sale.
fn offer_of(tx: &Tx<'_>, product_id: i64) -> AppResult<(Product, Offer)> {
    let product = require_product(tx, product_id)?;
    if !product.enabled {
        return Err(AppError::bad_request("该产品当前不可购买"));
    }
    let offer = Offer {
        product_id,
        price_cents: product.price_cents,
        billing: product.billing.clone(),
    };
    Ok((product, offer))
}

/// An instance of this user that can be renewed, and until when it runs.
fn renewable(tx: &Tx<'_>, user: &UserEntity, id: &str) -> AppResult<(Instance, i64, Offer)> {
    let instance = Caller::Owner(user.id, &user.username).instance(tx, id)?;
    if instance.status == Status::Deleting {
        return Err(AppError::conflict("云主机正在删除"));
    }
    let Some(end) = instance.expires_at else {
        return Err(AppError::conflict("这台云主机永久有效，不需要续费"));
    };
    let offer = Offer {
        product_id: instance.product_id,
        price_cents: instance.monthly(),
        billing: instance.billing.clone(),
    };
    Ok((instance, end, offer))
}

pub async fn buy(state: &AppState, user: &UserEntity, req: BuyReq) -> AppResult<OrderView> {
    let config = OrderConfig {
        image_id: req.image_id,
        name: instance_name(&req.name)?,
        ssh_keys: checked_keys(&req.ssh_keys)?,
        ..OrderConfig::default()
    };
    let make = |tx: &Tx<'_>| {
        let (product, offer) = offer_of(tx, req.product_id)?;
        let image = usable_image(tx, req.image_id, &product.size, &product, false)?;
        if !is_available(tx, &product, &image)? {
            return Err(AppError::conflict("该产品已售罄"));
        }
        if req.hourly {
            let Some(hour) = product.hourly_cents else {
                return Err(AppError::bad_request("该产品不能按小时购买"));
            };
            let hours = hourly::HOURS_AHEAD;
            return Ok(NewOrder {
                kind: "new",
                product_id: product.id,
                instance_id: None,
                title: format!("{} · 按小时（预付 {hours} 小时）", product.name),
                months: 0,
                amount_cents: hours * hour,
                currency: product.currency,
                config: OrderConfig {
                    hourly_cents: Some(hour),
                    ..config.clone()
                },
                offer: None,
            });
        }
        let months = offer.billing.check_months(Some(req.months))?;
        Ok(NewOrder {
            kind: "new",
            product_id: product.id,
            instance_id: None,
            title: title(&product.name, months),
            months,
            amount_cents: offer.amount(months),
            currency: product.currency,
            config: config.clone(),
            offer: Some(offer),
        })
    };
    if req.hourly {
        return place(state, user, balance::CHANNEL, None, make).await;
    }
    let choice = Choice::of(req.coupon_code.as_deref(), req.card_id);
    place(state, user, &req.payment_provider, choice, make).await
}

pub async fn renew(
    state: &AppState,
    user: &UserEntity,
    instance_id: &str,
    req: RenewReq,
) -> AppResult<OrderView> {
    let make = |tx: &Tx<'_>| {
        let (instance, end, offer) = renewable(tx, user, instance_id)?;
        refuse_others(tx, instance_id, &["upgrade", "disk", "address"])?;
        let months = offer.billing.check_months(Some(req.months))?;
        let price_cents = instance.monthly();
        Ok(NewOrder {
            kind: "renew",
            product_id: instance.product_id,
            instance_id: Some(instance_id),
            title: format!("续费 {}", title(&instance.name, months)),
            months,
            amount_cents: offer.amount(months),
            currency: instance.currency,
            config: OrderConfig {
                basis: Some(Basis {
                    price_cents,
                    expires_at: end,
                }),
                ..OrderConfig::default()
            },
            offer: Some(offer),
        })
    };
    let choice = Choice::of(req.coupon_code.as_deref(), req.card_id);
    place(state, user, &req.payment_provider, choice, make).await
}

/// Pays the next term from the balance. `Ok(Err(cents))` if it costs more than there is.
pub(super) async fn renew_from_balance(
    state: &AppState,
    user: &UserEntity,
    instance: &Instance,
) -> AppResult<Result<(), i64>> {
    let months = instance.billing.month_options.iter().min().copied();
    let months = months.unwrap_or(1);
    let cost = instance.billing.price(instance.monthly(), months);
    let held = state
        .idc
        .tx(|tx| ledger::held(tx, user.id, &instance.currency))?;
    if held < cost {
        return Ok(Err(cost));
    }
    let req = RenewReq {
        months,
        payment_provider: balance::CHANNEL.into(),
        coupon_code: None,
        card_id: None,
    };
    renew(state, user, &instance.id, req).await?;
    Ok(Ok(()))
}

pub fn quote(state: &AppState, user: &UserEntity, req: QuoteReq) -> AppResult<QuoteView> {
    let offer = state
        .idc
        .tx(|tx| match (&req.instance_id, req.product_id) {
            (Some(id), _) => renewable(tx, user, id).map(|(_, _, offer)| offer),
            (None, Some(id)) => offer_of(tx, id).map(|(_, offer)| offer),
            (None, None) => Err(AppError::bad_request("缺少产品或云主机")),
        })?;
    let months = offer.billing.check_months(Some(req.months))?;
    let choice = Choice::of(req.code.as_deref(), req.card_id);
    discount::quote_item(state, user.id, &offer.item(), months, choice)
}

// ---- Upgrades ----

/// What an instance can become, the cheapest first.
pub fn upgrades(state: &AppState, user: &UserEntity, id: &str) -> AppResult<Vec<UpgradeView>> {
    state.idc.tx(|tx| {
        let (instance, end) = upgradable(tx, user, id)?;
        let mut list = Vec::new();
        for product in tx.list::<Product>(
            "WHERE cluster_id = ?1 AND enabled = 1 ORDER BY price_cents, sort_order, id",
            &[instance.cluster_id.into()],
        )? {
            if obstacle(tx, &instance, &product)?.is_none() {
                list.push(UpgradeView {
                    amount_cents: cost(&instance, &upgraded(&instance, &product), end),
                    hourly_cents: instance.hourly_cents.and(product.hourly_cents),
                    product_id: product.id,
                    name: product.name,
                    size: product.size,
                    price_cents: product.price_cents,
                });
            }
        }
        Ok(list)
    })
}

pub async fn upgrade(
    state: &AppState,
    user: &UserEntity,
    instance_id: &str,
    req: UpgradeReq,
) -> AppResult<OrderView> {
    let make = |tx: &Tx<'_>| {
        let (instance, end) = upgradable(tx, user, instance_id)?;
        refuse_others(tx, instance_id, PRICED)?;
        let (product, _) = offer_of(tx, req.product_id)?;
        if let Some(why) = obstacle(tx, &instance, &product)? {
            return Err(AppError::conflict(why));
        }
        Ok(NewOrder {
            kind: "upgrade",
            product_id: product.id,
            instance_id: Some(instance_id),
            title: format!("升级 {} · {}", instance.name, product.name),
            months: 0,
            amount_cents: cost(&instance, &upgraded(&instance, &product), end),
            currency: product.currency,
            config: OrderConfig {
                hourly_cents: instance.hourly_cents,
                basis: Some(Basis {
                    price_cents: instance.monthly(),
                    expires_at: end,
                }),
                ..OrderConfig::default()
            },
            offer: None,
        })
    };
    place(state, user, &req.payment_provider, None, make).await
}

// ---- Traffic ----

/// More traffic for an instance until its month is over.
pub async fn buy_traffic(
    state: &AppState,
    user: &UserEntity,
    instance_id: &str,
    req: BuyTrafficReq,
) -> AppResult<OrderView> {
    let make = |tx: &Tx<'_>| {
        let instance = Caller::Owner(user.id, &user.username).instance(tx, instance_id)?;
        if instance.status != Status::Active {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        if instance.size.traffic_gb.is_none() {
            return Err(AppError::conflict("这台云主机不限流量"));
        }
        let product = require_product(tx, instance.product_id)?;
        let pack = product.packs.iter().find(|p| p.gb == req.gb);
        let pack = pack.ok_or_else(|| AppError::bad_request("没有这个流量包，请刷新后重选"))?;
        Ok(NewOrder {
            kind: "traffic",
            product_id: product.id,
            instance_id: Some(instance_id),
            title: format!("流量 {} · {} GB", instance.name, pack.gb),
            months: 0,
            amount_cents: pack.price_cents,
            currency: product.currency,
            config: OrderConfig {
                gb: pack.gb,
                ..OrderConfig::default()
            },
            offer: None,
        })
    };
    place(state, user, &req.payment_provider, None, make).await
}

/// An instance of this user that can be upgraded, and until when it runs.
pub(super) fn upgradable(tx: &Tx<'_>, user: &UserEntity, id: &str) -> AppResult<(Instance, i64)> {
    let (instance, end, _) = renewable(tx, user, id)?;
    if instance.status != Status::Active {
        return Err(AppError::conflict("云主机还没有就绪"));
    }
    if instance.held || instance.suspended || instance.expired(now()) {
        return Err(AppError::conflict("云主机已停用"));
    }
    Ok((instance, end))
}

/// What an instance costs as this product.
fn upgraded(instance: &Instance, product: &Product) -> Instance {
    Instance {
        price_cents: product.price_cents,
        hourly_cents: instance.hourly_cents.and(product.hourly_cents),
        ..instance.clone()
    }
}

/// What it costs to make `before` into `after` for the time that is paid already.
pub(super) fn cost(before: &Instance, after: &Instance, end: i64) -> i64 {
    match (before.hour(), after.hour()) {
        (Some(old), Some(new)) => {
            let hours = ((end - now()).max(0) + hourly::HOUR - 1) / hourly::HOUR;
            (new - old).max(0).saturating_mul(hours)
        }
        _ => difference(before.monthly(), after.monthly(), end),
    }
}

/// Why an instance cannot become this product where it is, if so.
fn obstacle(
    tx: &Tx<'_>,
    instance: &Instance,
    product: &Product,
) -> AppResult<Option<&'static str>> {
    let now_is = require_product(tx, instance.product_id)?;
    let (has, gets) = (&instance.size, &product.size);
    let same_place = product.id != now_is.id
        && product.cluster_id == instance.cluster_id
        && product.currency == instance.currency
        && product.container == instance.container
        && product.storage == now_is.storage
        && product.ipv4_pool_id == now_is.ipv4_pool_id
        && product.ipv6_pool_id == now_is.ipv6_pool_id;
    let bigger = gets.cores >= has.cores
        && gets.memory_mb >= has.memory_mb
        && gets.disk_gb >= has.disk_gb
        && product.price_cents > instance.price_cents;
    let hourly = match (instance.hourly_cents, product.hourly_cents) {
        (Some(old), Some(new)) => new >= old,
        (by_the_hour, _) => by_the_hour.is_none(),
    };
    if !same_place || !bigger || !hourly {
        return Ok(Some("这台云主机不能升级到该产品"));
    }
    if super::catalog::places_left(tx, product)?.is_some_and(|left| left <= 0) {
        return Ok(Some("该产品已售罄"));
    }
    if !provision::has_room(tx, instance, product)? {
        return Ok(Some("所在节点的资源不够，暂时不能升级"));
    }
    Ok(None)
}

/// What the time until `end` costs more at the new price, rounded up.
fn difference(old_cents: i64, new_cents: i64, end: i64) -> i64 {
    let left = i128::from((end - now()).max(0));
    let more = i128::from((new_cents - old_cents).max(0));
    let cents = (left * more + i128::from(MONTH) - 1) / i128::from(MONTH);
    cents.try_into().unwrap_or(i64::MAX)
}

/// The amounts of renewals, upgrades and data disks depend on each other, so one waits for the
/// other.
pub(super) fn refuse_others(tx: &Tx<'_>, instance_id: &str, kinds: &[&str]) -> AppResult<()> {
    let open: Vec<Order> = tx.list(
        "WHERE o.instance_id = ?1 AND o.status = 'pending'",
        &[instance_id.into()],
    )?;
    let Some(order) = open.iter().find(|o| kinds.contains(&o.kind.as_str())) else {
        return Ok(());
    };
    let what = match order.kind.as_str() {
        "renew" => "续费",
        "upgrade" => "升级",
        "address" => "加购地址",
        "replace_address" => "更换地址",
        _ => "数据盘",
    };
    Err(AppError::conflict(format!(
        "这台云主机有待支付的{what}订单，请先支付或取消"
    )))
}

/// Writes an order down and asks the payment platform for a place to pay it. One that costs
/// nothing is settled at once.
pub(super) async fn place<'a>(
    state: &AppState,
    user: &UserEntity,
    provider: &str,
    choice: Option<Choice<'_>>,
    make: impl Fn(&Tx<'_>) -> AppResult<NewOrder<'a>>,
) -> AppResult<OrderView> {
    let idc = &state.idc;
    // The channel depends on the currency, and looking it up reads the same database.
    let draft = idc.tx(&make)?;
    let gift = match &draft.offer {
        Some(offer) => discount::apply(state, user.id, &offer.item(), draft.months, choice)?,
        None => None,
    };
    let discount = gift.as_ref().map_or(0, |g| g.off_cents);
    let chosen = provider.trim().to_ascii_lowercase();
    let costs = draft.amount_cents > discount;
    let from_balance = costs && chosen == balance::CHANNEL;
    let channel: Option<ResolvedChannel> = if costs && !from_balance {
        Some(resolve_channel(state, &chosen, &draft.currency)?)
    } else {
        None
    };
    let code = match &channel {
        Some(c) => c.channel.code.as_str(),
        None if from_balance => balance::CHANNEL,
        None => FREE_CHANNEL,
    };
    let order_no = format!("{PREFIX}{}", generate_order_no());
    let (order, settled) = idc.tx(|tx| {
        // Asked again: someone else may have taken the last one meanwhile.
        let new = make(tx)?;
        // The price of an upgrade falls by the second; anything else means a new price.
        if new.offer.is_some() && new.amount_cents != draft.amount_cents {
            return Err(AppError::conflict("价格已变化，请刷新后重试"));
        }
        let pending = tx.count(
            "SELECT COUNT(*) FROM idc.orders WHERE user_id = ?1 AND status = 'pending'",
            &[user.id.into()],
        )?;
        if channel.is_some() && pending >= MAX_PENDING_PER_USER {
            return Err(AppError::too_many_requests(
                "待支付订单过多，请先支付或取消已有订单",
            ));
        }
        if let Some(gift) = &gift
            && let Some(why) = gift.limits.refusal(tx, user.id)?
        {
            return Err(AppError::conflict(why));
        }
        tx.insert(
            "INSERT INTO idc.orders (order_no, user_id, username, kind, product_id, instance_id,
                 title, months, amount_cents, currency, provider, status, config_json,
                 created_at, updated_at, coupon_id, coupon_code, discount_cents, gift_card_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'pending', ?12, ?13, ?13,
                 ?14, ?15, ?16, ?17)",
            &[
                order_no.as_str().into(),
                user.id.into(),
                user.username.as_str().into(),
                new.kind.into(),
                new.product_id.into(),
                new.instance_id.map(str::to_string).into(),
                new.title.into(),
                new.months.into(),
                (new.amount_cents - discount).into(),
                new.currency.into(),
                code.into(),
                json(&new.config),
                now().into(),
                gift.as_ref().map(|g| g.limits.batch_id).into(),
                gift.as_ref().map(|g| g.label.clone()).into(),
                discount.into(),
                gift.as_ref().and_then(|g| g.limits.card_id).into(),
            ],
        )?;
        let order = require(tx, &order_no)?;
        if channel.is_some() {
            return Ok((order, None));
        }
        // Paid and carried out with it, or there never was an order.
        if from_balance {
            let (cents, currency) = (order.amount_cents, &order.currency);
            if !ledger::pay(tx, user.id, currency, cents, &order_no, &order.title)? {
                return Err(AppError::conflict("余额不足，请先充值"));
            }
        }
        let settled = settle_in(tx, &order, None, true)?;
        if let Err(why) = &settled {
            return Err(AppError::conflict(why.to_string()));
        }
        Ok((require(tx, &order_no)?, Some(settled)))
    })?;

    let Some(channel) = &channel else {
        if let Some(done) = settled {
            follow_up(state, &order, done);
        }
        return Ok(view(order));
    };
    let invoice = Invoice {
        order_no: order_no.clone(),
        title: order.title,
        amount_cents: order.amount_cents,
        currency: order.currency,
    };
    let checkout = match start_checkout(state, channel, &invoice).await {
        Ok(checkout) => checkout,
        Err(e) => {
            let _ = idc.tx(|tx| cancel(tx, &order_no));
            return Err(e);
        }
    };
    let order = idc.tx(|tx| {
        tx.run(
            "UPDATE idc.orders SET checkout_url = ?2, instructions = ?3,
                 provider_trade_no = COALESCE(provider_trade_no, ?4), updated_at = ?5
             WHERE order_no = ?1",
            &[
                order_no.as_str().into(),
                checkout.checkout_url.into(),
                checkout.instructions.into(),
                checkout.provider_trade_no.into(),
                now().into(),
            ],
        )?;
        require(tx, &order_no)
    })?;
    idc.changed(Some(user.id));
    Ok(view(order))
}

/// Marks an order paid and hands over what was bought. An order cancelled meanwhile counts
/// as well: the money is there. Only if its discount went to another order since does an
/// administrator decide. Saying it again does nothing.
pub fn settle(state: &AppState, order_no: &str, trade_no: Option<&str>) -> AppResult<()> {
    let buyer_exists = match find(state, order_no)? {
        Some(order) => state.iam.get_user(order.user_id)?.is_some(),
        None => return Err(AppError::not_found("订单不存在")),
    };
    let settled = state.idc.tx(|tx| {
        let order = require(tx, order_no)?;
        if matches!(order.status.as_str(), "paid" | "refunded") {
            return Ok(None);
        }
        let done = settle_in(tx, &order, trade_no, buyer_exists)?;
        Ok(Some((order, done)))
    })?;
    if let Some((order, done)) = settled {
        follow_up(state, &order, done);
    }
    Ok(())
}

/// Id of the instance an order was for, or why it could not be carried out.
pub(super) type Done = Result<String, &'static str>;

/// Writes down that an order is paid and hands over what was bought.
fn settle_in(
    tx: &Tx<'_>,
    order: &Order,
    trade_no: Option<&str>,
    buyer_exists: bool,
) -> AppResult<Done> {
    // Before the order counts as a use of the card itself.
    let lost = order.status == "cancelled"
        && is_discount_lost(tx, Shop::Servers, &order.order_no, order.user_id)?;
    tx.run(
        "UPDATE idc.orders SET status = 'paid', paid_at = ?2, updated_at = ?2,
             provider_trade_no = COALESCE(?3, provider_trade_no) WHERE id = ?1",
        &[
            order.id.into(),
            now().into(),
            trade_no.map(str::to_string).into(),
        ],
    )?;
    let done = if !buyer_exists {
        Err("账户已删除")
    } else if lost {
        Err("打折卡已用在别的订单")
    } else {
        hand_over(tx, order)?
    };
    if let Err(why) = done {
        set_problem(tx, order.id, why)?;
    }
    Ok(done)
}

fn set_problem(tx: &Tx<'_>, id: i64, why: &str) -> AppResult<()> {
    tx.run(
        "UPDATE idc.orders SET problem = ?2, updated_at = ?3 WHERE id = ?1",
        &[id.into(), why.into(), now().into()],
    )?;
    Ok(())
}

/// Tells of an order that was paid just now, and gets on with it.
fn follow_up(state: &AppState, order: &Order, done: Done) {
    let who = match done {
        Ok(_) => order.username.clone(),
        Err(why) => {
            tracing::warn!(event = "idc.order_unfulfilled", order = %order.order_no, why, "a paid order could not be carried out");
            format!(
                "{}（{why}，没有开通，请到订单里退款或重新开通）",
                order.username
            )
        }
    };
    state.notify.order_paid(
        &order.order_no,
        &who,
        &order.title,
        order.amount_cents,
        &order.currency,
    );
    go_on(state, order.user_id, done);
}

fn go_on(state: &AppState, user_id: i64, done: Done) {
    if let Ok(instance_id) = done
        && let Err(e) = jobs::reconcile(state, &instance_id)
    {
        // The worker comes back to it within a minute.
        tracing::warn!(instance = %instance_id, error = %e, "could not go on with an instance");
    }
    state.idc.changed(Some(user_id));
}

/// Tries again to carry out an order that was paid.
pub fn retry(state: &AppState, order_no: &str) -> AppResult<OrderView> {
    let (order, done) = state.idc.tx(|tx| {
        let order = require(tx, order_no)?;
        if order.status != "paid" || order.problem.is_empty() {
            return Err(AppError::conflict("只有付了款但没开通的订单才能重新开通"));
        }
        let buyer = tx.count(
            "SELECT COUNT(*) FROM users WHERE id = ?1",
            &[order.user_id.into()],
        )?;
        if buyer == 0 {
            return Err(AppError::conflict("账户已删除，不能重新开通"));
        }
        match hand_over(tx, &order)? {
            Ok(id) => {
                set_problem(tx, order.id, "")?;
                Ok((require(tx, order_no)?, Ok(id)))
            }
            Err(why) => Err(AppError::conflict(format!("还是不能开通：{why}"))),
        }
    })?;
    go_on(state, order.user_id, done);
    Ok(view(order))
}

/// Writes down that the money went back, and credits it if it goes to the balance. What was
/// bought is left as it is.
pub fn refund(
    state: &AppState,
    order_no: &str,
    req: RefundReq,
    actor: &str,
) -> AppResult<OrderView> {
    let order = state.idc.tx(|tx| {
        let order = require(tx, order_no)?;
        if order.status != "paid" {
            return Err(AppError::conflict("只有已支付的订单才能退款"));
        }
        let by_the_hour = order.kind != "renew" && order.config.hourly_cents.is_some();
        if req.to_balance && by_the_hour && order.problem.is_empty() {
            let id = order.instance_id.as_deref().unwrap_or_default();
            let there = tx.count(
                "SELECT COUNT(*) FROM idc.instances WHERE id = ?1 AND status <> 'deleting'",
                &[id.into()],
            )?;
            // What was not used went back with the machine.
            if there == 0 {
                return Err(AppError::conflict(
                    "按小时的云主机删除时已经结算过，要多退请直接调整用户余额",
                ));
            }
        }
        hourly::refunded(tx, &order)?;
        if req.to_balance && order.amount_cents > 0 {
            let buyer = tx.count(
                "SELECT COUNT(*) FROM users WHERE id = ?1",
                &[order.user_id.into()],
            )?;
            if buyer == 0 {
                return Err(AppError::conflict("账户已删除，不能退到余额"));
            }
            ledger::change(
                tx,
                &ledger::Change {
                    user_id: order.user_id,
                    currency: &order.currency,
                    cents: order.amount_cents,
                    kind: ledger::Kind::Refund,
                    order_no: Some(order_no),
                    note: &order.title,
                    actor,
                },
            )?;
        }
        tx.run(
            "UPDATE idc.orders SET status = 'refunded', refunded_at = ?2, updated_at = ?2,
                 refunded_to_balance = ?3 WHERE id = ?1",
            &[order.id.into(), now().into(), req.to_balance.into()],
        )?;
        require(tx, order_no)
    })?;
    state.idc.changed(Some(order.user_id));
    Ok(view(order))
}

/// The instance bought or renewed, or why there is none.
fn hand_over(tx: &Tx<'_>, order: &Order) -> AppResult<Done> {
    let now = now();
    if let Some(id) = order.instance_id.as_deref().filter(|_| order.kind != "new") {
        let instance: Option<Instance> = tx.one("WHERE i.id = ?1", &[id.into()])?;
        // The new owner did not ask for it.
        if instance.is_some_and(|i| i.user_id != order.user_id) {
            return Ok(Err("云主机已过户给别的用户"));
        }
    }
    if order.kind == "renew" {
        let id = order.instance_id.as_deref().unwrap_or_default();
        let instance: Option<Instance> =
            tx.one("WHERE i.id = ?1 AND i.status <> 'deleting'", &[id.into()])?;
        let Some(instance) = instance else {
            return Ok(Err("云主机已删除"));
        };
        // Made permanent since: it cannot get any longer.
        if let Some(end) = instance.expires_at {
            let from = end.max(now);
            let mut until = terms::add_months(from, order.months);
            // Upgraded since: what was paid lasts shorter at the higher price.
            if let Some(basis) = order.config.basis {
                until = from + at_price(until - from, basis.price_cents, instance.monthly());
            }
            // With a term it is not paid by the hour any more, and its owner has not said that
            // the next one is to be paid as well.
            tx.run(
                "UPDATE idc.instances SET expires_at = ?2, retry_at = NULL, updated_at = ?3,
                     warned_at = NULL, free_until = NULL, hourly_cents = NULL,
                     auto_renew = CASE WHEN hourly_cents IS NULL THEN auto_renew ELSE 0 END
                 WHERE id = ?1",
                &[id.into(), until.into(), now.into()],
            )?;
        }
        return Ok(Ok(instance.id));
    }
    match order.kind.as_str() {
        "disk" => return disks::hand_over(tx, order),
        "address" => return addresses::hand_over(tx, order),
        "replace_address" => return addresses::hand_over_other(tx, order),
        _ => {}
    }
    if order.kind == "traffic" {
        let id = order.instance_id.as_deref().unwrap_or_default();
        let changed = tx.run(
            "UPDATE idc.instances SET bonus_gb = bonus_gb + ?2, retry_at = NULL, updated_at = ?3
             WHERE id = ?1 AND status <> 'deleting'",
            &[id.into(), order.config.gb.into(), now.into()],
        )?;
        return Ok(match changed {
            0 => Err("云主机已删除"),
            _ => Ok(id.to_string()),
        });
    }
    let product: Option<Product> = match order.product_id {
        Some(id) => tx.one("WHERE id = ?1", &[id.into()])?,
        None => None,
    };
    if order.kind == "upgrade" {
        return match product {
            Some(product) => hand_over_upgrade(tx, order, &product),
            None => Ok(Err("产品已删除")),
        };
    }
    let image: Option<Image> = tx.one("WHERE id = ?1", &[order.config.image_id.into()])?;
    let (Some(product), Some(image)) = (product, image) else {
        return Ok(Err("产品或镜像已删除"));
    };
    let id = insert(
        tx,
        &NewInstance {
            user_id: order.user_id,
            username: &order.username,
            product: &product,
            image: &image,
            name: &order.config.name,
            ssh_keys: &order.config.ssh_keys,
            expires_at: Some(match order.config.hourly_cents {
                Some(_) => now + hourly::HOURS_AHEAD * hourly::HOUR,
                None => terms::add_months(now, order.months),
            }),
            hourly_cents: order.config.hourly_cents,
        },
    )?;
    tx.run(
        "UPDATE idc.orders SET instance_id = ?2 WHERE id = ?1",
        &[order.id.into(), id.as_str().into()],
    )?;
    if order.config.hourly_cents.is_some() {
        meters::take(tx, order.user_id, product.id, &id)?;
    }
    Ok(Ok(id))
}

fn hand_over_upgrade(tx: &Tx<'_>, order: &Order, product: &Product) -> AppResult<Done> {
    let id = order.instance_id.as_deref().unwrap_or_default();
    let instance: Option<Instance> =
        tx.one("WHERE i.id = ?1 AND i.status = 'active'", &[id.into()])?;
    let (Some(instance), Some(basis)) = (instance, order.config.basis) else {
        return Ok(Err("云主机已删除或正在重装"));
    };
    let (has, gets) = (&instance.size, &product.size);
    if instance.monthly() != basis.price_cents
        || instance.cluster_id != product.cluster_id
        || gets.disk_gb < has.disk_gb
        || (instance.hourly_cents.is_some() && product.hourly_cents.is_none())
    {
        return Ok(Err("云主机的配置已经变过"));
    }
    if !provision::has_room(tx, &instance, product)? {
        return Ok(Err("节点的资源不够"));
    }
    let after = upgraded(&instance, product);
    tx.run(
        "UPDATE idc.instances SET product_id = ?2, cores = ?3, memory_mb = ?4, disk_gb = ?5,
             rate_mbps = ?6, traffic_gb = ?7, snapshot_limit = ?8, price_cents = ?9,
             billing_json = ?10, retry_at = NULL, updated_at = ?11, cpu_percent = ?12,
             disk_iops = ?13, disk_mbps = ?14, backup_limit = ?15, hourly_cents = ?16, ha = ?17
         WHERE id = ?1",
        &[
            id.into(),
            product.id.into(),
            gets.cores.into(),
            gets.memory_mb.into(),
            gets.disk_gb.into(),
            gets.rate_mbps.into(),
            gets.traffic_gb.into(),
            gets.snapshot_limit.into(),
            product.price_cents.into(),
            json(&product.billing),
            now().into(),
            gets.cpu_percent.into(),
            gets.disk_iops.into(),
            gets.disk_mbps.into(),
            gets.backup_limit.into(),
            after.hourly_cents.into(),
            product.ha.into(),
        ],
    )?;
    set_end(tx, order, &basis, &instance, &after)?;
    Ok(Ok(instance.id))
}

/// Writes down until when an instance runs now that an order made it cost more.
pub(super) fn set_end(
    tx: &Tx<'_>,
    order: &Order,
    basis: &Basis,
    before: &Instance,
    after: &Instance,
) -> AppResult<()> {
    if let (Some(old), Some(new)) = (before.hour(), after.hour()) {
        return hourly::spend(tx, order, (before, old), new);
    }
    // Renewed since the order: that time was paid at the old price.
    let until = before.expires_at.map(|end| {
        let extra = (end - basis.expires_at).max(0);
        end - extra + at_price(extra, basis.price_cents, after.monthly())
    });
    tx.run(
        "UPDATE idc.instances SET expires_at = ?2 WHERE id = ?1",
        &[before.id.as_str().into(), until.into()],
    )?;
    Ok(())
}

/// How long `time`, paid at the old price, lasts at the new one if that is higher.
fn at_price(time: i64, old_cents: i64, new_cents: i64) -> i64 {
    if new_cents <= old_cents {
        return time;
    }
    (i128::from(time) * i128::from(old_cents) / i128::from(new_cents)) as i64
}

/// An administrator saw the money arrive, maybe after the order was cancelled.
pub fn confirm(state: &AppState, order_no: &str, req: ConfirmReq) -> AppResult<OrderView> {
    let trade_no = req
        .provider_trade_no
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    settle(state, order_no, trade_no)?;
    state.idc.tx(|tx| require(tx, order_no)).map(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_cost_the_difference_for_the_time_left() {
        let soon = now() + MONTH / 2;
        // A second may pass between the two.
        assert!((1499..=1500).contains(&difference(3000, 6000, soon)));
        assert_eq!(difference(3000, 6000, now() - 5), 0);
        assert_eq!(difference(6000, 3000, soon), 0);
        assert_eq!(difference(0, 1, now() + 60), 1);
        assert_eq!(difference(0, 10_000_000_000, i64::MAX / 2), i64::MAX);
    }

    #[test]
    fn time_paid_at_a_lower_price_gets_shorter() {
        assert_eq!(at_price(100, 3000, 6000), 50);
        assert_eq!(at_price(100, 0, 6000), 0);
        assert_eq!(at_price(100, 6000, 3000), 100);
    }
}
