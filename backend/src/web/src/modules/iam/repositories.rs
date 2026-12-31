use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::PermissionGrant;
use chrono::Utc;
use std::collections::{BTreeMap, HashMap};
use thorn_data::entities::{
    GroupPermissionGrantEntity, PermissionEntity, PermissionGroupEntity, UserEntity,
    UserSessionEntity,
};
use thorn_data::{Database, SqlRow, SqlTx, SqlValue};

#[derive(Clone)]
pub struct IamRepository {
    conn: Database,
}

impl IamRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    // ---- Permissions ----

    pub fn list_permissions(&self) -> AppResult<Vec<PermissionEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT id, code, name, resource, action, category, description, is_system, created_at
                 FROM permissions
                 ORDER BY category ASC, id ASC",
                &[],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_permission).collect()
    }

    pub fn get_permission(&self, id: i64) -> AppResult<Option<PermissionEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, code, name, resource, action, category, description, is_system, created_at
                 FROM permissions
                 WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_permission).transpose()
    }

    pub fn get_permission_by_code(&self, code: &str) -> AppResult<Option<PermissionEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, code, name, resource, action, category, description, is_system, created_at
                 FROM permissions
                 WHERE code = ?1",
                &[SqlValue::from(code)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_permission).transpose()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_permission(
        &self,
        code: &str,
        name: &str,
        resource: &str,
        action: &str,
        category: &str,
        description: &str,
    ) -> AppResult<PermissionEntity> {
        let now = Utc::now().timestamp();
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO permissions (code, name, resource, action, category, description, is_system, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
                &[
                    SqlValue::from(code),
                    SqlValue::from(name),
                    SqlValue::from(resource),
                    SqlValue::from(action),
                    SqlValue::from(category),
                    SqlValue::from(description),
                    SqlValue::from(now),
                ],
            )
            .map_err(AppError::from_db)?;
        self.get_permission(id)?
            .ok_or_else(|| AppError::internal("created permission missing"))
    }

    pub fn delete_permission(&self, id: i64) -> AppResult<()> {
        let (changes, _) = self
            .conn
            .execute(
                "DELETE FROM permissions WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        if changes == 0 {
            return Err(AppError::not_found(format!("permission #{id} not found")));
        }
        Ok(())
    }

    // ---- Permission Groups ----

    pub fn set_group_admin(&self, id: i64, is_admin: bool) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE permission_groups SET is_admin = ?1 WHERE id = ?2",
                &[SqlValue::from(is_admin), SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn list_groups(&self) -> AppResult<Vec<PermissionGroupEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT id, slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at, register_default
                 FROM permission_groups
                 ORDER BY is_admin DESC, id ASC",
                &[],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_group).collect()
    }

    pub fn get_group(&self, id: i64) -> AppResult<Option<PermissionGroupEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at, register_default
                 FROM permission_groups
                 WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_group).transpose()
    }

    pub fn get_group_by_slug(&self, slug: &str) -> AppResult<Option<PermissionGroupEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at, register_default
                 FROM permission_groups
                 WHERE slug = ?1",
                &[SqlValue::from(slug)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_group).transpose()
    }

    pub fn get_register_group(&self) -> AppResult<Option<PermissionGroupEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at, register_default
                 FROM permission_groups
                 WHERE register_default = 1",
                &[],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_group).transpose()
    }

    /// Moves the mark for the group new users join to `id`, in one statement.
    pub fn set_register_group(&self, id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE permission_groups
                 SET register_default = CASE WHEN id = ?1 THEN 1 ELSE 0 END",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn require_group(&self, id: i64) -> AppResult<PermissionGroupEntity> {
        self.get_group(id)?
            .ok_or_else(|| AppError::not_found(format!("permission group #{id} not found")))
    }

    pub fn list_group_grants(&self, group_id: i64) -> AppResult<Vec<GroupPermissionGrantEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT group_id, permission_code, effect
                 FROM permission_group_permissions
                 WHERE group_id = ?1
                 ORDER BY permission_code ASC",
                &[SqlValue::from(group_id)],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_grant).collect()
    }

    pub fn list_all_grants(&self) -> AppResult<HashMap<i64, Vec<GroupPermissionGrantEntity>>> {
        let rows = self
            .conn
            .query(
                "SELECT group_id, permission_code, effect
                 FROM permission_group_permissions
                 ORDER BY group_id ASC, permission_code ASC",
                &[],
            )
            .map_err(AppError::internal)?;
        let mut map: HashMap<i64, Vec<GroupPermissionGrantEntity>> = HashMap::new();
        for r in rows {
            let g = row_to_grant(r)?;
            map.entry(g.group_id).or_default().push(g);
        }
        Ok(map)
    }

    pub fn count_users_by_group(&self) -> AppResult<HashMap<i64, usize>> {
        let rows = self
            .conn
            .query(
                "SELECT group_id, COUNT(*) FROM users GROUP BY group_id",
                &[],
            )
            .map_err(AppError::internal)?;
        let mut map = HashMap::new();
        for r in rows {
            let gid = r.get_i64(0).map_err(AppError::internal)?;
            let count = r.get_i64(1).map_err(AppError::internal)? as usize;
            map.insert(gid, count);
        }
        Ok(map)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_group(
        &self,
        slug: &str,
        name: &str,
        description: &str,
        is_admin: bool,
        enabled: bool,
        policies_json: &str,
        grants: &[PermissionGrant],
    ) -> AppResult<PermissionGroupEntity> {
        let now = Utc::now().timestamp();
        let group_id = self
            .conn
            .transaction(|tx| {
                let (_, id) = tx.execute(
                    "INSERT INTO permission_groups (
                         slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at
                     )
                     VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?7)",
                    &[
                        SqlValue::from(slug),
                        SqlValue::from(name),
                        SqlValue::from(description),
                        SqlValue::from(is_admin),
                        SqlValue::from(enabled),
                        SqlValue::from(policies_json),
                        SqlValue::from(now),
                    ],
                )?;
                for grant in grants {
                    tx.execute(
                        "INSERT INTO permission_group_permissions (group_id, permission_code, effect)
                         VALUES (?1, ?2, ?3)",
                        &[
                            SqlValue::from(id),
                            SqlValue::from(grant.code.as_str()),
                            SqlValue::from(grant.effect.as_str()),
                        ],
                    )?;
                }
                Ok(id)
            })
            .map_err(AppError::from_db)?;
        self.require_group(group_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_group(
        &self,
        id: i64,
        name: &str,
        description: &str,
        is_admin: bool,
        enabled: bool,
        policies_json: &str,
        grants: &[PermissionGrant],
    ) -> AppResult<PermissionGroupEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                tx.execute(
                    "UPDATE permission_groups
                     SET name = ?1, description = ?2, is_admin = ?3, enabled = ?4, policies_json = ?5, updated_at = ?6
                     WHERE id = ?7",
                    &[
                        SqlValue::from(name),
                        SqlValue::from(description),
                        SqlValue::from(is_admin),
                        SqlValue::from(enabled),
                        SqlValue::from(policies_json),
                        SqlValue::from(now),
                        SqlValue::from(id),
                    ],
                )?;
                tx.execute(
                    "DELETE FROM permission_group_permissions WHERE group_id = ?1",
                    &[SqlValue::from(id)],
                )?;
                for grant in grants {
                    tx.execute(
                        "INSERT INTO permission_group_permissions (group_id, permission_code, effect)
                         VALUES (?1, ?2, ?3)",
                        &[
                            SqlValue::from(id),
                            SqlValue::from(grant.code.as_str()),
                            SqlValue::from(grant.effect.as_str()),
                        ],
                    )?;
                }
                Ok(())
            })
            .map_err(AppError::from_db)?;
        self.require_group(id)
    }

    pub fn delete_group(&self, id: i64) -> AppResult<()> {
        let (changes, _) = self
            .conn
            .execute(
                "DELETE FROM permission_groups WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        if changes == 0 {
            return Err(AppError::not_found(format!(
                "permission group #{id} not found"
            )));
        }
        Ok(())
    }

    // ---- Users ----

    pub fn list_users(&self) -> AppResult<Vec<UserEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT id, username, display_name, email, password_hash, group_id, enabled,
                        remark, last_login_at, last_login_ip, created_at, updated_at, verified_email
                 FROM users
                 ORDER BY id ASC",
                &[],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_user).collect()
    }

    pub fn get_user(&self, id: i64) -> AppResult<Option<UserEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, username, display_name, email, password_hash, group_id, enabled,
                        remark, last_login_at, last_login_ip, created_at, updated_at, verified_email
                 FROM users
                 WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_user).transpose()
    }

    pub fn get_user_by_username(&self, username: &str) -> AppResult<Option<UserEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, username, display_name, email, password_hash, group_id, enabled,
                        remark, last_login_at, last_login_ip, created_at, updated_at, verified_email
                 FROM users
                 WHERE username = ?1",
                &[SqlValue::from(username)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_user).transpose()
    }

    pub fn require_user(&self, id: i64) -> AppResult<UserEntity> {
        self.get_user(id)?
            .ok_or_else(|| AppError::not_found(format!("user #{id} not found")))
    }

    pub fn count_users(&self) -> AppResult<usize> {
        let row = self
            .conn
            .query_one("SELECT COUNT(*) FROM users", &[])
            .map_err(AppError::internal)?;
        Ok(row.map(|r| r.get_i64(0).unwrap_or(0) as usize).unwrap_or(0))
    }

    /// Moves users into `target`, all or nothing. Each source group is listed with its
    /// users; one who left it in the meantime stays where they are. Users who lose access
    /// to the admin console are signed out.
    pub fn move_users(
        &self,
        moves: &[(PermissionGroupEntity, Vec<i64>)],
        target: &PermissionGroupEntity,
    ) -> AppResult<usize> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                let mut moved = 0;
                for (source, users) in moves {
                    if source.is_admin && !target.is_admin {
                        tx.execute_for_ids(
                            "DELETE FROM user_sessions WHERE user_id IN ({ids})",
                            &[],
                            users,
                        )?;
                    }
                    moved += tx.execute_for_ids(
                        "UPDATE users SET group_id = ?1, updated_at = ?2
                         WHERE group_id = ?3 AND id IN ({ids})",
                        &[target.id.into(), now.into(), source.id.into()],
                        users,
                    )?;
                }
                Ok(moved)
            })
            .map_err(AppError::from_db)
    }

    /// Switches accounts on or off, all or nothing, and signs out those switched off. Users
    /// are listed by group; one who left it in the meantime is skipped. Returns how many
    /// changed.
    pub fn set_users_enabled(
        &self,
        by_group: &BTreeMap<i64, Vec<i64>>,
        enabled: bool,
    ) -> AppResult<usize> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                let mut changed = 0;
                for (&group_id, users) in by_group {
                    changed += tx.execute_for_ids(
                        "UPDATE users SET enabled = ?1, updated_at = ?2
                         WHERE group_id = ?3 AND enabled <> ?1 AND id IN ({ids})",
                        &[enabled.into(), now.into(), group_id.into()],
                        users,
                    )?;
                    if !enabled {
                        tx.execute_for_ids(
                            "DELETE FROM user_sessions
                             WHERE user_id IN (
                                 SELECT id FROM users WHERE enabled = 0 AND id IN ({ids})
                             )",
                            &[],
                            users,
                        )?;
                    }
                }
                Ok(changed)
            })
            .map_err(AppError::from_db)
    }

    /// Deletes accounts, all or nothing. Users are listed by group; one who left it in the
    /// meantime is skipped. Returns how many were deleted.
    pub fn delete_users(&self, by_group: &BTreeMap<i64, Vec<i64>>) -> AppResult<usize> {
        self.conn
            .transaction(|tx| {
                let mut deleted = 0;
                for (&group_id, users) in by_group {
                    deleted += delete_users_of_group(tx, group_id, users)?;
                }
                Ok(deleted)
            })
            .map_err(AppError::from_db)
    }

    pub fn count_enabled_admin_users(&self) -> AppResult<usize> {
        let row = self
            .conn
            .query_one(
                "SELECT COUNT(*)
                 FROM users u
                 JOIN permission_groups g ON g.id = u.group_id
                 WHERE u.enabled = 1 AND g.enabled = 1 AND g.is_admin = 1",
                &[],
            )
            .map_err(AppError::internal)?;
        Ok(row.map(|r| r.get_i64(0).unwrap_or(0) as usize).unwrap_or(0))
    }

    pub fn count_enabled_admin_users_excluding_group(
        &self,
        excluded_group_id: i64,
    ) -> AppResult<usize> {
        let row = self
            .conn
            .query_one(
                "SELECT COUNT(*)
                 FROM users u
                 JOIN permission_groups g ON g.id = u.group_id
                 WHERE u.enabled = 1 AND g.enabled = 1 AND g.is_admin = 1 AND g.id != ?1",
                &[SqlValue::from(excluded_group_id)],
            )
            .map_err(AppError::internal)?;
        Ok(row.map(|r| r.get_i64(0).unwrap_or(0) as usize).unwrap_or(0))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_user(
        &self,
        username: &str,
        display_name: &str,
        email: &str,
        password_hash: &str,
        group_id: i64,
        enabled: bool,
        remark: &str,
    ) -> AppResult<UserEntity> {
        let now = Utc::now().timestamp();
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO users (
                     username, display_name, email, password_hash, group_id, enabled, remark, created_at, updated_at
                 )
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                &[
                    SqlValue::from(username),
                    SqlValue::from(display_name),
                    SqlValue::from(email),
                    SqlValue::from(password_hash),
                    SqlValue::from(group_id),
                    SqlValue::from(enabled),
                    SqlValue::from(remark),
                    SqlValue::from(now),
                ],
            )
            .map_err(AppError::from_db)?;
        self.require_user(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_user(
        &self,
        id: i64,
        display_name: &str,
        email: &str,
        group_id: i64,
        enabled: bool,
        remark: &str,
        password_hash: Option<&str>,
    ) -> AppResult<UserEntity> {
        let now = Utc::now().timestamp();
        if let Some(hash) = password_hash {
            self.conn
                .execute(
                    "UPDATE users
                     SET display_name = ?1, email = ?2, group_id = ?3, enabled = ?4, remark = ?5,
                         password_hash = ?6, updated_at = ?7
                     WHERE id = ?8",
                    &[
                        SqlValue::from(display_name),
                        SqlValue::from(email),
                        SqlValue::from(group_id),
                        SqlValue::from(enabled),
                        SqlValue::from(remark),
                        SqlValue::from(hash),
                        SqlValue::from(now),
                        SqlValue::from(id),
                    ],
                )
                .map_err(AppError::internal)?;
        } else {
            self.conn
                .execute(
                    "UPDATE users
                     SET display_name = ?1, email = ?2, group_id = ?3, enabled = ?4, remark = ?5, updated_at = ?6
                     WHERE id = ?7",
                    &[
                        SqlValue::from(display_name),
                        SqlValue::from(email),
                        SqlValue::from(group_id),
                        SqlValue::from(enabled),
                        SqlValue::from(remark),
                        SqlValue::from(now),
                        SqlValue::from(id),
                    ],
                )
                .map_err(AppError::internal)?;
        }
        self.require_user(id)
    }

    pub fn update_profile(
        &self,
        id: i64,
        display_name: &str,
        email: &str,
        password_hash: Option<&str>,
    ) -> AppResult<UserEntity> {
        let now = Utc::now().timestamp();
        if let Some(hash) = password_hash {
            self.conn
                .execute(
                    "UPDATE users SET display_name = ?1, email = ?2, password_hash = ?3, updated_at = ?4 WHERE id = ?5",
                    &[
                        SqlValue::from(display_name),
                        SqlValue::from(email),
                        SqlValue::from(hash),
                        SqlValue::from(now),
                        SqlValue::from(id),
                    ],
                )
                .map_err(AppError::internal)?;
        } else {
            self.conn
                .execute(
                    "UPDATE users SET display_name = ?1, email = ?2, updated_at = ?3 WHERE id = ?4",
                    &[
                        SqlValue::from(display_name),
                        SqlValue::from(email),
                        SqlValue::from(now),
                        SqlValue::from(id),
                    ],
                )
                .map_err(AppError::internal)?;
        }
        self.require_user(id)
    }

    /// Enabled and disabled accounts whose email matches, ignoring case.
    pub fn get_users_by_email(&self, email: &str) -> AppResult<Vec<UserEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT id, username, display_name, email, password_hash, group_id, enabled,
                        remark, last_login_at, last_login_ip, created_at, updated_at, verified_email
                 FROM users
                 WHERE email != '' AND lower(email) = lower(?1)
                 ORDER BY id ASC",
                &[SqlValue::from(email.trim())],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_user).collect()
    }

    /// Whether another account already uses this email.
    pub fn email_in_use(&self, email: &str, except_user: Option<i64>) -> AppResult<bool> {
        Ok(self
            .get_users_by_email(email)?
            .iter()
            .any(|u| Some(u.id) != except_user))
    }

    pub fn set_password(&self, id: i64, password_hash: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE users SET password_hash = ?1, updated_at = ?2 WHERE id = ?3",
                &[
                    SqlValue::from(password_hash),
                    SqlValue::from(Utc::now().timestamp()),
                    SqlValue::from(id),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    /// Records that the user has proven `email` is theirs, if it is still their address.
    pub fn mark_email_verified(&self, id: i64, email: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE users SET verified_email = lower(?2)
                 WHERE id = ?1 AND email <> '' AND lower(email) = lower(?2)",
                &[SqlValue::from(id), SqlValue::from(email.trim())],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    // ---- Email verification codes ----

    #[allow(clippy::too_many_arguments)]
    pub fn insert_email_code(
        &self,
        purpose: &str,
        email: &str,
        user_id: Option<i64>,
        code_hash: &str,
        client_ip: &str,
        created_at: i64,
        expires_at: i64,
    ) -> AppResult<i64> {
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO email_codes (purpose, email, user_id, code_hash, client_ip, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                &[
                    SqlValue::from(purpose),
                    SqlValue::from(email),
                    SqlValue::from(user_id),
                    SqlValue::from(code_hash),
                    SqlValue::from(client_ip),
                    SqlValue::from(created_at),
                    SqlValue::from(expires_at),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(id)
    }

    pub fn delete_email_code(&self, id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM email_codes WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    /// When the last code for this purpose and address was sent.
    pub fn last_email_code_at(&self, purpose: &str, email: &str) -> AppResult<Option<i64>> {
        let row = self
            .conn
            .query_one(
                "SELECT MAX(created_at) FROM email_codes WHERE purpose = ?1 AND email = ?2",
                &[SqlValue::from(purpose), SqlValue::from(email)],
            )
            .map_err(AppError::internal)?;
        Ok(match row {
            Some(r) => r.get_opt_i64(0).map_err(AppError::internal)?,
            None => None,
        })
    }

    pub fn count_email_codes_to(&self, email: &str, since: i64) -> AppResult<i64> {
        self.count_codes("email = ?1", email, since)
    }

    pub fn count_email_codes_from(&self, client_ip: &str, since: i64) -> AppResult<i64> {
        self.count_codes("client_ip = ?1", client_ip, since)
    }

    fn count_codes(&self, filter: &str, value: &str, since: i64) -> AppResult<i64> {
        let row = self
            .conn
            .query_one(
                &format!("SELECT COUNT(*) FROM email_codes WHERE {filter} AND created_at >= ?2"),
                &[SqlValue::from(value), SqlValue::from(since)],
            )
            .map_err(AppError::internal)?;
        match row {
            Some(r) => r.get_i64(0).map_err(AppError::internal),
            None => Ok(0),
        }
    }

    /// The newest code sent for this purpose, address and account.
    pub fn latest_email_code(
        &self,
        purpose: &str,
        email: &str,
        user_id: Option<i64>,
    ) -> AppResult<Option<EmailCodeRow>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, code_hash, attempts, expires_at, consumed_at
                 FROM email_codes
                 WHERE purpose = ?1 AND email = ?2 AND COALESCE(user_id, 0) = ?3 AND code_hash != ''
                 ORDER BY created_at DESC, id DESC
                 LIMIT 1",
                &[
                    SqlValue::from(purpose),
                    SqlValue::from(email),
                    SqlValue::from(user_id.unwrap_or(0)),
                ],
            )
            .map_err(AppError::internal)?;
        row.map(|r| -> AppResult<EmailCodeRow> {
            Ok(EmailCodeRow {
                id: r.get_i64(0).map_err(AppError::internal)?,
                code_hash: r.get_string(1).map_err(AppError::internal)?,
                attempts: r.get_i64(2).map_err(AppError::internal)?,
                expires_at: r.get_i64(3).map_err(AppError::internal)?,
                consumed: r.get_opt_i64(4).map_err(AppError::internal)?.is_some(),
            })
        })
        .transpose()
    }

    /// Counts a guess at a code. False when it has had `max` already.
    pub fn count_email_code_attempt(&self, id: i64, max: i64) -> AppResult<bool> {
        let (changed, _) = self
            .conn
            .execute(
                "UPDATE email_codes SET attempts = attempts + 1 WHERE id = ?1 AND attempts < ?2",
                &[SqlValue::from(id), SqlValue::from(max)],
            )
            .map_err(AppError::internal)?;
        Ok(changed > 0)
    }

    /// Marks a code used. Returns false when another request used it first.
    pub fn consume_email_code(&self, id: i64, now: i64) -> AppResult<bool> {
        let (changes, _) = self
            .conn
            .execute(
                "UPDATE email_codes SET consumed_at = ?1 WHERE id = ?2 AND consumed_at IS NULL",
                &[SqlValue::from(now), SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        Ok(changes > 0)
    }

    /// Drops codes that expired more than a day ago.
    pub fn purge_email_codes(&self, before: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM email_codes WHERE expires_at < ?1",
                &[SqlValue::from(before)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn record_login(&self, id: i64, ip: Option<&str>) -> AppResult<()> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "UPDATE users SET last_login_at = ?1, last_login_ip = ?2 WHERE id = ?3",
                &[SqlValue::from(now), SqlValue::from(ip), SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete_user(&self, id: i64) -> AppResult<()> {
        let group_id = self.require_user(id)?.group_id;
        match self.delete_users(&BTreeMap::from([(group_id, vec![id])]))? {
            0 => Err(AppError::not_found(format!("user #{id} not found"))),
            _ => Ok(()),
        }
    }

    // ---- Sessions ----

    /// Returns the id of the new session.
    pub fn create_session(&self, new: &NewSession<'_>) -> AppResult<i64> {
        let now = Utc::now().timestamp();
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO user_sessions (user_id, scope, family_hash, refresh_hash, rotation_key, rotated_at,
                                            ip_addr, user_agent, expires_at, last_used_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?6, ?6)",
                &[
                    SqlValue::from(new.user_id),
                    SqlValue::from(new.scope),
                    SqlValue::from(new.family_hash),
                    SqlValue::from(new.refresh_hash),
                    SqlValue::from(new.rotation_key),
                    SqlValue::from(now),
                    SqlValue::from(new.ip_addr),
                    SqlValue::from(new.user_agent),
                    SqlValue::from(new.expires_at),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(id)
    }

    pub fn get_session_by_family(&self, family_hash: &str) -> AppResult<Option<UserSessionEntity>> {
        let row = self
            .conn
            .query_one(
                &format!("SELECT {SESSION_COLUMNS} FROM user_sessions s WHERE s.family_hash = ?1"),
                &[SqlValue::from(family_hash)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_session).transpose()
    }

    /// When the user signed in to this session; refreshing it does not change that.
    pub fn session_started_at(&self, id: i64) -> AppResult<Option<i64>> {
        let row = self
            .conn
            .query_one(
                "SELECT created_at FROM user_sessions WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(|r| r.get_i64(0).map_err(AppError::internal))
            .transpose()
    }

    /// For when an account is handed back to its owner: whoever had it may have added one.
    pub fn delete_passkeys_for_user(&self, user_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_passkeys WHERE user_id = ?1",
                &[SqlValue::from(user_id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn session_exists(&self, id: i64) -> AppResult<bool> {
        let row = self
            .conn
            .query_one(
                "SELECT 1 FROM user_sessions WHERE id = ?1 AND expires_at > ?2",
                &[SqlValue::from(id), SqlValue::from(Utc::now().timestamp())],
            )
            .map_err(AppError::internal)?;
        Ok(row.is_some())
    }

    /// The session an access token belongs to, unless either has expired.
    pub fn get_session_by_access_token(
        &self,
        token_hash: &str,
        now: i64,
    ) -> AppResult<Option<UserSessionEntity>> {
        let row = self
            .conn
            .query_one(
                &format!(
                    "SELECT {SESSION_COLUMNS} FROM user_access_tokens t
                     JOIN user_sessions s ON s.id = t.session_id
                     WHERE t.token_hash = ?1 AND t.expires_at > ?2 AND s.expires_at > ?2"
                ),
                &[SqlValue::from(token_hash), SqlValue::from(now)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_session).transpose()
    }

    /// Replaces the refresh token `current`. False if it is no longer the current one.
    pub fn rotate_refresh_token(
        &self,
        session_id: i64,
        current: &str,
        next: &str,
        now: i64,
        expires_at: i64,
    ) -> AppResult<bool> {
        let (changed, _) = self
            .conn
            .execute(
                "UPDATE user_sessions
                 SET refresh_hash = ?3, previous_hash = ?2, rotated_at = ?4, last_used_at = ?4, expires_at = ?5
                 WHERE id = ?1 AND refresh_hash = ?2",
                &[
                    SqlValue::from(session_id),
                    SqlValue::from(current),
                    SqlValue::from(next),
                    SqlValue::from(now),
                    SqlValue::from(expires_at),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(changed > 0)
    }

    pub fn add_access_token(
        &self,
        session_id: i64,
        token_hash: &str,
        expires_at: i64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO user_access_tokens (session_id, token_hash, expires_at) VALUES (?1, ?2, ?3)",
                &[
                    SqlValue::from(session_id),
                    SqlValue::from(token_hash),
                    SqlValue::from(expires_at),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn touch_session(&self, id: i64, now: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE user_sessions SET last_used_at = ?1 WHERE id = ?2",
                &[SqlValue::from(now), SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete_session(&self, id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_sessions WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete_sessions_for_user(&self, user_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_sessions WHERE user_id = ?1",
                &[SqlValue::from(user_id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete_other_sessions_for_user(&self, user_id: i64, keep_session: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_sessions WHERE user_id = ?1 AND id != ?2",
                &[SqlValue::from(user_id), SqlValue::from(keep_session)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete_sessions_for_group(&self, group_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_sessions
                 WHERE user_id IN (SELECT id FROM users WHERE group_id = ?1)",
                &[SqlValue::from(group_id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete_admin_sessions_for_group(&self, group_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_sessions
                 WHERE scope = 'admin'
                   AND user_id IN (SELECT id FROM users WHERE group_id = ?1)",
                &[SqlValue::from(group_id)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn purge_expired_sessions(&self, now: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_sessions WHERE expires_at <= ?1",
                &[SqlValue::from(now)],
            )
            .map_err(AppError::internal)?;
        self.conn
            .execute(
                "DELETE FROM user_access_tokens WHERE expires_at <= ?1",
                &[SqlValue::from(now)],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }
}

/// Deletes those of `users` that are in the group. Their orders stay, with the name of the
/// buyer on them; those not paid yet are cancelled.
fn delete_users_of_group(tx: &SqlTx<'_>, group_id: i64, users: &[i64]) -> Result<usize, String> {
    tx.execute_for_ids(
        "UPDATE sub_orders
         SET username = (SELECT u.username FROM users u WHERE u.id = sub_orders.user_id),
             updated_at = CASE WHEN status = 'pending' THEN ?2 ELSE updated_at END,
             status = CASE WHEN status = 'pending' THEN 'cancelled' ELSE status END
         WHERE user_id IN (SELECT id FROM users WHERE group_id = ?1 AND id IN ({ids}))",
        &[group_id.into(), Utc::now().timestamp().into()],
        users,
    )?;
    tx.execute_for_ids(
        "DELETE FROM users WHERE group_id = ?1 AND id IN ({ids})",
        &[group_id.into()],
        users,
    )
}

fn row_to_permission(r: SqlRow) -> AppResult<PermissionEntity> {
    Ok(PermissionEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        code: r.get_string(1).map_err(AppError::internal)?,
        name: r.get_string(2).map_err(AppError::internal)?,
        resource: r.get_string(3).map_err(AppError::internal)?,
        action: r.get_string(4).map_err(AppError::internal)?,
        category: r.get_string(5).map_err(AppError::internal)?,
        description: r.get_string(6).map_err(AppError::internal)?,
        is_system: r.get_i64(7).map_err(AppError::internal)? != 0,
        created_at: r.get_i64(8).map_err(AppError::internal)?,
    })
}

fn row_to_group(r: SqlRow) -> AppResult<PermissionGroupEntity> {
    Ok(PermissionGroupEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        slug: r.get_string(1).map_err(AppError::internal)?,
        name: r.get_string(2).map_err(AppError::internal)?,
        description: r.get_string(3).map_err(AppError::internal)?,
        is_admin: r.get_i64(4).map_err(AppError::internal)? != 0,
        is_system: r.get_i64(5).map_err(AppError::internal)? != 0,
        enabled: r.get_i64(6).map_err(AppError::internal)? != 0,
        policies_json: r.get_string(7).map_err(AppError::internal)?,
        created_at: r.get_i64(8).map_err(AppError::internal)?,
        updated_at: r.get_i64(9).map_err(AppError::internal)?,
        register_default: r.get_i64(10).map_err(AppError::internal)? != 0,
    })
}

fn row_to_grant(r: SqlRow) -> AppResult<GroupPermissionGrantEntity> {
    Ok(GroupPermissionGrantEntity {
        group_id: r.get_i64(0).map_err(AppError::internal)?,
        permission_code: r.get_string(1).map_err(AppError::internal)?,
        effect: r.get_string(2).map_err(AppError::internal)?,
    })
}

/// A stored verification code, as read back for checking.
pub struct EmailCodeRow {
    pub id: i64,
    pub code_hash: String,
    pub attempts: i64,
    pub expires_at: i64,
    pub consumed: bool,
}

fn row_to_user(r: SqlRow) -> AppResult<UserEntity> {
    let email = r.get_string(3).map_err(AppError::internal)?;
    let verified = r.get_string(12).map_err(AppError::internal)?;
    Ok(UserEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        username: r.get_string(1).map_err(AppError::internal)?,
        display_name: r.get_string(2).map_err(AppError::internal)?,
        email_verified: !email.is_empty() && email.eq_ignore_ascii_case(&verified),
        email,
        password_hash: r.get_string(4).map_err(AppError::internal)?,
        group_id: r.get_i64(5).map_err(AppError::internal)?,
        enabled: r.get_i64(6).map_err(AppError::internal)? != 0,
        remark: r.get_string(7).map_err(AppError::internal)?,
        last_login_at: r.get_opt_i64(8).map_err(AppError::internal)?,
        last_login_ip: r.get_opt_string(9).map_err(AppError::internal)?,
        created_at: r.get_i64(10).map_err(AppError::internal)?,
        updated_at: r.get_i64(11).map_err(AppError::internal)?,
    })
}

/// What a new session starts with.
pub struct NewSession<'a> {
    pub user_id: i64,
    pub scope: &'a str,
    pub family_hash: &'a str,
    pub refresh_hash: &'a str,
    pub rotation_key: &'a str,
    pub ip_addr: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    pub expires_at: i64,
}

/// The columns [`row_to_session`] reads, of `user_sessions s`.
const SESSION_COLUMNS: &str =
    "s.id, s.user_id, s.scope, s.refresh_hash, s.previous_hash, s.rotation_key,
    s.rotated_at, s.expires_at, s.last_used_at";

fn row_to_session(r: SqlRow) -> AppResult<UserSessionEntity> {
    Ok(UserSessionEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        user_id: r.get_i64(1).map_err(AppError::internal)?,
        scope: r.get_string(2).map_err(AppError::internal)?,
        refresh_hash: r.get_string(3).map_err(AppError::internal)?,
        previous_hash: r.get_opt_string(4).map_err(AppError::internal)?,
        rotation_key: r.get_string(5).map_err(AppError::internal)?,
        rotated_at: r.get_i64(6).map_err(AppError::internal)?,
        expires_at: r.get_i64(7).map_err(AppError::internal)?,
        last_used_at: r.get_i64(8).map_err(AppError::internal)?,
    })
}
