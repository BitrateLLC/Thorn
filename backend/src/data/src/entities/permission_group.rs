#[derive(Debug, Clone)]
pub struct PermissionGroupEntity {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub is_admin: bool,
    pub is_system: bool,
    pub enabled: bool,
    pub policies_json: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// Whether people who sign themselves up join this group.
    pub register_default: bool,
}

#[derive(Debug, Clone)]
pub struct GroupPermissionGrantEntity {
    pub group_id: i64,
    pub permission_code: String,
    pub effect: String,
}
