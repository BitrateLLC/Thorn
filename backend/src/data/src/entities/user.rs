#[derive(Debug, Clone)]
pub struct UserEntity {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub email: String,
    /// The user has proven this address is theirs.
    pub email_verified: bool,
    pub password_hash: String,
    pub group_id: i64,
    pub enabled: bool,
    pub remark: String,
    pub last_login_at: Option<i64>,
    pub last_login_ip: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}
