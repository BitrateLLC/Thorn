use serde::{Deserialize, Serialize};
use thorn_data::entities::SyncLogEntity;

#[derive(Debug, Clone, Serialize)]
pub struct OverviewResponse {
    pub machines_total: usize,
    pub machines_online: usize,
    pub nodes_total: usize,
    pub nodes_enabled: usize,
    pub nodes_running: usize,
    pub nodes_error: usize,
    pub active_conns: u64,
    pub total_up: u64,
    pub total_down: u64,
    pub sqlite_version: String,
    pub migrations_applied: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncLogView {
    pub id: i64,
    pub machine_id: String,
    pub event_type: String,
    pub revision: Option<u64>,
    pub detail: String,
    pub created_at: i64,
}

impl From<SyncLogEntity> for SyncLogView {
    fn from(e: SyncLogEntity) -> Self {
        Self {
            id: e.id,
            machine_id: e.machine_id,
            event_type: e.event_type,
            revision: e.revision,
            detail: e.detail,
            created_at: e.created_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct LogListQuery {
    pub machine_id: Option<String>,
    pub limit: Option<usize>,
}
