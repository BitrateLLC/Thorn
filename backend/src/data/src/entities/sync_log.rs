#[derive(Debug, Clone)]
pub struct SyncLogEntity {
    pub id: i64,
    pub machine_id: String,
    pub event_type: String,
    pub revision: Option<u64>,
    pub detail: String,
    pub created_at: i64,
}
