//! Work for the agents: queued in the database, sent when the agent is there, and its
//! outcome written back.

use super::catalog::load_settings;
use super::entities::*;
use super::{Idc, addresses, chores, disks, drift, maintenance, meters, now, private, provision};
use crate::AppState;
use crate::modules::mail::templates::SystemMail;
use crate::modules::notify::notifier::format_time;
use crate::modules::subscriptions::terms;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_uuid_v4;
use crate::shared::tx::{Tx, json};
use thorn_idc_protocol::{
    self as protocol, Action, ErrorCode, Job, JobError, JobResult, JobState, PanelMessage,
    ResizeSpec, Step,
};

const DAY: i64 = 86_400;
/// An owner is told so long before a machine is deleted.
pub(super) const WARN_DAYS: i64 = 3;
/// After work the panel started by itself failed, it waits this long before the next try.
const RETRY_AFTER_SECS: i64 = 600;
/// In place of a step, for a job that was called off.
pub(super) const CANCELLED: &str = "cancelled";

/// What to tell whom once the transaction is through.
enum Note {
    Problem(String),
    Ready,
    Owner(SystemMail, Vec<(&'static str, String)>),
}

pub(super) fn name_of(step: &Step) -> String {
    let value = serde_json::to_value(step).expect("steps become JSON");
    value.as_str().unwrap_or_default().to_string()
}

pub(super) fn kind_of(action: &Action) -> String {
    let value = serde_json::to_value(action).expect("actions become JSON");
    value["kind"].as_str().unwrap_or_default().to_string()
}

/// Writes a job down. Call [`Idc::push`] after the transaction.
pub(super) fn queue(
    tx: &Tx<'_>,
    instance: &Instance,
    action: &Action,
    actor: &str,
) -> AppResult<()> {
    tx.insert(
        "INSERT INTO idc.jobs (uid, cluster_id, instance_id, kind, action_json, state, actor,
             created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'open', ?6, ?7)",
        &[
            generate_uuid_v4().into(),
            instance.cluster_id.into(),
            instance.id.as_str().into(),
            kind_of(action).into(),
            json(action),
            actor.into(),
            now().into(),
        ],
    )?;
    Ok(())
}

impl Idc {
    /// Sends the open job of an instance if its agent is connected. The agent knows jobs by
    /// their id, so sending one twice does no harm.
    pub(super) fn push(&self, instance_id: &str) -> AppResult<()> {
        self.send_open(
            "WHERE state = 'open' AND instance_id = ?1",
            instance_id.into(),
        )
    }

    /// Sends everything a cluster has not finished.
    pub(super) fn push_cluster(&self, cluster_id: i64) -> AppResult<()> {
        self.send_open(
            "WHERE state = 'open' AND cluster_id = ?1 ORDER BY id",
            cluster_id.into(),
        )
    }

    fn send_open(&self, rest: &str, param: thorn_data::SqlValue) -> AppResult<()> {
        let jobs = self.tx(|tx| {
            let mut out = Vec::new();
            for job in tx.list::<JobRow>(rest, &[param])? {
                let instance = require_instance(tx, &job.instance_id)?;
                let Some(vmid) = instance.vmid else { continue };
                let action = action_of(&job)?;
                let job = Job {
                    id: job.uid,
                    instance: job.instance_id,
                    vmid: vmid as u32,
                    action,
                };
                out.push((instance.cluster_id, job));
            }
            Ok(out)
        })?;
        for (cluster_id, job) in jobs {
            self.hub.send(cluster_id, PanelMessage::Job(Box::new(job)));
        }
        Ok(())
    }
}

fn action_of(job: &JobRow) -> AppResult<Action> {
    serde_json::from_str(job.action.as_deref().unwrap_or_default())
        .map_err(|e| AppError::internal(format!("stored job {} is invalid: {e}", job.id)))
}

/// Brings an instance closer to what the database says it should be: queues the next job if
/// there is something to do and nothing under way.
pub fn reconcile(state: &AppState, instance_id: &str) -> AppResult<()> {
    let idc = &state.idc;
    let result = idc.tx(|tx| {
        let Some(instance) = tx.one::<Instance>("WHERE i.id = ?1", &[instance_id.into()])? else {
            return Ok(None);
        };
        let resting = instance.retry_at.is_some_and(|at| at > now());
        if resting || open_job(tx, instance_id)?.is_some() {
            return Ok(None);
        }
        let mut problem = None;
        if instance.status == Status::Waiting {
            if let Err(why) = provision::place(tx, &instance, "")? {
                if why == instance.note {
                    return Ok(None);
                }
                set_note(tx, instance_id, &why)?;
                problem = Some(format!("还没有开通：{why}"));
            }
        } else if instance.status == Status::Deleting && instance.vmid.is_none() {
            // It never got as far as a machine.
            remove(tx, instance_id)?;
        } else if let Some(action) = next_step(tx, &instance)? {
            queue(tx, &instance, &action, "")?;
        } else {
            return Ok(None);
        }
        Ok(Some((instance, problem)))
    })?;
    let Some((instance, problem)) = result else {
        return Ok(());
    };
    if let Some(problem) = problem {
        state
            .notify
            .idc_problem(&instance.name, &instance.username, &problem);
    }
    idc.push(instance_id)?;
    idc.changed(Some(instance.user_id));
    Ok(())
}

fn set_note(tx: &Tx<'_>, instance_id: &str, note: &str) -> AppResult<()> {
    tx.run(
        "UPDATE idc.instances SET note = ?2, updated_at = ?3 WHERE id = ?1",
        &[instance_id.into(), note.into(), now().into()],
    )?;
    Ok(())
}

/// Forgets an instance and frees its addresses. Its orders stay.
pub(super) fn remove(tx: &Tx<'_>, instance_id: &str) -> AppResult<()> {
    let id = [instance_id.into()];
    let instance = require_instance(tx, instance_id)?;
    addresses::release_all(tx, instance_id)?;
    tx.run("DELETE FROM idc.jobs WHERE instance_id = ?1", &id)?;
    tx.run("DELETE FROM idc.instances WHERE id = ?1", &id)?;
    private::tidy(tx, instance.cluster_id, instance.user_id)
}

/// The first difference between how an existing machine is and how it should be.
fn next_step(tx: &Tx<'_>, instance: &Instance) -> AppResult<Option<Action>> {
    let now = now();
    match instance.status {
        Status::Waiting | Status::Creating => return Ok(None),
        Status::Deleting => return Ok(Some(Action::Destroy)),
        Status::Active | Status::Failed => {}
    }
    let days = load_settings(tx)?.delete_after_days;
    let over = |at: i64| at + days * DAY <= now;
    // Its owner has been told some days before, see the worker.
    let told = |at: i64| at + days.min(WARN_DAYS) * DAY <= now;
    if days > 0 && instance.expires_at.is_some_and(over) && instance.warned_at.is_some_and(told) {
        tx.run(
            "UPDATE idc.instances SET status = 'deleting', updated_at = ?2 WHERE id = ?1",
            &[instance.id.as_str().into(), now.into()],
        )?;
        if instance.hourly_cents.is_some() {
            meters::keep(tx, instance)?;
        }
        return Ok(Some(Action::Destroy));
    }
    // Nothing can be done with one that is not there.
    if instance.status == Status::Failed || instance.missing(now) {
        return Ok(None);
    }
    let off = instance.held || instance.expired(now);
    if off != instance.suspended {
        return Ok(Some(if off {
            Action::Suspend
        } else {
            Action::Unsuspend
        }));
    }
    let Some(applied) = &instance.applied else {
        return Ok(None);
    };
    let size = &instance.size;
    let differs = |want: i64, is: i64| (want != is).then_some(want as u32);
    let resize = ResizeSpec {
        cores: differs(size.cores, applied.cores),
        memory_mb: differs(size.memory_mb, applied.memory_mb),
        // Disks only grow.
        disk_gb: (size.disk_gb > applied.disk_gb).then_some(size.disk_gb as u32),
    };
    if resize != ResizeSpec::default() {
        return Ok(Some(Action::Resize(resize)));
    }
    let network = provision::network_of(tx, instance)?;
    if network != applied.network {
        return Ok(Some(Action::SetNetwork(network)));
    }
    let cluster = require_cluster(tx, instance.cluster_id)?;
    let limits = provision::limits_of(tx, instance)?;
    if cluster.can(protocol::LIMITS) && limits != applied.limits {
        return Ok(Some(Action::SetLimits(limits)));
    }
    let firewall = provision::firewall_of(tx, instance)?;
    if cluster.can(protocol::FIREWALL) && firewall != applied.firewall {
        return Ok(Some(Action::SetFirewall(firewall)));
    }
    let ha = instance.ha && can_ha(&cluster, instance);
    if cluster.can(protocol::HA) && ha != applied.ha {
        return Ok(Some(Action::SetHa { on: ha }));
    }
    if cluster.can(protocol::DISKS)
        && let Some(action) = disks::next_step(instance)
    {
        return Ok(Some(action));
    }
    let due = instance.backup_days > 0 && instance.backup_at.is_none_or(|at| at <= now);
    if due && instance.size.backup_limit > 0 && !off && !instance.rescue {
        tx.run(
            "UPDATE idc.instances SET backup_at = ?2 WHERE id = ?1",
            &[
                instance.id.as_str().into(),
                (now + instance.backup_days * DAY).into(),
            ],
        )?;
        return backup(tx, &cluster, instance);
    }
    Ok(None)
}

/// A new backup; the oldest goes if there are more than were paid for.
pub(super) fn backup(
    tx: &Tx<'_>,
    cluster: &Cluster,
    instance: &Instance,
) -> AppResult<Option<Action>> {
    let offer = require_product(tx, instance.product_id)?.disks;
    let data = cluster.can(protocol::FULL_BACKUPS) && offer.is_some_and(|o| o.in_backups);
    let storage = cluster.backup_storage.clone();
    let storage = storage.filter(|_| cluster.can(protocol::BACKUPS));
    Ok(storage.map(|storage| Action::CreateBackup {
        storage,
        keep: Some(instance.size.backup_limit as u32),
        data,
    }))
}

/// Whether another node could start this machine: all of them have to see its disk.
pub(super) fn can_ha(cluster: &Cluster, instance: &Instance) -> bool {
    let storage = instance.storage.as_deref();
    cluster.can(protocol::HA) && storage.is_some_and(|s| cluster.is_shared(s))
}

/// Writes down what an agent says about a job. True if it need not say it again.
pub fn job_update(
    state: &AppState,
    cluster_id: i64,
    uid: &str,
    update: JobState,
) -> AppResult<bool> {
    let idc = &state.idc;
    let over = !matches!(update, JobState::Running { .. });
    let done = idc.tx(|tx| {
        let job = tx.one::<JobRow>(
            "WHERE uid = ?1 AND cluster_id = ?2 AND state = 'open'",
            &[uid.into(), cluster_id.into()],
        )?;
        // Finished before, its instance is gone, or it never had one.
        let Some(job) = job else { return Ok(None) };
        let instance = require_instance(tx, &job.instance_id)?;
        let notes = match &update {
            JobState::Running { step, percent } => {
                tx.run(
                    "UPDATE idc.jobs SET step = ?2, percent = ?3 WHERE id = ?1",
                    &[
                        job.id.into(),
                        name_of(step).into(),
                        percent.map(i64::from).into(),
                    ],
                )?;
                Vec::new()
            }
            JobState::Succeeded { result } => succeeded(tx, &job, &instance, result)?,
            JobState::Failed { error } => failed(tx, &job, &instance, error)?,
        };
        Ok(Some((instance, notes)))
    })?;
    let Some((instance, notes)) = done else {
        chores::update(state, cluster_id, uid, &update)?;
        return Ok(over);
    };
    for note in notes {
        match note {
            Note::Problem(text) => {
                tracing::warn!(event = "idc.problem", instance = %instance.id, "{text}");
                state
                    .notify
                    .idc_problem(&instance.name, &instance.username, &text);
            }
            Note::Ready => mail_ready(state, &instance.id),
            Note::Owner(mail, vars) => mail_owner(state, instance.user_id, mail, vars),
        }
    }
    if over && let Err(e) = reconcile(state, &instance.id) {
        tracing::warn!(instance = %instance.id, error = %e, "could not go on with an instance");
    }
    if over && let Err(e) = maintenance::go_on(state, cluster_id) {
        tracing::warn!(cluster = cluster_id, error = %e, "could not go on emptying a node");
    }
    idc.changed(Some(instance.user_id));
    Ok(over)
}

fn finish(tx: &Tx<'_>, job: &JobRow, state: &str, error: &str) -> AppResult<()> {
    tx.run(
        "UPDATE idc.jobs SET state = ?2, step = '', percent = NULL, error = ?3,
             action_json = NULL, finished_at = ?4 WHERE id = ?1",
        &[job.id.into(), state.into(), error.into(), now().into()],
    )?;
    Ok(())
}

fn succeeded(
    tx: &Tx<'_>,
    job: &JobRow,
    instance: &Instance,
    result: &JobResult,
) -> AppResult<Vec<Note>> {
    let id = instance.id.as_str();
    let now = now();
    let action = action_of(job)?;
    let warning = result.warning.as_deref().unwrap_or_default();
    finish(tx, job, "succeeded", warning)?;
    if action == Action::Destroy {
        remove(tx, id)?;
        let vars = vec![("instance", instance.name.clone())];
        // Otherwise an administrator did it on purpose.
        let ended = instance.expired(now);
        let note = ended.then_some(Note::Owner(SystemMail::InstanceDeleted, vars));
        return Ok(note.into_iter().collect());
    }

    let mut notes = Vec::new();
    if !warning.is_empty() {
        notes.push(Note::Problem(warning.to_string()));
    }
    if let Some(machine) = &result.machine {
        tx.run(
            "UPDATE idc.instances SET node = ?2, running = ?3, suspended = ?4, mac = ?5,
                 rescue = ?6, missing_since = NULL WHERE id = ?1",
            &[
                id.into(),
                machine.node.as_str().into(),
                machine.running.into(),
                machine.suspended.into(),
                machine.mac.clone().into(),
                machine.rescue.into(),
            ],
        )?;
        for gb in disks::settle(tx, instance, &action, machine.disks.as_deref())? {
            notes.push(Note::Problem(format!(
                "机器上少了一块 {gb} GB 的数据盘，请到 PVE 里检查"
            )));
        }
    }
    let mut applied = instance.applied.clone();
    let mut snapshots = None;
    match action {
        Action::Create(spec) | Action::Reinstall(spec) => {
            applied = Some(Applied {
                cores: spec.cores.into(),
                memory_mb: spec.memory_mb.into(),
                disk_gb: spec.disk_gb.into(),
                network: spec.network,
                limits: spec.limits,
                firewall: spec.firewall,
                ha: false,
            });
            snapshots = Some(Vec::new());
            // One that is to be deleted stays so.
            tx.run(
                "UPDATE idc.instances SET status = 'active', note = '' WHERE id = ?1
                 AND status = 'creating'",
                &[id.into()],
            )?;
            if instance.traffic_reset_at.is_none() {
                begin_term(tx, instance, now)?;
                notes.push(Note::Ready);
            }
        }
        Action::Adopt { .. } => {
            let Some(machine) = &result.machine else {
                return Err(AppError::bad_request(
                    "the agent did not say what it took on",
                ));
            };
            let mut network = provision::network_of(tx, instance)?;
            network.bridge.clear();
            // What it has beyond its size is set anew, so each has to be different.
            let mut firewall = provision::firewall_of(tx, instance)?;
            firewall.closed = !firewall.closed;
            applied = Some(Applied {
                cores: machine.cores.into(),
                memory_mb: machine.memory_mb.into(),
                disk_gb: machine.disk_gb.into(),
                network,
                limits: drift::unlike_any(),
                firewall,
                ha: false,
            });
            snapshots = Some(result.snapshots.clone());
            tx.run(
                "UPDATE idc.instances SET note = '', traffic_reset_at = ?2,
                     status = CASE status WHEN 'creating' THEN 'active' ELSE status END
                 WHERE id = ?1",
                &[
                    id.into(),
                    terms::next_month(instance.created_at, now).into(),
                ],
            )?;
        }
        Action::SetHa { on } => {
            if let Some(a) = &mut applied {
                a.ha = on;
            }
        }
        Action::Resize(change) => {
            if let Some(a) = &mut applied {
                a.cores = change.cores.map_or(a.cores, i64::from);
                a.memory_mb = change.memory_mb.map_or(a.memory_mb, i64::from);
                a.disk_gb = change.disk_gb.map_or(a.disk_gb, i64::from);
            }
        }
        Action::SetNetwork(network) => {
            if let Some(a) = &mut applied {
                a.network = network;
            }
        }
        Action::SetLimits(limits) => {
            if let Some(a) = &mut applied {
                a.limits = limits;
            }
        }
        Action::SetFirewall(firewall) => {
            if let Some(a) = &mut applied {
                a.firewall = firewall;
            }
        }
        Action::Suspend if instance.expired(now) && !instance.held => {
            let days = load_settings(tx)?.delete_after_days;
            let end = instance.expires_at.unwrap_or(now);
            let keep = match days {
                0 => "数据暂时保留".to_string(),
                days => format!("数据保留到 {}", format_time(end + days * DAY)),
            };
            let vars = vec![
                ("instance", instance.name.clone()),
                ("expires_at", format_time(end)),
                ("keep", keep),
            ];
            notes.push(Note::Owner(SystemMail::InstanceStopped, vars));
        }
        // The owner knows this one; it is not for the panel to keep.
        Action::SetPassword { .. } => {
            tx.run(
                "UPDATE idc.instances SET password = NULL WHERE id = ?1",
                &[id.into()],
            )?;
        }
        // A restored machine has lost the snapshots it had.
        Action::ListSnapshots | Action::CreateSnapshot { .. } | Action::DeleteSnapshot { .. } => {
            snapshots = Some(result.snapshots.clone())
        }
        Action::RestoreBackup { .. } => {
            snapshots = Some(result.snapshots.clone());
            // As big as it was then.
            if let (Some(a), Some(machine)) = (&mut applied, &result.machine) {
                a.cores = machine.cores.into();
                a.memory_mb = machine.memory_mb.into();
                a.disk_gb = machine.disk_gb.into();
            }
        }
        _ => {}
    }
    if let Some(snapshots) = snapshots {
        tx.run(
            "UPDATE idc.instances SET snapshots_json = ?2 WHERE id = ?1",
            &[id.into(), json(&snapshots)],
        )?;
    }
    if let Some(backups) = &result.backups {
        tx.run(
            "UPDATE idc.instances SET backups_json = ?2 WHERE id = ?1",
            &[id.into(), json(backups)],
        )?;
    }
    if job.actor.is_empty() {
        set_note(tx, id, "")?;
    }
    // The next comparison says what is different now.
    tx.run(
        "UPDATE idc.instances SET drift_json = '[]', check_at = NULL
         WHERE id = ?1 AND drift_json <> '[]'",
        &[id.into()],
    )?;
    tx.run(
        "UPDATE idc.instances SET applied_json = ?2, reboot_required = ?3, retry_at = NULL,
             updated_at = ?4 WHERE id = ?1",
        &[
            id.into(),
            json(&applied),
            result.reboot_required.into(),
            now.into(),
        ],
    )?;
    Ok(notes)
}

/// The first time a machine is there. The time the buyer waited for it is added at the end.
fn begin_term(tx: &Tx<'_>, instance: &Instance, now: i64) -> AppResult<()> {
    let bought = tx.count(
        "SELECT COUNT(*) FROM idc.orders WHERE instance_id = ?1 AND kind = 'new'",
        &[instance.id.as_str().into()],
    )?;
    let waited = if bought > 0 {
        now - instance.created_at
    } else {
        0
    };
    // The month of traffic it goes on from may have ended meanwhile.
    let anchor = instance.traffic_anchor();
    let (used, bonus_gb) = if terms::next_month(anchor, instance.created_at) <= now {
        (0, 0)
    } else {
        (instance.traffic_used, instance.bonus_gb)
    };
    tx.run(
        "UPDATE idc.instances SET expires_at = expires_at + ?2, free_until = free_until + ?2,
             traffic_reset_at = ?3, traffic_used = ?4, bonus_gb = ?5
         WHERE id = ?1",
        &[
            instance.id.as_str().into(),
            waited.into(),
            terms::next_month(anchor, now).into(),
            used.into(),
            bonus_gb.into(),
        ],
    )?;
    Ok(())
}

fn failed(
    tx: &Tx<'_>,
    job: &JobRow,
    instance: &Instance,
    error: &JobError,
) -> AppResult<Vec<Note>> {
    let id = instance.id.as_str();
    finish(tx, job, "failed", &error.message)?;
    let building = matches!(job.kind.as_str(), "create" | "reinstall");
    if building && error.code == ErrorCode::IdTaken {
        // Someone made a machine with this id by hand; the next id will do.
        tx.run(
            "UPDATE idc.instances SET vmid = NULL,
                 status = CASE status WHEN 'creating' THEN 'waiting' ELSE status END
             WHERE id = ?1",
            &[id.into()],
        )?;
        return Ok(Vec::new());
    }
    if error.code == ErrorCode::Cancelled {
        tx.run(
            "UPDATE idc.jobs SET step = ?2 WHERE id = ?1",
            &[job.id.into(), CANCELLED.into()],
        )?;
        if job.kind == "migrate" && job.actor.is_empty() {
            maintenance::could_not_move(tx, instance, "已取消")?;
        }
        return Ok(Vec::new());
    }
    if job.kind == "adopt" {
        // The machine is still whose it was. An instance that only half has it could be
        // deleted, and the machine with it.
        chores::note_failure(tx, job, instance, &error.message)?;
        remove(tx, id)?;
        return Ok(vec![Note::Problem(format!("接管失败：{}", error.message))]);
    }
    if job.kind == "set_network" {
        // Part of it may be done, so the next comparison has to find a difference.
        let mut applied = instance.applied.clone();
        if let Some(a) = &mut applied {
            a.network.bridge.clear();
        }
        tx.run(
            "UPDATE idc.instances SET applied_json = ?2 WHERE id = ?1",
            &[id.into(), json(&applied)],
        )?;
    }
    if job.kind == "migrate" && job.actor.is_empty() {
        maintenance::could_not_move(tx, instance, &error.message)?;
        return Ok(vec![Note::Problem(format!("迁移失败：{}", error.message))]);
    }
    // What a user asked for and did not get, the user sees.
    if !building && !job.actor.is_empty() {
        return Ok(Vec::new());
    }
    tx.run(
        "UPDATE idc.instances SET note = ?2, retry_at = ?3, updated_at = ?4,
             status = CASE status WHEN 'creating' THEN 'failed' ELSE status END
         WHERE id = ?1",
        &[
            id.into(),
            error.message.as_str().into(),
            (now() + RETRY_AFTER_SECS).into(),
            now().into(),
        ],
    )?;
    let what = match job.kind.as_str() {
        "create" => "开通失败",
        "reinstall" => "重装失败",
        "destroy" => "删除失败",
        "suspend" => "停用失败",
        "unsuspend" => "恢复失败",
        "create_backup" => "自动备份失败",
        "create_disk" => "添加数据盘失败",
        "grow_disk" => "扩容数据盘失败",
        "delete_disk" => "删除数据盘失败",
        "set_ha" => "设置故障自动恢复失败",
        _ => "调整配置失败",
    };
    Ok(vec![Note::Problem(format!("{what}：{}", error.message))])
}

fn mail_ready(state: &AppState, instance_id: &str) {
    let loaded = state.idc.tx(|tx| {
        let instance = require_instance(tx, instance_id)?;
        let mut addresses = Vec::new();
        for ip in addresses_of(tx, instance_id)? {
            let nat = require_pool(tx, ip.pool_id)?.nat;
            addresses.push(match (nat, ip.nat_port) {
                (Some(nat), Some(port)) => {
                    let port = if instance.windows { port + 1 } else { port };
                    format!("{}（端口 {port}）", nat.ip)
                }
                _ => ip.address,
            });
        }
        Ok((instance, addresses))
    });
    let Ok((instance, addresses)) = loaded else {
        return;
    };
    let vars = vec![
        ("instance", instance.name),
        ("image", instance.image_name),
        ("ip", addresses.join("、")),
        ("login", instance.login),
    ];
    mail_owner(state, instance.user_id, SystemMail::InstanceReady, vars);
}

pub(super) fn mail_owner(
    state: &AppState,
    user_id: i64,
    mail: SystemMail,
    vars: Vec<(&'static str, String)>,
) {
    let Ok(Some(user)) = state.iam.get_user(user_id) else {
        return;
    };
    let state = state.clone();
    tokio::spawn(async move {
        state.notify.mail_owner(&user, mail, vars).await;
    });
}
