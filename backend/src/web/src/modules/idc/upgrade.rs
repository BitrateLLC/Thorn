//! Replacing the agents by newer ones. An agent only passes the wish on to the host, which
//! fetches the release and restarts it; the new one says its version when it is back.

use super::contracts::UpgradeState;
use super::entities::*;
use super::{Idc, now};
use crate::modules::upgrades::releases::{Releases, is_outdated};
use crate::shared::errors::{AppError, AppResult};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use thorn_idc_protocol::{self as protocol, PanelMessage};

const LATEST_URL: &str = "https://github.com/BitrateLLC/Orris/releases/latest";
const PATIENCE_SECS: i64 = 600;

#[derive(Clone)]
pub struct AgentReleases {
    releases: Releases,
    /// By cluster: the version asked for, and when.
    under_way: Arc<Mutex<HashMap<i64, (String, i64)>>>,
}

impl Default for AgentReleases {
    fn default() -> Self {
        Self::at(LATEST_URL)
    }
}

impl AgentReleases {
    pub fn at(url: &str) -> Self {
        Self {
            releases: Releases::new(url),
            under_way: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<i64, (String, i64)>> {
        self.under_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// An agent said which version it is.
    pub(super) fn arrived(&self, cluster_id: i64, version: &str) {
        let mut under_way = self.lock();
        let same = |wanted: &str| wanted.trim_start_matches('v') == version;
        if under_way.get(&cluster_id).is_some_and(|(v, _)| same(v)) {
            under_way.remove(&cluster_id);
        }
    }
}

impl Idc {
    /// The newest release, if the agent of this cluster is older.
    pub(super) fn update_for(&self, cluster: &Cluster) -> Option<String> {
        let latest = self.agents.releases.current(&self.live).latest?;
        let installed = cluster.agent_version.as_deref()?;
        is_outdated(installed, &latest).then_some(latest)
    }

    pub(super) fn upgrade_state(&self, cluster_id: i64) -> Option<UpgradeState> {
        let under_way = self.agents.lock();
        let (version, since) = under_way.get(&cluster_id)?;
        Some(UpgradeState {
            version: version.clone(),
            stuck: now() - since > PATIENCE_SECS,
        })
    }

    /// Looks for a newer release now.
    pub async fn check_releases(&self) -> AppResult<()> {
        let checked = self.agents.releases.refresh().await;
        self.changed(None);
        match checked.error {
            Some(error) => Err(AppError::conflict(format!(
                "查不到 Orris 的新版本：{error}"
            ))),
            None => Ok(()),
        }
    }

    pub fn upgrade_agent(&self, cluster_id: i64) -> AppResult<()> {
        let cluster = self.tx(|tx| require_cluster(tx, cluster_id))?;
        let Some(version) = self.update_for(&cluster) else {
            return Err(AppError::conflict("已经是最新版本"));
        };
        if !cluster.can(protocol::UPGRADE) {
            return Err(AppError::conflict(
                "这个版本的 Orris 还不能从面板升级，请先在 PVE 上手动升级一次",
            ));
        }
        if !self.hub.is_online(cluster_id) {
            return Err(AppError::conflict("Orris 不在线"));
        }
        let entry = (version.clone(), now());
        self.agents.lock().insert(cluster_id, entry);
        self.hub.send(cluster_id, PanelMessage::Upgrade { version });
        self.changed(None);
        Ok(())
    }
}
