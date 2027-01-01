//! Work for a cluster that belongs to no instance: making and deleting templates, and clearing
//! what machines left behind that the panel does not know.

use super::contracts::{BuildTemplateReq, ChoreView};
use super::entities::*;
use super::{Idc, jobs, now};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::generate_uuid_v4;
use crate::shared::tx::{Cols, Entity, Tx, json};
use thorn_idc_protocol::{self as protocol, Action, Job, JobState, PanelMessage};

/// As the agent knows the instance of a template.
const TEMPLATE: &str = "template";
const SHOWN: i64 = 20;

struct Chore {
    id: i64,
    uid: String,
    cluster_id: i64,
    vmid: i64,
    instance: String,
    action: Option<String>,
    view: ChoreView,
}

impl Entity for Chore {
    const SELECT: &'static str = "id, uid, cluster_id, vmid, instance, action_json, kind, title,
        state, step, percent, error, actor, created_at, finished_at FROM idc.chores";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        let id = c.int()?;
        Ok(Self {
            id,
            uid: c.text()?,
            cluster_id: c.int()?,
            vmid: c.int()?,
            instance: c.text()?,
            action: c.opt_text()?,
            view: ChoreView {
                id,
                kind: c.text()?,
                title: c.text()?,
                state: c.text()?,
                step: c.text()?,
                percent: c.opt_int()?,
                error: c.text()?,
                actor: c.text()?,
                created_at: c.int()?,
                finished_at: c.opt_int()?,
            },
        })
    }
}

/// A piece of work to write down.
pub(super) struct NewChore<'a> {
    pub cluster_id: i64,
    pub vmid: i64,
    pub instance: &'a str,
    pub title: &'a str,
    pub action: &'a Action,
    pub actor: &'a str,
}

/// Call [`Idc::push_chores`] after the transaction.
pub(super) fn queue(tx: &Tx<'_>, new: &NewChore<'_>) -> AppResult<()> {
    let kind = jobs::kind_of(new.action);
    let open = tx.count(
        "SELECT COUNT(*) FROM idc.chores
         WHERE cluster_id = ?1 AND kind = ?2 AND title = ?3 AND state = 'open'",
        &[
            new.cluster_id.into(),
            kind.as_str().into(),
            new.title.into(),
        ],
    )?;
    if open > 0 {
        return Err(AppError::conflict("这件事正在进行，请等它完成"));
    }
    tx.insert(
        "INSERT INTO idc.chores (uid, cluster_id, vmid, instance, kind, title, action_json,
             state, actor, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'open', ?8, ?9)",
        &[
            generate_uuid_v4().into(),
            new.cluster_id.into(),
            new.vmid.into(),
            new.instance.into(),
            kind.into(),
            new.title.into(),
            json(new.action),
            new.actor.into(),
            now().into(),
        ],
    )?;
    Ok(())
}

/// Writes down that something did not work out which left nothing else to show that.
pub(super) fn note_failure(
    tx: &Tx<'_>,
    job: &JobRow,
    instance: &Instance,
    error: &str,
) -> AppResult<()> {
    tx.insert(
        "INSERT INTO idc.chores (uid, cluster_id, vmid, instance, kind, title, state, error,
             actor, created_at, finished_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'failed', ?7, ?8, ?9, ?10)",
        &[
            generate_uuid_v4().into(),
            instance.cluster_id.into(),
            instance.vmid.unwrap_or(0).into(),
            instance.id.as_str().into(),
            job.kind.as_str().into(),
            instance.name.as_str().into(),
            error.into(),
            job.actor.as_str().into(),
            job.created_at.into(),
            now().into(),
        ],
    )?;
    Ok(())
}

impl Idc {
    pub fn chores(&self, cluster_id: i64) -> AppResult<Vec<ChoreView>> {
        self.tx(|tx| {
            require_cluster(tx, cluster_id)?;
            let list: Vec<Chore> = tx.list(
                "WHERE cluster_id = ?1 ORDER BY id DESC LIMIT ?2",
                &[cluster_id.into(), SHOWN.into()],
            )?;
            Ok(list.into_iter().map(|c| c.view).collect())
        })
    }

    /// Sends all that is open. The agent knows each by its id, so twice does no harm.
    pub(super) fn push_chores(&self, cluster_id: i64) -> AppResult<()> {
        let open: Vec<Chore> = self.tx(|tx| {
            tx.list(
                "WHERE cluster_id = ?1 AND state = 'open' ORDER BY id",
                &[cluster_id.into()],
            )
        })?;
        for chore in open {
            let action = chore.action.as_deref().unwrap_or_default();
            let action = serde_json::from_str(action).map_err(|e| {
                AppError::internal(format!("stored chore {} is invalid: {e}", chore.id))
            })?;
            let job = Job {
                id: chore.uid,
                instance: chore.instance,
                vmid: chore.vmid as u32,
                action,
            };
            self.hub
                .send(chore.cluster_id, PanelMessage::Job(Box::new(job)));
        }
        Ok(())
    }
}

/// Writes down what an agent says about such work, if it is one of these.
pub(super) fn update(
    state: &AppState,
    cluster_id: i64,
    uid: &str,
    update: &JobState,
) -> AppResult<()> {
    let found = state.idc.tx(|tx| {
        let chore: Option<Chore> = tx.one(
            "WHERE uid = ?1 AND cluster_id = ?2 AND state = 'open'",
            &[uid.into(), cluster_id.into()],
        )?;
        let Some(chore) = chore else { return Ok(false) };
        let end = |outcome: &str, error: &str| {
            tx.run(
                "UPDATE idc.chores SET state = ?2, step = '', percent = NULL, error = ?3,
                     action_json = NULL, finished_at = ?4 WHERE id = ?1",
                &[chore.id.into(), outcome.into(), error.into(), now().into()],
            )
        };
        match update {
            JobState::Running { step, percent } => tx.run(
                "UPDATE idc.chores SET step = ?2, percent = ?3 WHERE id = ?1",
                &[
                    chore.id.into(),
                    jobs::name_of(step).into(),
                    percent.map(i64::from).into(),
                ],
            )?,
            JobState::Succeeded { result } => {
                if let Some(Action::BuildTemplate { system, .. }) = chore
                    .action
                    .as_deref()
                    .and_then(|a| serde_json::from_str(a).ok())
                {
                    offer(tx, &system)?;
                }
                end("succeeded", result.warning.as_deref().unwrap_or_default())?
            }
            JobState::Failed { error } => end("failed", &error.message)?,
        };
        Ok(true)
    })?;
    if found {
        state.idc.changed(None);
    }
    Ok(())
}

// ---- Templates ----

/// A new template is of no use without an image that is made from it.
fn offer(tx: &Tx<'_>, system: &str) -> AppResult<()> {
    const LEAST_GB: i64 = 10;
    let known = tx.count(
        "SELECT COUNT(*) FROM idc.images WHERE template = ?1 AND container = 0",
        &[system.into()],
    )?;
    if known > 0 {
        return Ok(());
    }
    tx.insert(
        "INSERT INTO idc.images (name, template, login, min_disk_gb, enabled, container, windows,
             created_at, updated_at, sort_order)
         VALUES (?1, ?2, 'root', ?3, 1, 0, 0, ?4, ?4,
                 (SELECT COALESCE(MAX(sort_order), 0) + 1 FROM idc.images))",
        &[
            title_of(system).into(),
            system.into(),
            LEAST_GB.into(),
            now().into(),
        ],
    )?;
    Ok(())
}

/// `Debian 12` for `debian-12`.
fn title_of(system: &str) -> String {
    let (name, version) = system.rsplit_once('-').unwrap_or((system, ""));
    let name = match name {
        "debian" => "Debian",
        "ubuntu" => "Ubuntu",
        "almalinux" => "AlmaLinux",
        "rocky" => "Rocky Linux",
        other => other,
    };
    format!("{name} {version}").trim_end().to_string()
}

fn able(tx: &Tx<'_>, cluster_id: i64) -> AppResult<Cluster> {
    let cluster = require_cluster(tx, cluster_id)?;
    if !cluster.can(protocol::TEMPLATES) {
        return Err(AppError::conflict(
            "机房的 Orris 版本太旧，或所在节点不是 amd64，不能制作模板",
        ));
    }
    Ok(cluster)
}

fn start(state: &AppState, cluster_id: i64) -> AppResult<()> {
    state.idc.push_chores(cluster_id)?;
    state.idc.changed(None);
    Ok(())
}

pub fn build_template(
    state: &AppState,
    cluster_id: i64,
    req: &BuildTemplateReq,
    actor: &str,
) -> AppResult<()> {
    state.idc.tx(|tx| {
        let cluster = able(tx, cluster_id)?;
        let offered = &cluster.inventory;
        if !offered.systems.contains(&req.system) {
            return Err(AppError::bad_request("Orris 不会制作这个系统的模板"));
        }
        let here = |s: &protocol::Storage| {
            s.name == req.storage
                && (s.shared || offered.home.as_ref().is_none_or(|home| s.node == *home))
        };
        if !offered.storages.iter().any(here) {
            return Err(AppError::bad_request("Orris 所在的节点上没有这个存储"));
        }
        tx.run(
            "UPDATE idc.clusters SET next_vmid = next_vmid + 1 WHERE id = ?1",
            &[cluster_id.into()],
        )?;
        let action = Action::BuildTemplate {
            system: req.system.clone(),
            storage: req.storage.clone(),
        };
        let chore = NewChore {
            cluster_id,
            vmid: cluster.next_vmid,
            instance: TEMPLATE,
            title: &req.system,
            action: &action,
            actor,
        };
        queue(tx, &chore)
    })?;
    start(state, cluster_id)
}

pub fn delete_template(state: &AppState, cluster_id: i64, vmid: u32, actor: &str) -> AppResult<()> {
    state.idc.tx(|tx| {
        let cluster = able(tx, cluster_id)?;
        let mut templates = cluster.inventory.templates.iter();
        let template = templates
            .find(|t| t.vmid == vmid)
            .ok_or_else(|| AppError::not_found("模板不存在"))?;
        if !template.ours {
            return Err(AppError::conflict(
                "这个模板不是 Orris 做的，请到 PVE 里删除",
            ));
        }
        let chore = NewChore {
            cluster_id,
            vmid: vmid.into(),
            instance: TEMPLATE,
            title: &format!("{}（{vmid}）", template.name),
            action: &Action::DeleteTemplate,
            actor,
        };
        queue(tx, &chore)
    })?;
    start(state, cluster_id)
}
