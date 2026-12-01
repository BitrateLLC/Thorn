#[derive(Debug, Clone)]
pub struct UserSessionEntity {
    pub id: i64,
    pub user_id: i64,
    pub token_hash: String,
    pub scope: String,
    pub ip_addr: Option<String>,
    pub user_agent: Option<String>,
    pub expires_at: i64,
    pub last_used_at: i64,
    pub created_at: i64,
}
