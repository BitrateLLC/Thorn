//! Keys with which customers' programs look after their machines. They open a small part of
//! the portal: seeing the machines and switching them on and off. Nothing that costs money,
//! deletes data or lets anyone in can be done with one.

use super::contracts::*;
use super::instances::{self, Caller};
use super::{Idc, now};
use crate::AppState;
use crate::modules::iam::extractor::{AuthPrincipal, extract_client_ip, parse_bearer_token};
use crate::modules::iam::features::load_account;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{random_hex, sha256_hex};
use crate::shared::text::required_text;
use crate::shared::tx::{Cols, Entity, Tx};
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use std::net::SocketAddr;
use thorn_data::entities::UserEntity;

const BEGIN: &str = "thorn_";
const MOST_KEYS: i64 = 10;

struct Key {
    id: i64,
    user_id: i64,
    read_only: bool,
    password_mark: String,
    last_used_at: Option<i64>,
}

impl Entity for Key {
    const SELECT: &'static str =
        "id, user_id, read_only, password_mark, last_used_at FROM idc.api_keys";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            user_id: c.int()?,
            read_only: c.flag()?,
            password_mark: c.text()?,
            last_used_at: c.opt_int()?,
        })
    }
}

impl Entity for KeyView {
    const SELECT: &'static str =
        "id, name, hint, read_only, created_at, last_used_at, password_mark FROM idc.api_keys";

    fn read(c: &mut Cols<'_>) -> Result<Self, String> {
        Ok(Self {
            id: c.int()?,
            name: c.text()?,
            hint: c.text()?,
            read_only: c.flag()?,
            created_at: c.int()?,
            last_used_at: c.opt_int()?,
            password_mark: c.text()?,
        })
    }
}

/// Whoever changes a password wants everyone else out, so keys of before end with it.
fn password_mark(user: &UserEntity) -> String {
    sha256_hex(&user.password_hash)
}

impl Idc {
    /// The keys of a user that still work.
    pub fn api_keys(&self, user: &UserEntity) -> AppResult<Vec<KeyView>> {
        let mark = password_mark(user);
        self.tx(|tx| {
            let mut keys: Vec<KeyView> =
                tx.list("WHERE user_id = ?1 ORDER BY id", &[user.id.into()])?;
            keys.retain(|k| k.password_mark == mark);
            Ok(keys)
        })
    }

    /// The only time the key itself is there to see.
    pub fn create_api_key(&self, user: &UserEntity, req: &NewKeyReq) -> AppResult<NewKeyView> {
        let name = required_text(&req.name, "名称", 60)?;
        let key = format!("{BEGIN}{}", random_hex(24));
        let mark = password_mark(user);
        self.tx(|tx| {
            tx.run(
                "DELETE FROM idc.api_keys WHERE user_id = ?1 AND password_mark <> ?2",
                &[user.id.into(), mark.as_str().into()],
            )?;
            let has = tx.count(
                "SELECT COUNT(*) FROM idc.api_keys WHERE user_id = ?1",
                &[user.id.into()],
            )?;
            if has >= MOST_KEYS {
                return Err(AppError::conflict(format!("API 密钥最多 {MOST_KEYS} 个")));
            }
            tx.insert(
                "INSERT INTO idc.api_keys (user_id, name, hash, hint, read_only, password_mark,
                     created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                &[
                    user.id.into(),
                    name.into(),
                    sha256_hex(&key).into(),
                    key[..BEGIN.len() + 6].into(),
                    req.read_only.into(),
                    mark.into(),
                    now().into(),
                ],
            )
        })?;
        Ok(NewKeyView { key })
    }

    pub fn delete_api_key(&self, user_id: i64, id: i64) -> AppResult<()> {
        let gone = self.tx(|tx| {
            tx.run(
                "DELETE FROM idc.api_keys WHERE id = ?1 AND user_id = ?2",
                &[id.into(), user_id.into()],
            )
        })?;
        if gone == 0 {
            return Err(AppError::not_found("API 密钥不存在"));
        }
        Ok(())
    }
}

/// The account behind the key of a request.
pub struct KeyHolder {
    user: UserEntity,
    read_only: bool,
}

impl FromRequestParts<AppState> for KeyHolder {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<Self> {
        let refused = || AppError::unauthorized("API 密钥无效");
        let given = parse_bearer_token(&parts.headers).filter(|k| k.starts_with(BEGIN));
        let hash = sha256_hex(given.ok_or_else(refused)?);
        let idc = &state.idc;
        let key: Option<Key> = idc.tx(|tx| tx.one("WHERE hash = ?1", &[hash.into()]))?;
        let key = key.ok_or_else(refused)?;
        let (user, group, subject) = load_account(state, key.user_id)?;
        if key.password_mark != password_mark(&user) {
            return Err(refused());
        }
        if !idc.api_limiter.attempt(&key.id.to_string()) {
            return Err(AppError::too_many_requests("请求太频繁，请稍后再试"));
        }
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        // The same rules as for a session of the portal.
        let principal = AuthPrincipal {
            client_ip: extract_client_ip(&parts.headers, peer.map(|c| c.0), state.trust_proxy),
            user,
            group,
            subject,
            session_id: 0,
            session_scope: "portal".into(),
        };
        principal.require_portal("portal:read", "portal")?;
        if key.last_used_at.is_none_or(|at| now() - at >= 60) {
            idc.tx(|tx| {
                tx.run(
                    "UPDATE idc.api_keys SET last_used_at = ?2 WHERE id = ?1",
                    &[key.id.into(), now().into()],
                )
            })?;
        }
        Ok(Self {
            user: principal.user,
            read_only: key.read_only,
        })
    }
}

impl KeyHolder {
    pub fn servers(&self, state: &AppState) -> AppResult<Vec<OpenServer>> {
        let list = state.idc.instances(Some(self.user.id))?;
        Ok(list.into_iter().map(open_server).collect())
    }

    pub fn server(&self, state: &AppState, id: &str) -> AppResult<OpenServer> {
        let mut list = self.servers(state)?.into_iter();
        list.find(|s| s.id == id)
            .ok_or_else(|| AppError::not_found("云主机不存在"))
    }

    pub fn act(&self, state: &AppState, id: &str, action: OpenAction) -> AppResult<()> {
        if self.read_only {
            return Err(AppError::forbidden("这个 API 密钥只能查看"));
        }
        let action = match action {
            OpenAction::Start => InstanceAction::Start,
            OpenAction::Shutdown => InstanceAction::Shutdown,
            OpenAction::Stop => InstanceAction::Stop,
            OpenAction::Reboot => InstanceAction::Reboot,
            OpenAction::Reset => InstanceAction::Reset,
        };
        let caller = Caller::Owner(self.user.id, &self.user.username);
        instances::act(state, caller, id, action)
    }
}

/// Only what is named here gets out; above all not the password.
fn open_server(i: InstanceView) -> OpenServer {
    OpenServer {
        id: i.id,
        name: i.name,
        status: i.status,
        running: i.running,
        suspended: i.suspended,
        busy: i.job.is_some_and(|j| j.state == "open"),
        region: i.region,
        product: i.product_name,
        image: i.image_name,
        cores: i.size.cores,
        memory_mb: i.size.memory_mb,
        disk_gb: i.size.disk_gb,
        ips: i.ips,
        private_ip: i.private_ip,
        traffic_used_bytes: i.traffic_used,
        traffic_limit_gb: i.size.traffic_gb.map(|gb| gb + i.bonus_gb),
        traffic_reset_at: i.traffic_reset_at,
        expires_at: i.expires_at,
        created_at: i.created_at,
    }
}

pub(super) fn forget_user(tx: &Tx<'_>, user_id: i64) -> AppResult<()> {
    tx.run(
        "DELETE FROM idc.api_keys WHERE user_id = ?1",
        &[user_id.into()],
    )?;
    Ok(())
}
