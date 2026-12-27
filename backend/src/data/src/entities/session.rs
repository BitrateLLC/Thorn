/// One sign-in of one browser.
#[derive(Debug, Clone)]
pub struct UserSessionEntity {
    pub id: i64,
    pub user_id: i64,
    pub scope: String,
    pub refresh_hash: String,
    /// The refresh token before the current one.
    pub previous_hash: Option<String>,
    pub rotation_key: String,
    pub rotated_at: i64,
    pub expires_at: i64,
    pub last_used_at: i64,
}
