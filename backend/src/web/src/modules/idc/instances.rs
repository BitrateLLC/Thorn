//! Instances as their owners and administrators see them, and what they can do with them.

use super::capacity::Room;
use super::catalog::fits;
use super::contracts::*;
use super::entities::*;
use super::{
    Idc, addresses, disks, drift, hourly, jobs, maintenance, meters, now, private, provision, rdns,
};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_uuid_v4;
use crate::shared::text::required_text;
use crate::shared::tx::{Tx, json};
use std::collections::HashMap;
use thorn_idc_protocol::{self as protocol, Action, PanelMessage, Proto, Rule, Secret};

const NAME_MAX: usize = 60;
const MOST_KEYS: usize = 10;
const JOBS_SHOWN: i64 = 50;

/// Who asks: an owner may only touch what is theirs, and sees less.
#[derive(Clone, Copy)]
pub enum Caller<'a> {
    Owner(i64, &'a str),
    Admin(&'a str),
}

impl Caller<'_> {
    fn name(&self) -> &str {
        match self {
            Self::Owner(_, name) | Self::Admin(name) => name,
        }
    }

    /// The instance, if the caller may know of it.
    pub(super) fn instance(&self, tx: &Tx<'_>, id: &str) -> AppResult<Instance> {
        let instance = require_instance(tx, id)?;
        match self {
            Self::Owner(user_id, _) if instance.user_id != *user_id => {
                Err(AppError::not_found("云主机不存在"))
            }
            _ => Ok(instance),
        }
    }

    /// Whoever was stopped by an administrator is not to do away with what it was for.
    pub(super) fn refuse_if_held(&self, instance: &Instance) -> AppResult<()> {
        if matches!(self, Self::Owner(..)) && instance.held {
            return Err(AppError::conflict(
                "云主机已被管理员停用，不能删除，请联系客服",
            ));
        }
        Ok(())
    }
}

impl Idc {
    /// All instances, or those of one user.
    pub fn instances(&self, owner: Option<i64>) -> AppResult<Vec<InstanceView>> {
        self.tx(|tx| {
            let list: Vec<Instance> = match owner {
                Some(id) => tx.list(
                    "WHERE i.user_id = ?1 ORDER BY i.created_at DESC, i.id",
                    &[id.into()],
                )?,
                None => tx.list("ORDER BY i.created_at DESC, i.id", &[])?,
            };
            if list.is_empty() {
                return Ok(Vec::new());
            }
            let clusters = by_id(tx.list::<Cluster>("", &[])?, |c| c.id);
            let products = by_id(tx.list::<Product>("", &[])?, |p| p.id);
            let pools = by_id(tx.list::<Pool>("", &[])?, |p| p.id);
            let has_rdns = rdns::is_on(tx)?;
            let mut ips: HashMap<String, Vec<InstanceAddress>> = HashMap::new();
            for ip in tx.list::<Ip>("WHERE instance_id IS NOT NULL ORDER BY extra, id", &[])? {
                let nat = pools.get(&ip.pool_id).and_then(|p| p.nat.as_ref());
                let nat = nat.zip(ip.nat_port).map(|(nat, first)| NatPorts {
                    ip: nat.ip.clone(),
                    first,
                    last: first + nat.ports - 1,
                });
                let address = InstanceAddress {
                    id: ip.id,
                    address: ip.address,
                    extra: ip.extra,
                    price_cents: ip.price_cents,
                    rdns: ip.rdns,
                    nat,
                };
                let owner = ip.instance_id.unwrap_or_default();
                ips.entry(owner).or_default().push(address);
            }
            let latest = tx.list::<JobRow>(
                "WHERE id IN (SELECT MAX(id) FROM idc.jobs GROUP BY instance_id)",
                &[],
            )?;
            let mut latest: HashMap<String, JobRow> = latest
                .into_iter()
                .map(|j| (j.instance_id.clone(), j))
                .collect();
            Ok(list
                .into_iter()
                .map(|i| {
                    let cluster = clusters.get(&i.cluster_id);
                    let admin = owner.is_none().then(|| InstanceInternals {
                        user_id: i.user_id,
                        username: i.username.clone(),
                        cluster_id: i.cluster_id,
                        cluster_name: cluster.map(|c| c.name.clone()).unwrap_or_default(),
                        cluster_online: self.hub.is_online(i.cluster_id),
                        product_id: i.product_id,
                        vmid: i.vmid,
                        node: i.node.clone(),
                        note: i.note.clone(),
                        seen_at: i.seen_at,
                        allow_smtp: i.allow_smtp,
                        abuse: i.abuse.clone(),
                        abuse_exempt: i.abuse_exempt,
                        missing: i.missing(now()),
                        drift: drift::view(&i.drift),
                        checked_at: i.checked_at,
                        can_compare: cluster.is_some_and(|c| c.can(protocol::COMPARE)),
                        ha: i.ha,
                        can_ha: cluster.is_some_and(|c| jobs::can_ha(c, &i)),
                    });
                    let mut can = cluster.map(|c| abilities(c, &i)).unwrap_or_default();
                    if has_rdns {
                        can.push("rdns");
                    }
                    let product = products.get(&i.product_id);
                    let pool = product.and_then(|p| pools.get(&p.ipv4_pool_id?));
                    let addresses = ips.remove(&i.id).unwrap_or_default();
                    InstanceView {
                        monthly_cents: i.monthly(),
                        disk_offer: disks::offer_for(&i, product, cluster),
                        address_offer: addresses::offer_for(product, pool),
                        isos: cluster.map(|c| own_isos(c, &i)).unwrap_or_default(),
                        hourly_cents: i.hour(),
                        slowed: i.is_slowed(),
                        suspended: i.suspended || i.held || i.expired(now()),
                        throttled: i.out_of_traffic(),
                        region: cluster.map(|c| c.region.clone()).unwrap_or_default(),
                        product_name: product.map(|p| p.name.clone()).unwrap_or_default(),
                        packs: product
                            .filter(|_| i.size.traffic_gb.is_some())
                            .map(|p| p.packs.clone())
                            .unwrap_or_default(),
                        ips: addresses.iter().map(|a| a.address.clone()).collect(),
                        addresses,
                        container: i.container,
                        windows: i.windows,
                        can,
                        bonus_gb: i.bonus_gb,
                        backups: i.backups,
                        backup_days: i.backup_days,
                        backup_at: i.backup_at,
                        firewall: i.firewall,
                        rescue: i.rescue,
                        private_ip: i.private_ip,
                        disks: i.disks,
                        filesystems: i.filesystems,
                        auto_renew: i.auto_renew,
                        password: i.password.clone().filter(|_| owner.is_some()),
                        job: latest
                            .remove(&i.id)
                            .map(|j| job_view(j, cluster, owner.is_none())),
                        admin,
                        id: i.id,
                        name: i.name,
                        status: i.status,
                        image_id: i.image_id,
                        image_name: i.image_name,
                        size: i.size,
                        price_cents: i.price_cents,
                        currency: i.currency,
                        billing: i.billing,
                        expires_at: i.expires_at,
                        held: i.held,
                        running: i.running,
                        reboot_required: i.reboot_required,
                        cpu: i.cpu,
                        memory_used: i.memory_used,
                        uptime_secs: i.uptime_secs,
                        traffic_used: i.traffic_used,
                        traffic_reset_at: i.traffic_reset_at,
                        snapshots: i.snapshots,
                        login: i.login,
                        created_at: i.created_at,
                    }
                })
                .collect())
        })
    }

    /// The latest work on an instance, newest first.
    pub fn instance_jobs(&self, id: &str) -> AppResult<Vec<JobView>> {
        self.tx(|tx| {
            let instance = require_instance(tx, id)?;
            let cluster = require_cluster(tx, instance.cluster_id)?;
            let jobs = tx.list::<JobRow>(
                "WHERE instance_id = ?1 ORDER BY id DESC LIMIT ?2",
                &[id.into(), JOBS_SHOWN.into()],
            )?;
            Ok(jobs
                .into_iter()
                .map(|j| job_view(j, Some(&cluster), true))
                .collect())
        })
    }
}

/// What the cluster offers for this instance beyond the usual.
fn abilities(cluster: &Cluster, instance: &Instance) -> Vec<&'static str> {
    let mut can = Vec::new();
    if cluster.can(protocol::FIREWALL) {
        can.push("firewall");
    }
    let backups = cluster.can(protocol::BACKUPS) && cluster.backup_storage.is_some();
    if backups && instance.size.backup_limit > 0 {
        can.push("backups");
    }
    if rescue_iso(cluster, instance).is_some() {
        can.push("rescue");
    }
    if private::is_offered(cluster, instance) {
        can.push("private");
    }
    can
}

/// The disc image this machine can be rescued with.
fn rescue_iso(cluster: &Cluster, instance: &Instance) -> Option<String> {
    let iso = cluster.rescue_iso.clone()?;
    can_start_from(cluster, instance, &iso).then_some(iso)
}

/// The discs its owner may choose from.
fn own_isos(cluster: &Cluster, instance: &Instance) -> Vec<IsoChoice> {
    let mut isos = cluster.isos.clone();
    isos.retain(|iso| can_start_from(cluster, instance, &iso.id));
    isos
}

fn can_start_from(cluster: &Cluster, instance: &Instance, iso: &str) -> bool {
    let Some(node) = &instance.node else {
        return false;
    };
    let mut isos = cluster.inventory.isos.iter();
    let there = isos.any(|f| f.id == iso && (f.shared || f.node == *node));
    there && !instance.container && cluster.can(protocol::RESCUE)
}

fn by_id<T>(list: Vec<T>, id: impl Fn(&T) -> i64) -> HashMap<i64, T> {
    list.into_iter().map(|x| (id(&x), x)).collect()
}

/// Work that can be called off: copying at any time, as nothing is lost by that, and some other
/// things as long as the agent has not begun.
fn can_cancel(cluster: &Cluster, job: &JobRow, admin: bool) -> bool {
    let begun = !matches!(job.step.as_str(), "" | "accepted");
    let fine = match job.kind.as_str() {
        "create_backup" => true,
        "migrate" => admin,
        "create_snapshot" | "rollback_snapshot" | "delete_snapshot" | "restore_backup"
        | "delete_backup" => !begun,
        _ => false,
    };
    job.state == "open" && fine && cluster.can(protocol::TASKS)
}

/// Calls off what is being done to a machine. The agent then says how that went.
pub fn cancel(state: &AppState, caller: Caller<'_>, id: &str) -> AppResult<()> {
    let (cluster_id, uid) = state.idc.tx(|tx| {
        let instance = caller.instance(tx, id)?;
        let job = open_job(tx, id)?.ok_or_else(|| AppError::conflict("没有正在进行的操作"))?;
        let cluster = require_cluster(tx, instance.cluster_id)?;
        if !can_cancel(&cluster, &job, matches!(caller, Caller::Admin(_))) {
            return Err(AppError::conflict("这个操作现在不能取消"));
        }
        Ok((cluster.id, job.uid))
    })?;
    if !state.idc.hub.is_online(cluster_id) {
        return Err(AppError::conflict("机房暂时连不上，请稍后再试"));
    }
    let message = PanelMessage::CancelJob { id: uid };
    state.idc.hub.send(cluster_id, message);
    Ok(())
}

fn job_view(job: JobRow, cluster: Option<&Cluster>, admin: bool) -> JobView {
    let cancelled = job.state == "failed" && job.step == jobs::CANCELLED;
    JobView {
        can_cancel: cluster.is_some_and(|c| can_cancel(c, &job, admin)),
        cancelled,
        percent: job.percent,
        id: job.id,
        kind: job.kind,
        state: job.state,
        step: if cancelled { String::new() } else { job.step },
        error: admin.then_some(job.error),
        actor: job.actor,
        created_at: job.created_at,
        finished_at: job.finished_at,
    }
}

/// What a new instance starts from.
pub(super) struct NewInstance<'a> {
    pub user_id: i64,
    pub username: &'a str,
    pub product: &'a Product,
    pub image: &'a Image,
    pub name: &'a str,
    pub ssh_keys: &'a [String],
    pub expires_at: Option<i64>,
    pub hourly_cents: Option<i64>,
}

/// Writes an instance down; [`jobs::reconcile`] then builds it. Returns its id.
pub(super) fn insert(tx: &Tx<'_>, new: &NewInstance<'_>) -> AppResult<String> {
    let id = generate_uuid_v4();
    let (product, size) = (new.product, &new.product.size);
    let name = match new.name {
        "" => format!("vm-{}", &id[..8]),
        name => name.to_string(),
    };
    tx.run(
        "INSERT INTO idc.instances (id, user_id, username, cluster_id, product_id, image_id,
             image_name, name, status, cores, memory_mb, disk_gb, rate_mbps, traffic_gb,
             snapshot_limit, price_cents, currency, billing_json, expires_at, login,
             ssh_keys_json, created_at, updated_at, cpu_percent, disk_iops, disk_mbps,
             backup_limit, container, windows, hourly_cents, ha, auto_renew)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'waiting', ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                 ?16, ?17, ?18, ?19, ?20, ?21, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28,
                 ?29, ?30)",
        &[
            id.as_str().into(),
            new.user_id.into(),
            new.username.into(),
            product.cluster_id.into(),
            product.id.into(),
            (new.image.id > 0).then_some(new.image.id).into(),
            new.image.name.as_str().into(),
            name.into(),
            size.cores.into(),
            size.memory_mb.into(),
            size.disk_gb.into(),
            size.rate_mbps.into(),
            size.traffic_gb.into(),
            size.snapshot_limit.into(),
            product.price_cents.into(),
            product.currency.as_str().into(),
            json(&product.billing),
            new.expires_at.into(),
            new.image.login.as_str().into(),
            json(&new.ssh_keys),
            now().into(),
            size.cpu_percent.into(),
            size.disk_iops.into(),
            size.disk_mbps.into(),
            size.backup_limit.into(),
            product.container.into(),
            new.image.windows.into(),
            new.hourly_cents.into(),
            product.ha.into(),
            new.hourly_cents.is_some().into(),
        ],
    )?;
    Ok(id)
}

/// Gives an instance to a user without an order.
pub fn create(state: &AppState, req: CreateInstanceReq) -> AppResult<String> {
    let user = state
        .iam
        .get_user_by_username(req.username.trim())?
        .ok_or_else(|| AppError::bad_request("没有这个用户"))?;
    let name = instance_name(&req.name)?;
    let ssh_keys = checked_keys(&req.ssh_keys)?;
    if req.expires_at.is_some_and(|at| at <= now()) {
        return Err(AppError::bad_request("到期时间需晚于现在"));
    }
    let id = state.idc.tx(|tx| {
        let product = require_product(tx, req.product_id)?;
        let image = usable_image(tx, req.image_id, &product.size, &product, true)?;
        insert(
            tx,
            &NewInstance {
                user_id: user.id,
                username: &user.username,
                product: &product,
                image: &image,
                name: &name,
                ssh_keys: &ssh_keys,
                expires_at: req.expires_at,
                hourly_cents: None,
            },
        )
    })?;
    jobs::reconcile(state, &id)?;
    state.idc.changed(Some(user.id));
    Ok(id)
}

/// The name an owner gave, or nothing for one made up by the panel.
pub(super) fn instance_name(raw: &str) -> AppResult<String> {
    if raw.trim().is_empty() {
        return Ok(String::new());
    }
    required_text(raw, "名称", NAME_MAX)
}

pub(super) fn checked_keys(raw: &[String]) -> AppResult<Vec<String>> {
    let keys: Vec<String> = raw
        .iter()
        .flat_map(|k| k.lines())
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .collect();
    if keys.len() > MOST_KEYS {
        return Err(AppError::bad_request(format!(
            "SSH 公钥最多 {MOST_KEYS} 个"
        )));
    }
    let valid = |k: &String| {
        let kind = k.split(' ').next().unwrap_or_default();
        k.len() <= 4096
            && !k.contains(char::is_control)
            && k.split(' ').nth(1).is_some_and(|body| body.len() >= 40)
            && ["ssh-", "ecdsa-", "sk-"]
                .iter()
                .any(|p| kind.starts_with(p))
    };
    if !keys.iter().all(valid) {
        return Err(AppError::bad_request(
            "SSH 公钥格式不正确，应以 ssh-ed25519、ssh-rsa 等开头",
        ));
    }
    Ok(keys)
}

fn checked_password(raw: &str, windows: bool) -> AppResult<String> {
    let fits = (8..=64).contains(&raw.len()) && raw.bytes().all(|b| b.is_ascii_graphic());
    if windows && !provision::mixed(raw) {
        return Err(AppError::bad_request(
            "Windows 的密码要同时有大写字母、小写字母和数字",
        ));
    }
    if fits {
        Ok(raw.to_string())
    } else {
        Err(AppError::bad_request(
            "密码需 8~64 位，只能用字母、数字和英文符号",
        ))
    }
}

/// An image that works for an instance of this size. Administrators may use those that are
/// not on offer.
pub(super) fn usable_image(
    tx: &Tx<'_>,
    id: i64,
    size: &Size,
    product: &Product,
    admin: bool,
) -> AppResult<Image> {
    let image = require_image(tx, id)?;
    let cluster = require_cluster(tx, product.cluster_id)?;
    if (!image.enabled && !admin)
        || image.container != product.container
        || !fits(&image, size, &cluster)
    {
        return Err(AppError::bad_request("这个系统不能用在这个配置上"));
    }
    Ok(image)
}

/// An image for an existing instance.
fn image_for(tx: &Tx<'_>, id: i64, instance: &Instance, admin: bool) -> AppResult<Image> {
    let product = require_product(tx, instance.product_id)?;
    usable_image(tx, id, &instance.size, &product, admin)
}

/// Carries out what the owner or an administrator asked for.
pub fn act(
    state: &AppState,
    caller: Caller<'_>,
    id: &str,
    action: InstanceAction,
) -> AppResult<()> {
    let idc = &state.idc;
    let owner = idc.tx(|tx| {
        let instance = caller.instance(tx, id)?;
        if let InstanceAction::Rename { name } = &action {
            let name = required_text(name, "名称", NAME_MAX)?;
            tx.run(
                "UPDATE idc.instances SET name = ?2, updated_at = ?3 WHERE id = ?1",
                &[id.into(), name.into(), now().into()],
            )?;
            return Ok(instance.user_id);
        }
        if instance.status != Status::Active {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        if instance.held || instance.suspended || instance.expired(now()) {
            return Err(AppError::conflict("云主机已停用"));
        }
        if open_job(tx, id)?.is_some() {
            return Err(AppError::conflict("上一个操作还没有完成"));
        }
        // It would only happen once the agent is back, when nobody expects it any more.
        if !idc.hub.is_online(instance.cluster_id) {
            return Err(AppError::conflict("机房暂时连不上，请稍后再试"));
        }
        if instance.missing(now()) {
            return Err(AppError::conflict("机房里找不到这台云主机，请联系客服"));
        }
        if instance.rescue && needs_own_disk(&action) {
            return Err(AppError::conflict("请先退出救援模式"));
        }
        let job = match action {
            InstanceAction::Rename { .. } => unreachable!(),
            InstanceAction::Start => Action::Start,
            InstanceAction::Shutdown => Action::Shutdown,
            InstanceAction::Stop => Action::Stop,
            InstanceAction::Reboot => Action::Reboot,
            InstanceAction::Reset => Action::Reset,
            InstanceAction::SetPassword { .. } if instance.container => {
                return Err(AppError::conflict("容器不能在这里改密码，请登录后修改"));
            }
            InstanceAction::SetPassword { password } => Action::SetPassword {
                password: Secret(checked_password(&password, instance.windows)?),
            },
            InstanceAction::CreateBackup => {
                if instance.backups.len() as i64 >= instance.size.backup_limit {
                    return Err(AppError::conflict(format!(
                        "最多保留 {} 个备份，请先删除旧的",
                        instance.size.backup_limit
                    )));
                }
                let cluster = require_cluster(tx, instance.cluster_id)?;
                jobs::backup(tx, &cluster, &instance)?
                    .ok_or_else(|| AppError::conflict("这台云主机没有开通备份"))?
            }
            InstanceAction::RestoreBackup { id } => Action::RestoreBackup {
                id: known_backup(&instance, id)?,
            },
            InstanceAction::DeleteBackup { id } => Action::DeleteBackup {
                id: known_backup(&instance, id)?,
            },
            InstanceAction::StartRescue { iso } => {
                let cluster = require_cluster(tx, instance.cluster_id)?;
                let iso = match iso {
                    Some(id) => own_isos(&cluster, &instance)
                        .into_iter()
                        .find(|iso| iso.id == id)
                        .map(|iso| iso.id)
                        .ok_or_else(|| AppError::conflict("这台云主机不能用这张光盘"))?,
                    None => rescue_iso(&cluster, &instance)
                        .ok_or_else(|| AppError::conflict("这台云主机没有救援模式"))?,
                };
                Action::StartRescue { iso }
            }
            InstanceAction::EndRescue if !instance.rescue => {
                return Err(AppError::conflict("没有在救援模式"));
            }
            InstanceAction::EndRescue => Action::EndRescue,
            InstanceAction::CreateSnapshot { .. } if instance.disks.iter().any(|d| d.deleting) => {
                return Err(AppError::conflict("有数据盘正在删除，请稍后再试"));
            }
            InstanceAction::CreateSnapshot { name } => {
                if instance.snapshots.len() as i64 >= instance.size.snapshot_limit {
                    return Err(AppError::conflict(format!(
                        "最多保留 {} 个快照",
                        instance.size.snapshot_limit
                    )));
                }
                if instance.snapshots.iter().any(|s| s.name == name) {
                    return Err(AppError::conflict("已有同名快照"));
                }
                Action::CreateSnapshot {
                    name: snapshot_name(name)?,
                    description: String::new(),
                }
            }
            InstanceAction::RollbackSnapshot { name } => Action::RollbackSnapshot {
                name: known_snapshot(&instance, name)?,
            },
            InstanceAction::DeleteSnapshot { name } => Action::DeleteSnapshot {
                name: known_snapshot(&instance, name)?,
            },
            InstanceAction::Reinstall {
                image_id,
                password,
                ssh_keys,
            } => {
                let admin = matches!(caller, Caller::Admin(_));
                let image = image_for(tx, image_id, &instance, admin)?;
                let password = match password.as_str() {
                    "" => None,
                    given => Some(checked_password(given, image.windows)?),
                };
                let keys = checked_keys(&ssh_keys)?;
                rebuild(tx, &instance, &image, password, Some(&keys), caller.name())?;
                return Ok(instance.user_id);
            }
        };
        jobs::queue(tx, &instance, &job, caller.name())?;
        Ok(instance.user_id)
    })?;
    idc.push(id)?;
    idc.changed(Some(owner));
    Ok(())
}

fn snapshot_name(name: String) -> AppResult<String> {
    let valid = (2..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && name != "current";
    if valid {
        Ok(name)
    } else {
        Err(AppError::bad_request(
            "快照名称需 2~40 位，以字母开头，只能用字母、数字、- 和 _",
        ))
    }
}

/// Whether it makes no sense while the machine runs from a rescue disc.
fn needs_own_disk(action: &InstanceAction) -> bool {
    use InstanceAction::*;
    matches!(
        action,
        SetPassword { .. }
            | CreateSnapshot { .. }
            | RollbackSnapshot { .. }
            | DeleteSnapshot { .. }
            | CreateBackup
            | RestoreBackup { .. }
            | StartRescue { .. }
    )
}

fn known_backup(instance: &Instance, id: String) -> AppResult<String> {
    if instance.backups.iter().any(|b| b.id == id) {
        Ok(id)
    } else {
        Err(AppError::not_found("备份不存在"))
    }
}

fn known_snapshot(instance: &Instance, name: String) -> AppResult<String> {
    if instance.snapshots.iter().any(|s| s.name == name) {
        Ok(name)
    } else {
        Err(AppError::not_found("快照不存在"))
    }
}

/// Builds a machine anew from an image. If there is no place right now it waits for one, as
/// a new instance does.
fn rebuild(
    tx: &Tx<'_>,
    instance: &Instance,
    image: &Image,
    password: Option<String>,
    ssh_keys: Option<&[String]>,
    actor: &str,
) -> AppResult<()> {
    let keys = ssh_keys.unwrap_or(&instance.ssh_keys);
    tx.run(
        "UPDATE idc.instances SET status = 'waiting', note = '', retry_at = NULL, image_id = ?2,
             image_name = ?3, login = ?4, password = ?5, ssh_keys_json = ?6, updated_at = ?7,
             windows = ?8, rescue = 0 WHERE id = ?1",
        &[
            instance.id.as_str().into(),
            image.id.into(),
            image.name.as_str().into(),
            image.login.as_str().into(),
            password.into(),
            json(&keys),
            now().into(),
            image.windows.into(),
        ],
    )?;
    let instance = require_instance(tx, &instance.id)?;
    if let Err(why) = provision::place(tx, &instance, actor)? {
        tx.run(
            "UPDATE idc.instances SET note = ?2 WHERE id = ?1",
            &[instance.id.as_str().into(), why.into()],
        )?;
    }
    Ok(())
}

/// Tries again to build one that failed or waits, from another image if one is given.
pub fn retry(state: &AppState, id: &str, image_id: Option<i64>, actor: &str) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        let missing = instance.status == Status::Active && instance.missing(now());
        if !missing && !matches!(instance.status, Status::Failed | Status::Waiting) {
            return Err(AppError::conflict("只有没开通成功的云主机才能重试"));
        }
        if missing {
            // There is nothing left to take the place of, nor anything saved. Data disks come
            // back empty.
            let mut disks = instance.disks.clone();
            disks.retain(|d| !d.deleting);
            for disk in &mut disks {
                (disk.applied_gb, disk.lost) = (0, false);
            }
            tx.run(
                "UPDATE idc.instances SET applied_json = NULL, missing_since = NULL,
                     snapshots_json = '[]', disks_json = ?2 WHERE id = ?1",
                &[id.into(), json(&disks)],
            )?;
        }
        let Some(image_id) = image_id.or(instance.image_id) else {
            return Err(AppError::bad_request("原来的镜像已不存在，请选择一个镜像"));
        };
        let image = image_for(tx, image_id, &instance, true)?;
        let password = instance.password.clone();
        rebuild(tx, &instance, &image, password, None, actor)?;
        Ok(instance.user_id)
    })?;
    state.idc.push(id)?;
    state.idc.changed(Some(owner));
    Ok(())
}

pub fn update(state: &AppState, id: &str, req: UpdateInstanceReq) -> AppResult<()> {
    let size = req.size.checked()?;
    if !(0..=10_000_000_000).contains(&req.price_cents) {
        return Err(AppError::bad_request("价格超出允许范围"));
    }
    if req
        .hourly_cents
        .is_some_and(|c| !(1..=100_000_000).contains(&c))
    {
        return Err(AppError::bad_request("每小时的价格超出允许范围"));
    }
    state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        if size.disk_gb < instance.size.disk_gb && instance.applied.is_some() {
            return Err(AppError::bad_request("硬盘只能扩大，不能缩小"));
        }
        let ha = req.ha.unwrap_or(instance.ha);
        if ha && !instance.ha {
            let cluster = require_cluster(tx, instance.cluster_id)?;
            if !jobs::can_ha(&cluster, &instance) {
                return Err(AppError::conflict(
                    "故障自动恢复要求硬盘在共享存储上，并且 Orris 装的时候开了 --ha",
                ));
            }
        }
        // How far one is paid by the hour may have changed since the page was opened.
        let by_the_hour = instance.hourly_cents.is_some();
        let expires_at = if by_the_hour {
            instance.expires_at
        } else {
            req.expires_at
        };
        let hourly_cents = req.hourly_cents.filter(|_| by_the_hour);
        tx.run(
            "UPDATE idc.instances SET cores = ?2, memory_mb = ?3, disk_gb = ?4, rate_mbps = ?5,
                 traffic_gb = ?6, snapshot_limit = ?7, price_cents = ?8, expires_at = ?9,
                 held = ?10, retry_at = NULL, updated_at = ?11, cpu_percent = ?12,
                 disk_iops = ?13, disk_mbps = ?14, backup_limit = ?15, allow_smtp = ?16,
                 abuse_exempt = ?17, hourly_cents = ?18, ha = ?19,
                 warned_at = CASE WHEN expires_at = ?9 THEN warned_at ELSE NULL END
             WHERE id = ?1",
            &[
                id.into(),
                size.cores.into(),
                size.memory_mb.into(),
                size.disk_gb.into(),
                size.rate_mbps.into(),
                size.traffic_gb.into(),
                size.snapshot_limit.into(),
                req.price_cents.into(),
                expires_at.into(),
                req.held.into(),
                now().into(),
                size.cpu_percent.into(),
                size.disk_iops.into(),
                size.disk_mbps.into(),
                size.backup_limit.into(),
                req.allow_smtp.into(),
                req.abuse_exempt.into(),
                hourly_cents.or(instance.hourly_cents).into(),
                ha.into(),
            ],
        )?;
        state.idc.changed(Some(instance.user_id));
        Ok(())
    })?;
    jobs::reconcile(state, id)
}

/// What an owner or administrator settles; the machine need not be reachable for it.
fn settle_down(
    state: &AppState,
    caller: Caller<'_>,
    id: &str,
    f: impl FnOnce(&Tx<'_>, &Instance) -> AppResult<()>,
) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = caller.instance(tx, id)?;
        f(tx, &instance)?;
        Ok(instance.user_id)
    })?;
    jobs::reconcile(state, id)?;
    state.idc.changed(Some(owner));
    Ok(())
}

pub fn set_options(
    state: &AppState,
    caller: Caller<'_>,
    id: &str,
    req: InstanceOptionsReq,
) -> AppResult<()> {
    if ![0, 1, 7].contains(&req.backup_days) {
        return Err(AppError::bad_request("自动备份只能是每天、每周或关闭"));
    }
    settle_down(state, caller, id, |tx, instance| {
        let next = match req.backup_days {
            0 => None,
            days if days == instance.backup_days => instance.backup_at,
            // The first one right away.
            _ => Some(now()),
        };
        tx.run(
            "UPDATE idc.instances SET auto_renew = ?2, backup_days = ?3, backup_at = ?4,
                 updated_at = ?5 WHERE id = ?1",
            &[
                id.into(),
                req.auto_renew.into(),
                req.backup_days.into(),
                next.into(),
                now().into(),
            ],
        )?;
        Ok(())
    })
}

const MOST_RULES: usize = 50;

pub fn set_firewall(
    state: &AppState,
    caller: Caller<'_>,
    id: &str,
    choice: FirewallChoice,
) -> AppResult<()> {
    if choice.rules.len() > MOST_RULES {
        return Err(AppError::bad_request(format!("规则最多 {MOST_RULES} 条")));
    }
    if !choice.rules.iter().all(fine_rule) {
        return Err(AppError::bad_request(
            "端口格式如 22、80,443 或 8000:8100，只有 TCP 和 UDP 能填端口",
        ));
    }
    settle_down(state, caller, id, |tx, instance| {
        if !require_cluster(tx, instance.cluster_id)?.can(protocol::FIREWALL) {
            return Err(AppError::conflict("机房的 Orris 版本太旧，不能设置防火墙"));
        }
        tx.run(
            "UPDATE idc.instances SET firewall_json = ?2, retry_at = NULL, updated_at = ?3
             WHERE id = ?1",
            &[id.into(), json(&choice), now().into()],
        )?;
        Ok(())
    })
}

fn fine_rule(rule: &Rule) -> bool {
    let Some(ports) = &rule.ports else {
        return true;
    };
    let port = |p: &str| {
        let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
        p.parse::<u16>().ok().filter(|&n| digits && n > 0)
    };
    let part = |p: &str| match p.split_once(':') {
        Some((from, to)) => port(from).zip(port(to)).is_some_and(|(a, b)| a < b),
        None => port(p).is_some(),
    };
    matches!(rule.proto, Proto::Tcp | Proto::Udp)
        && ports.split(',').count() <= 15
        && ports.split(',').all(part)
}

/// Moves a machine to another node of its cluster.
pub fn migrate(state: &AppState, id: &str, node: &str, actor: &str) -> AppResult<()> {
    let idc = &state.idc;
    let owner = idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        let cluster = require_cluster(tx, instance.cluster_id)?;
        if instance.status != Status::Active || instance.missing(now()) {
            return Err(AppError::conflict("云主机还没有就绪"));
        }
        if instance.node.as_deref() == Some(node) {
            return Err(AppError::bad_request("云主机已经在这个节点上"));
        }
        if !cluster.can(protocol::MIGRATE) {
            return Err(AppError::conflict("机房的 Orris 版本太旧，不能迁移"));
        }
        if instance.rescue {
            return Err(AppError::conflict("请先退出救援模式"));
        }
        if open_job(tx, id)?.is_some() {
            return Err(AppError::conflict("上一个操作还没有完成"));
        }
        if !idc.hub.is_online(cluster.id) {
            return Err(AppError::conflict("Orris 不在线"));
        }
        if cluster.resting.contains_key(node) {
            return Err(AppError::conflict("目标节点正在维护"));
        }
        let want = maintenance::moving(tx, &cluster, &instance)?;
        let room = Room::of(tx, &cluster, id)?;
        room.fits_on(&want, node).map_err(AppError::conflict)?;
        let action = Action::Migrate { node: node.into() };
        jobs::queue(tx, &instance, &action, actor)?;
        Ok(instance.user_id)
    })?;
    idc.push(id)?;
    idc.changed(Some(owner));
    Ok(())
}

/// Gives a machine to another user, with all that is on it and the time that is paid.
pub fn transfer(state: &AppState, id: &str, username: &str) -> AppResult<()> {
    let to = state
        .iam
        .get_user_by_username(username.trim())?
        .ok_or_else(|| AppError::bad_request("没有这个用户"))?;
    let from = state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        if instance.user_id == to.id {
            return Err(AppError::bad_request("云主机已经属于这个用户"));
        }
        if instance.status == Status::Deleting {
            return Err(AppError::conflict("云主机正在删除"));
        }
        if open_job(tx, id)?.is_some() {
            return Err(AppError::conflict("上一个操作还没有完成"));
        }
        // It would bring its new owner into the network of the old one.
        let applied = instance.applied.as_ref();
        let inside = applied.is_some_and(|a| a.network.private.is_some());
        if inside || instance.private_ip.is_some() {
            return Err(AppError::conflict("请先让这台云主机退出私有网络"));
        }
        tx.run(
            "UPDATE idc.orders SET status = 'cancelled', updated_at = ?2
             WHERE instance_id = ?1 AND status = 'pending'",
            &[id.into(), now().into()],
        )?;
        // The new owner has not agreed to pay for more, by the hour neither.
        tx.run(
            "UPDATE idc.instances SET user_id = ?2, username = ?3, auto_renew = 0,
                 updated_at = ?4 WHERE id = ?1",
            &[
                id.into(),
                to.id.into(),
                to.username.as_str().into(),
                now().into(),
            ],
        )?;
        private::tidy(tx, instance.cluster_id, instance.user_id)?;
        Ok(instance.user_id)
    })?;
    state.idc.changed(Some(from));
    state.idc.changed(Some(to.id));
    Ok(())
}

/// Starts the traffic of this month over; the machine gets its speed back.
pub fn reset_traffic(state: &AppState, id: &str) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        start_traffic_over(tx, id)?;
        Ok(instance.user_id)
    })?;
    traffic_was_reset(state, id, owner);
    Ok(())
}

/// Call [`traffic_was_reset`] once the transaction is through.
pub fn start_traffic_over(tx: &Tx<'_>, id: &str) -> AppResult<()> {
    tx.run(
        "UPDATE idc.instances SET traffic_used = 0, updated_at = ?2 WHERE id = ?1",
        &[id.into(), now().into()],
    )?;
    Ok(())
}

pub fn traffic_was_reset(state: &AppState, id: &str, owner: i64) {
    // The worker tries again.
    if let Err(e) = jobs::reconcile(state, id) {
        tracing::warn!(instance = %id, error = %e, "could not lift the speed limit yet");
    }
    state.idc.changed(Some(owner));
}

/// An instance that has used traffic.
pub struct Metered {
    pub id: String,
    pub name: String,
    pub used_bytes: i64,
}

/// The instances of this user whose traffic can start over, or why there are none.
pub fn resettable(tx: &Tx<'_>, user_id: i64) -> AppResult<Result<Vec<Metered>, &'static str>> {
    let all: Vec<Instance> = tx.list(
        "WHERE i.user_id = ?1 ORDER BY i.created_at DESC, i.id",
        &[user_id.into()],
    )?;
    if all.is_empty() {
        return Ok(Err("你还没有云主机，用不上这张卡"));
    }
    let list: Vec<_> = all
        .into_iter()
        .filter(|i| i.status == Status::Active && !i.held && !i.expired(now()))
        .filter(|i| i.size.traffic_gb.is_some() && i.traffic_used > 0)
        .map(|i| Metered {
            id: i.id,
            name: i.name,
            used_bytes: i.traffic_used,
        })
        .collect();
    if list.is_empty() {
        return Ok(Err("没有需要重置流量的云主机"));
    }
    Ok(Ok(list))
}

/// Deletes the machine and then the instance. With `forget` only the panel's side, for a
/// cluster that will not come back. Owners delete those they pay by the hour: that is how
/// paying ends.
pub fn delete(state: &AppState, caller: Caller<'_>, id: &str, forget: bool) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = caller.instance(tx, id)?;
        caller.refuse_if_held(&instance)?;
        let owner = matches!(caller, Caller::Owner(..));
        if owner {
            if instance.hourly_cents.is_none() {
                return Err(AppError::conflict(
                    "包月的云主机到期后自动停用，不能自己删除",
                ));
            }
            if open_job(tx, id)?.is_some() {
                return Err(AppError::conflict("上一个操作还没有完成"));
            }
        }
        hourly::give_back(tx, &instance)?;
        if owner && instance.status != Status::Deleting {
            meters::keep(tx, &instance)?;
        }
        if forget {
            jobs::remove(tx, id)?;
        } else {
            tx.run(
                "UPDATE idc.instances SET status = 'deleting', retry_at = NULL, updated_at = ?2
                 WHERE id = ?1",
                &[id.into(), now().into()],
            )?;
        }
        Ok(instance.user_id)
    })?;
    if !forget {
        jobs::reconcile(state, id)?;
    }
    state.idc.changed(Some(owner));
    Ok(())
}
