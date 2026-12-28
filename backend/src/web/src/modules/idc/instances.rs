//! Instances as their owners and administrators see them, and what they can do with them.

use super::catalog::fits;
use super::contracts::*;
use super::db::{Tx, json};
use super::entities::*;
use super::{Idc, jobs, now, provision};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_uuid_v4;
use crate::shared::text::required_text;
use std::collections::HashMap;
use thorn_idc_protocol::{Action, Secret};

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
            let mut ips: HashMap<String, Vec<String>> = HashMap::new();
            for ip in tx.list::<Ip>("WHERE instance_id IS NOT NULL ORDER BY id", &[])? {
                ips.entry(ip.instance_id.unwrap_or_default())
                    .or_default()
                    .push(ip.address);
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
                    });
                    InstanceView {
                        region: cluster.map(|c| c.region.clone()).unwrap_or_default(),
                        product_name: products
                            .get(&i.product_id)
                            .map(|p| p.name.clone())
                            .unwrap_or_default(),
                        ips: ips.remove(&i.id).unwrap_or_default(),
                        suspended: i.suspended || i.held || i.expired(now()),
                        throttled: i.out_of_traffic(),
                        password: i.password.clone().filter(|_| owner.is_some()),
                        job: latest.remove(&i.id).map(|j| job_view(j, owner.is_none())),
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
            require_instance(tx, id)?;
            let jobs = tx.list::<JobRow>(
                "WHERE instance_id = ?1 ORDER BY id DESC LIMIT ?2",
                &[id.into(), JOBS_SHOWN.into()],
            )?;
            Ok(jobs.into_iter().map(|j| job_view(j, true)).collect())
        })
    }
}

fn by_id<T>(list: Vec<T>, id: impl Fn(&T) -> i64) -> HashMap<i64, T> {
    list.into_iter().map(|x| (id(&x), x)).collect()
}

fn job_view(job: JobRow, with_error: bool) -> JobView {
    JobView {
        id: job.id,
        kind: job.kind,
        state: job.state,
        step: job.step,
        error: with_error.then_some(job.error),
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
             ssh_keys_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'waiting', ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                 ?16, ?17, ?18, ?19, ?20, ?21, ?21)",
        &[
            id.as_str().into(),
            new.user_id.into(),
            new.username.into(),
            product.cluster_id.into(),
            product.id.into(),
            new.image.id.into(),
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
        let image = usable_image(tx, req.image_id, &product.size, product.cluster_id, true)?;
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

fn checked_password(raw: &str) -> AppResult<String> {
    let fits = (8..=64).contains(&raw.len()) && raw.bytes().all(|b| b.is_ascii_graphic());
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
    cluster_id: i64,
    admin: bool,
) -> AppResult<Image> {
    let image = require_image(tx, id)?;
    let cluster = require_cluster(tx, cluster_id)?;
    if (!image.enabled && !admin) || !fits(&image, size, &cluster) {
        return Err(AppError::bad_request("这个系统不能用在这个配置上"));
    }
    Ok(image)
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
        let job = match action {
            InstanceAction::Rename { .. } => unreachable!(),
            InstanceAction::Start => Action::Start,
            InstanceAction::Shutdown => Action::Shutdown,
            InstanceAction::Stop => Action::Stop,
            InstanceAction::Reboot => Action::Reboot,
            InstanceAction::Reset => Action::Reset,
            InstanceAction::SetPassword { password } => Action::SetPassword {
                password: Secret(checked_password(&password)?),
            },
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
                let password = match password.as_str() {
                    "" => None,
                    given => Some(checked_password(given)?),
                };
                let admin = matches!(caller, Caller::Admin(_));
                let image = usable_image(tx, image_id, &instance.size, instance.cluster_id, admin)?;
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
             image_name = ?3, login = ?4, password = ?5, ssh_keys_json = ?6, updated_at = ?7
         WHERE id = ?1",
        &[
            instance.id.as_str().into(),
            image.id.into(),
            image.name.as_str().into(),
            image.login.as_str().into(),
            password.into(),
            json(&keys),
            now().into(),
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
        if !matches!(instance.status, Status::Failed | Status::Waiting) {
            return Err(AppError::conflict("只有没开通成功的云主机才能重试"));
        }
        let Some(image_id) = image_id.or(instance.image_id) else {
            return Err(AppError::bad_request("原来的镜像已不存在，请选择一个镜像"));
        };
        let image = usable_image(tx, image_id, &instance.size, instance.cluster_id, true)?;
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
    state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        if size.disk_gb < instance.size.disk_gb && instance.applied.is_some() {
            return Err(AppError::bad_request("硬盘只能扩大，不能缩小"));
        }
        tx.run(
            "UPDATE idc.instances SET cores = ?2, memory_mb = ?3, disk_gb = ?4, rate_mbps = ?5,
                 traffic_gb = ?6, snapshot_limit = ?7, price_cents = ?8, expires_at = ?9,
                 held = ?10, retry_at = NULL, updated_at = ?11 WHERE id = ?1",
            &[
                id.into(),
                size.cores.into(),
                size.memory_mb.into(),
                size.disk_gb.into(),
                size.rate_mbps.into(),
                size.traffic_gb.into(),
                size.snapshot_limit.into(),
                req.price_cents.into(),
                req.expires_at.into(),
                req.held.into(),
                now().into(),
            ],
        )?;
        state.idc.changed(Some(instance.user_id));
        Ok(())
    })?;
    jobs::reconcile(state, id)
}

/// Starts the traffic of this month over; the machine gets its speed back.
pub fn reset_traffic(state: &AppState, id: &str) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
        tx.run(
            "UPDATE idc.instances SET traffic_used = 0, updated_at = ?2 WHERE id = ?1",
            &[id.into(), now().into()],
        )?;
        Ok(instance.user_id)
    })?;
    jobs::reconcile(state, id)?;
    state.idc.changed(Some(owner));
    Ok(())
}

/// Deletes the machine and then the instance. With `forget` only the panel's side, for a
/// cluster that will not come back.
pub fn delete(state: &AppState, id: &str, forget: bool) -> AppResult<()> {
    let owner = state.idc.tx(|tx| {
        let instance = require_instance(tx, id)?;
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
