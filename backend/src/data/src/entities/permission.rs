#[derive(Debug, Clone)]
pub struct PermissionEntity {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub resource: String,
    pub action: String,
    pub category: String,
    pub description: String,
    pub is_system: bool,
    pub created_at: i64,
}
