use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::PermissionGrant;
use chrono::Utc;
use std::collections::HashMap;
use thorn_data::entities::{
    GroupPermissionGrantEntity, PermissionEntity, PermissionGroupEntity, UserEntity,
    UserSessionEntity,
};
use thorn_data::{SqlRow, SqlValue, SqliteConnection};

#[derive(Clone)]
pub struct IamRepository {
    conn: SqliteConnection,
}

impl IamRepository {
    pub fn new(conn: SqliteConnection) -> Self {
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

    pub fn list_groups(&self) -> AppResult<Vec<PermissionGroupEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT id, slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at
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
                "SELECT id, slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at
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
                "SELECT id, slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at
                 FROM permission_groups
                 WHERE slug = ?1",
                &[SqlValue::from(slug)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_group).transpose()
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
            .query("SELECT group_id, COUNT(*) FROM users GROUP BY group_id", &[])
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
            return Err(AppError::not_found(format!("permission group #{id} not found")));
        }
        Ok(())
    }

    // ---- Users ----

    pub fn list_users(&self) -> AppResult<Vec<UserEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT id, username, display_name, email, password_hash, group_id, enabled,
                        remark, last_login_at, last_login_ip, created_at, updated_at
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
                        remark, last_login_at, last_login_ip, created_at, updated_at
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
                        remark, last_login_at, last_login_ip, created_at, updated_at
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
        Ok(row
            .map(|r| r.get_i64(0).unwrap_or(0) as usize)
            .unwrap_or(0))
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
        Ok(row
            .map(|r| r.get_i64(0).unwrap_or(0) as usize)
            .unwrap_or(0))
    }

    pub fn count_enabled_admin_users_excluding_group(&self, excluded_group_id: i64) -> AppResult<usize> {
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
        Ok(row
            .map(|r| r.get_i64(0).unwrap_or(0) as usize)
            .unwrap_or(0))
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

    pub fn record_login(&self, id: i64, ip: Option<&str>) -> AppResult<()> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "UPDATE users SET last_login_at = ?1, last_login_ip = ?2 WHERE id = ?3",
                &[
                    SqlValue::from(now),
                    SqlValue::from(ip),
                    SqlValue::from(id),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete_user(&self, id: i64) -> AppResult<()> {
        let (changes, _) = self
            .conn
            .execute("DELETE FROM users WHERE id = ?1", &[SqlValue::from(id)])
            .map_err(AppError::internal)?;
        if changes == 0 {
            return Err(AppError::not_found(format!("user #{id} not found")));
        }
        Ok(())
    }

    // ---- Sessions ----

    pub fn create_session(
        &self,
        user_id: i64,
        token_hash: &str,
        scope: &str,
        ip_addr: Option<&str>,
        user_agent: Option<&str>,
        expires_at: i64,
    ) -> AppResult<UserSessionEntity> {
        let now = Utc::now().timestamp();
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO user_sessions (user_id, token_hash, scope, ip_addr, user_agent, expires_at, last_used_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                &[
                    SqlValue::from(user_id),
                    SqlValue::from(token_hash),
                    SqlValue::from(scope),
                    SqlValue::from(ip_addr),
                    SqlValue::from(user_agent),
                    SqlValue::from(expires_at),
                    SqlValue::from(now),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(UserSessionEntity {
            id,
            user_id,
            token_hash: token_hash.to_string(),
            scope: scope.to_string(),
            ip_addr: ip_addr.map(ToOwned::to_owned),
            user_agent: user_agent.map(ToOwned::to_owned),
            expires_at,
            last_used_at: now,
            created_at: now,
        })
    }

    pub fn get_session_by_token_hash(&self, token_hash: &str) -> AppResult<Option<UserSessionEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, user_id, token_hash, scope, ip_addr, user_agent, expires_at, last_used_at, created_at
                 FROM user_sessions
                 WHERE token_hash = ?1",
                &[SqlValue::from(token_hash)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_session).transpose()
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

    pub fn delete_session_by_token_hash(&self, token_hash: &str) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_sessions WHERE token_hash = ?1",
                &[SqlValue::from(token_hash)],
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

    pub fn delete_other_sessions_for_user(
        &self,
        user_id: i64,
        keep_token_hash: &str,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM user_sessions WHERE user_id = ?1 AND token_hash != ?2",
                &[SqlValue::from(user_id), SqlValue::from(keep_token_hash)],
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
        Ok(())
    }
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
    })
}

fn row_to_grant(r: SqlRow) -> AppResult<GroupPermissionGrantEntity> {
    Ok(GroupPermissionGrantEntity {
        group_id: r.get_i64(0).map_err(AppError::internal)?,
        permission_code: r.get_string(1).map_err(AppError::internal)?,
        effect: r.get_string(2).map_err(AppError::internal)?,
    })
}

fn row_to_user(r: SqlRow) -> AppResult<UserEntity> {
    Ok(UserEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        username: r.get_string(1).map_err(AppError::internal)?,
        display_name: r.get_string(2).map_err(AppError::internal)?,
        email: r.get_string(3).map_err(AppError::internal)?,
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

fn row_to_session(r: SqlRow) -> AppResult<UserSessionEntity> {
    Ok(UserSessionEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        user_id: r.get_i64(1).map_err(AppError::internal)?,
        token_hash: r.get_string(2).map_err(AppError::internal)?,
        scope: r.get_string(3).map_err(AppError::internal)?,
        ip_addr: r.get_opt_string(4).map_err(AppError::internal)?,
        user_agent: r.get_opt_string(5).map_err(AppError::internal)?,
        expires_at: r.get_i64(6).map_err(AppError::internal)?,
        last_used_at: r.get_i64(7).map_err(AppError::internal)?,
        created_at: r.get_i64(8).map_err(AppError::internal)?,
    })
}
