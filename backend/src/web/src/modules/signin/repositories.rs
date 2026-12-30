use super::contracts::SigninSettings;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use thorn_data::{Database, SqlRow, SqlValue};

const SETTINGS_KEY: &str = "signin";

pub struct IdentityRow {
    pub id: i64,
    pub user_id: i64,
    pub provider: String,
    pub email: String,
    pub display_name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

pub struct PasskeyRow {
    pub id: i64,
    pub user_id: i64,
    pub credential_id: String,
    pub public_key: String,
    pub algorithm: i64,
    pub sign_count: i64,
    pub name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

pub struct TotpRow {
    pub secret: String,
    pub last_step: i64,
    /// Hashes of the unused recovery codes.
    pub recovery_codes: Vec<String>,
}

/// Sign-in settings and the ways each user can sign in besides a password.
#[derive(Clone)]
pub struct SigninRepository {
    conn: Database,
}

fn db(e: String) -> AppError {
    AppError::from_db(e)
}

impl SigninRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    pub fn load_settings(&self) -> AppResult<SigninSettings> {
        let row = self
            .conn
            .query_one(
                "SELECT value FROM system_settings WHERE key = ?1",
                &[SqlValue::from(SETTINGS_KEY)],
            )
            .map_err(db)?;
        let Some(row) = row else {
            return Ok(SigninSettings::default());
        };
        let raw = row.get_string(0).map_err(AppError::internal)?;
        serde_json::from_str(&raw)
            .map_err(|e| AppError::internal(format!("stored sign-in settings are invalid: {e}")))
    }

    /// Saves `settings` and removes the links to every provider not in `keep_links`.
    pub fn save_settings(&self, settings: &SigninSettings, keep_links: &[&str]) -> AppResult<()> {
        let raw = serde_json::to_string(settings).map_err(|e| AppError::internal(e.to_string()))?;
        let marks: Vec<String> = (1..=keep_links.len()).map(|n| format!("?{n}")).collect();
        let unlink = if marks.is_empty() {
            "DELETE FROM user_identities".to_string()
        } else {
            format!(
                "DELETE FROM user_identities WHERE provider NOT IN ({})",
                marks.join(", ")
            )
        };
        let keep: Vec<SqlValue> = keep_links.iter().map(|&c| SqlValue::from(c)).collect();
        self.conn
            .transaction(|tx| {
                tx.execute(
                    "INSERT INTO system_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                    &[
                        SqlValue::from(SETTINGS_KEY),
                        SqlValue::from(raw),
                        SqlValue::from(Utc::now().timestamp()),
                    ],
                )?;
                tx.execute(&unlink, &keep)?;
                Ok(())
            })
            .map_err(db)
    }

    // ---- linked accounts ----

    /// The user `subject` at `provider` is linked to.
    pub fn find_identity(&self, provider: &str, subject: &str) -> AppResult<Option<(i64, i64)>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, user_id FROM user_identities WHERE provider = ?1 AND subject = ?2",
                &[SqlValue::from(provider), SqlValue::from(subject)],
            )
            .map_err(db)?;
        row.map(|r| -> Result<(i64, i64), String> { Ok((r.get_i64(0)?, r.get_i64(1)?)) })
            .transpose()
            .map_err(AppError::internal)
    }

    pub fn insert_identity(
        &self,
        user_id: i64,
        provider: &str,
        subject: &str,
        email: &str,
        display_name: &str,
    ) -> AppResult<i64> {
        let now = Utc::now().timestamp();
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO user_identities (user_id, provider, subject, email, display_name, created_at, last_used_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                &[
                    SqlValue::from(user_id),
                    SqlValue::from(provider),
                    SqlValue::from(subject),
                    SqlValue::from(email),
                    SqlValue::from(display_name),
                    SqlValue::from(now),
                ],
            )
            .map_err(db)?;
        Ok(id)
    }

    pub fn touch_identity(&self, id: i64, email: &str, display_name: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE user_identities SET last_used_at = ?2, email = ?3, display_name = ?4 WHERE id = ?1",
                &[
                    SqlValue::from(id),
                    SqlValue::from(Utc::now().timestamp()),
                    SqlValue::from(email),
                    SqlValue::from(display_name),
                ],
            )
            .map_err(db)?;
        Ok(())
    }

    fn identities_where(&self, clause: &str, params: &[SqlValue]) -> AppResult<Vec<IdentityRow>> {
        let rows = self
            .conn
            .query(
                &format!(
                    "SELECT id, user_id, provider, email, display_name, created_at, last_used_at
                     FROM user_identities {clause} ORDER BY id"
                ),
                params,
            )
            .map_err(db)?;
        rows.into_iter()
            .map(|r| {
                Ok(IdentityRow {
                    id: r.get_i64(0)?,
                    user_id: r.get_i64(1)?,
                    provider: r.get_string(2)?,
                    email: r.get_string(3)?,
                    display_name: r.get_string(4)?,
                    created_at: r.get_i64(5)?,
                    last_used_at: r.get_opt_i64(6)?,
                })
            })
            .collect::<Result<_, String>>()
            .map_err(AppError::internal)
    }

    pub fn list_identities(&self, user_id: i64) -> AppResult<Vec<IdentityRow>> {
        self.identities_where("WHERE user_id = ?1", &[SqlValue::from(user_id)])
    }

    /// Everyone's.
    pub fn all_identities(&self) -> AppResult<Vec<IdentityRow>> {
        self.identities_where("", &[])
    }

    /// How many rows each user has in `table`; users without any are left out.
    fn count_by_user(&self, table: &str) -> AppResult<Vec<(i64, i64)>> {
        self.conn
            .query(
                &format!("SELECT user_id, COUNT(*) FROM {table} GROUP BY user_id"),
                &[],
            )
            .map_err(db)?
            .into_iter()
            .map(|r| Ok((r.get_i64(0)?, r.get_i64(1)?)))
            .collect::<Result<_, String>>()
            .map_err(AppError::internal)
    }

    pub fn passkey_counts(&self) -> AppResult<Vec<(i64, i64)>> {
        self.count_by_user("user_passkeys")
    }

    /// Users with two-step verification on.
    pub fn totp_users(&self) -> AppResult<Vec<i64>> {
        Ok(self
            .count_by_user("user_totp")?
            .into_iter()
            .map(|(user_id, _)| user_id)
            .collect())
    }

    /// Whether there was such a link to remove.
    pub fn delete_identity(&self, user_id: i64, id: i64) -> AppResult<bool> {
        let (n, _) = self
            .conn
            .execute(
                "DELETE FROM user_identities WHERE id = ?1 AND user_id = ?2",
                &[SqlValue::from(id), SqlValue::from(user_id)],
            )
            .map_err(db)?;
        Ok(n > 0)
    }

    // ---- passkeys ----

    pub fn insert_passkey(
        &self,
        user_id: i64,
        credential_id: &str,
        public_key: &str,
        algorithm: i64,
        sign_count: i64,
        name: &str,
    ) -> AppResult<PasskeyRow> {
        let now = Utc::now().timestamp();
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO user_passkeys (user_id, credential_id, public_key, algorithm, sign_count, name, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                &[
                    SqlValue::from(user_id),
                    SqlValue::from(credential_id),
                    SqlValue::from(public_key),
                    SqlValue::from(algorithm),
                    SqlValue::from(sign_count),
                    SqlValue::from(name),
                    SqlValue::from(now),
                ],
            )
            .map_err(db)?;
        Ok(PasskeyRow {
            id,
            user_id,
            credential_id: credential_id.to_string(),
            public_key: public_key.to_string(),
            algorithm,
            sign_count,
            name: name.to_string(),
            created_at: now,
            last_used_at: None,
        })
    }

    fn passkeys_where(&self, clause: &str, param: SqlValue) -> AppResult<Vec<PasskeyRow>> {
        let rows = self
            .conn
            .query(
                &format!(
                    "SELECT id, user_id, credential_id, public_key, algorithm, sign_count, name, created_at, last_used_at
                     FROM user_passkeys WHERE {clause} ORDER BY id"
                ),
                &[param],
            )
            .map_err(db)?;
        rows.into_iter()
            .map(row_to_passkey)
            .collect::<Result<_, String>>()
            .map_err(AppError::internal)
    }

    pub fn list_passkeys(&self, user_id: i64) -> AppResult<Vec<PasskeyRow>> {
        self.passkeys_where("user_id = ?1", SqlValue::from(user_id))
    }

    pub fn passkey_by_credential(&self, credential_id: &str) -> AppResult<Option<PasskeyRow>> {
        Ok(self
            .passkeys_where("credential_id = ?1", SqlValue::from(credential_id))?
            .into_iter()
            .next())
    }

    /// Records a sign-in, if the counter is still what it was read as: two sign-ins with
    /// one signature cannot both pass.
    pub fn use_passkey(&self, id: i64, old_count: i64, new_count: i64) -> AppResult<bool> {
        let (n, _) = self
            .conn
            .execute(
                "UPDATE user_passkeys SET sign_count = ?3, last_used_at = ?4
                 WHERE id = ?1 AND sign_count = ?2",
                &[
                    SqlValue::from(id),
                    SqlValue::from(old_count),
                    SqlValue::from(new_count),
                    SqlValue::from(Utc::now().timestamp()),
                ],
            )
            .map_err(db)?;
        Ok(n > 0)
    }

    pub fn delete_passkey(&self, user_id: i64, id: i64) -> AppResult<bool> {
        let (n, _) = self
            .conn
            .execute(
                "DELETE FROM user_passkeys WHERE id = ?1 AND user_id = ?2",
                &[SqlValue::from(id), SqlValue::from(user_id)],
            )
            .map_err(db)?;
        Ok(n > 0)
    }

    // ---- two-step verification ----

    pub fn get_totp(&self, user_id: i64) -> AppResult<Option<TotpRow>> {
        let row = self
            .conn
            .query_one(
                "SELECT secret, last_step, recovery_codes FROM user_totp WHERE user_id = ?1",
                &[SqlValue::from(user_id)],
            )
            .map_err(db)?;
        let Some(row) = row else { return Ok(None) };
        let read = || -> Result<TotpRow, String> {
            Ok(TotpRow {
                secret: row.get_string(0)?,
                last_step: row.get_i64(1)?,
                recovery_codes: serde_json::from_str(&row.get_string(2)?)
                    .map_err(|e| e.to_string())?,
            })
        };
        read().map(Some).map_err(AppError::internal)
    }

    /// Turns two-step verification on, or starts it over with a new secret.
    pub fn save_totp(
        &self,
        user_id: i64,
        secret: &str,
        recovery_hashes: &[String],
    ) -> AppResult<()> {
        let codes = serde_json::to_string(recovery_hashes)
            .map_err(|e| AppError::internal(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO user_totp (user_id, secret, last_step, recovery_codes, created_at)
                 VALUES (?1, ?2, 0, ?3, ?4)
                 ON CONFLICT(user_id) DO UPDATE SET secret = excluded.secret, last_step = 0,
                     recovery_codes = excluded.recovery_codes, created_at = excluded.created_at",
                &[
                    SqlValue::from(user_id),
                    SqlValue::from(secret),
                    SqlValue::from(codes),
                    SqlValue::from(Utc::now().timestamp()),
                ],
            )
            .map_err(db)?;
        Ok(())
    }

    /// Marks time step `step` used, unless it or a later one already was.
    pub fn use_totp_step(&self, user_id: i64, step: i64) -> AppResult<bool> {
        let (n, _) = self
            .conn
            .execute(
                "UPDATE user_totp SET last_step = ?2 WHERE user_id = ?1 AND last_step < ?2",
                &[SqlValue::from(user_id), SqlValue::from(step)],
            )
            .map_err(db)?;
        Ok(n > 0)
    }

    /// Uses up one recovery code, unless a concurrent request got to it first.
    pub fn use_recovery_code(
        &self,
        user_id: i64,
        before: &[String],
        after: &[String],
    ) -> AppResult<bool> {
        let enc =
            |v: &[String]| serde_json::to_string(v).map_err(|e| AppError::internal(e.to_string()));
        let (n, _) = self
            .conn
            .execute(
                "UPDATE user_totp SET recovery_codes = ?3 WHERE user_id = ?1 AND recovery_codes = ?2",
                &[
                    SqlValue::from(user_id),
                    SqlValue::from(enc(before)?),
                    SqlValue::from(enc(after)?),
                ],
            )
            .map_err(db)?;
        Ok(n > 0)
    }

    pub fn set_recovery_codes(&self, user_id: i64, hashes: &[String]) -> AppResult<()> {
        let codes = serde_json::to_string(hashes).map_err(|e| AppError::internal(e.to_string()))?;
        self.conn
            .execute(
                "UPDATE user_totp SET recovery_codes = ?2 WHERE user_id = ?1",
                &[SqlValue::from(user_id), SqlValue::from(codes)],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn delete_totp(&self, user_id: i64) -> AppResult<bool> {
        let (n, _) = self
            .conn
            .execute(
                "DELETE FROM user_totp WHERE user_id = ?1",
                &[SqlValue::from(user_id)],
            )
            .map_err(db)?;
        Ok(n > 0)
    }
}

fn row_to_passkey(r: SqlRow) -> Result<PasskeyRow, String> {
    Ok(PasskeyRow {
        id: r.get_i64(0)?,
        user_id: r.get_i64(1)?,
        credential_id: r.get_string(2)?,
        public_key: r.get_string(3)?,
        algorithm: r.get_i64(4)?,
        sign_count: r.get_i64(5)?,
        name: r.get_string(6)?,
        created_at: r.get_i64(7)?,
        last_used_at: r.get_opt_i64(8)?,
    })
}
