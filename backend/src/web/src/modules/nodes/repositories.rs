use crate::shared::errors::{AppError, AppResult};
use crate::shared::live::{Live, Topic};
use chrono::Utc;
use thorn_data::entities::NodeEntity;
use thorn_data::{Database, SqlRow, SqlTx, SqlValue};

#[derive(Clone)]
pub struct NodeRepository {
    conn: Database,
    live: Live,
}

impl NodeRepository {
    pub fn new(conn: Database, live: Live) -> Self {
        Self { conn, live }
    }

    pub fn list(&self, machine_id: Option<&str>) -> AppResult<Vec<NodeEntity>> {
        let rows = match machine_id {
            Some(mid) => self.conn.query(
                "SELECT id, machine_id, name, tag, protocol, listen, port, enabled,
                        config_json, users_json, runtime_status, runtime_error,
                        active_conns, total_conns, total_up, total_down,
                        online_users_json, last_report_at, created_at, updated_at
                 FROM nodes
                 WHERE machine_id = ?1
                 ORDER BY id ASC",
                &[SqlValue::from(mid)],
            ),
            None => self.conn.query(
                "SELECT id, machine_id, name, tag, protocol, listen, port, enabled,
                        config_json, users_json, runtime_status, runtime_error,
                        active_conns, total_conns, total_up, total_down,
                        online_users_json, last_report_at, created_at, updated_at
                 FROM nodes
                 ORDER BY machine_id ASC, id ASC",
                &[],
            ),
        }
        .map_err(AppError::internal)?;

        rows.into_iter().map(row_to_entity).collect()
    }

    pub fn get(&self, id: u64) -> AppResult<Option<NodeEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, machine_id, name, tag, protocol, listen, port, enabled,
                        config_json, users_json, runtime_status, runtime_error,
                        active_conns, total_conns, total_up, total_down,
                        online_users_json, last_report_at, created_at, updated_at
                 FROM nodes
                 WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_entity).transpose()
    }

    pub fn require(&self, id: u64) -> AppResult<NodeEntity> {
        self.get(id)?
            .ok_or_else(|| AppError::not_found(format!("node {id} not found")))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_and_bump_revision(
        &self,
        machine_id: &str,
        name: &str,
        tag: &str,
        protocol: &str,
        listen: &str,
        port: u16,
        enabled: bool,
        config_json: &str,
        users_json: &str,
    ) -> AppResult<(NodeEntity, u64)> {
        let status = if enabled { "pending" } else { "disabled" };
        let now = Utc::now().timestamp();

        let (node_id, new_rev) = self
            .conn
            .transaction(|tx| {
                let (_, last_id) = tx.execute(
                    "INSERT INTO nodes (
                        machine_id, name, tag, protocol, listen, port, enabled,
                        config_json, users_json, runtime_status, created_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                    &[
                        SqlValue::from(machine_id),
                        SqlValue::from(name),
                        SqlValue::from(tag),
                        SqlValue::from(protocol),
                        SqlValue::from(listen),
                        SqlValue::from(port),
                        SqlValue::from(enabled),
                        SqlValue::from(config_json),
                        SqlValue::from(users_json),
                        SqlValue::from(status),
                        SqlValue::from(now),
                    ],
                )?;
                let rev = bump_machine_revision(tx, machine_id, now)?;
                Ok((last_id as u64, rev))
            })
            .map_err(AppError::from_db)?;

        self.live.changed(Topic::Nodes);
        Ok((self.require(node_id)?, new_rev))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_and_bump_revision(
        &self,
        id: u64,
        machine_id: &str,
        name: &str,
        tag: &str,
        protocol: &str,
        listen: &str,
        port: u16,
        enabled: bool,
        config_json: &str,
        users_json: &str,
    ) -> AppResult<(NodeEntity, u64)> {
        let next_status = if enabled { "pending" } else { "disabled" };
        let now = Utc::now().timestamp();

        let new_rev = self
            .conn
            .transaction(|tx| {
                tx.execute(
                    "UPDATE nodes
                     SET name = ?1, tag = ?2, protocol = ?3, listen = ?4, port = ?5,
                         enabled = ?6, config_json = ?7, users_json = ?8,
                         runtime_status = ?9, runtime_error = NULL,
                         active_conns = CASE WHEN ?6 = 0 THEN 0 ELSE active_conns END,
                         updated_at = ?10
                     WHERE id = ?11",
                    &[
                        SqlValue::from(name),
                        SqlValue::from(tag),
                        SqlValue::from(protocol),
                        SqlValue::from(listen),
                        SqlValue::from(port),
                        SqlValue::from(enabled),
                        SqlValue::from(config_json),
                        SqlValue::from(users_json),
                        SqlValue::from(next_status),
                        SqlValue::from(now),
                        SqlValue::from(id),
                    ],
                )?;
                bump_machine_revision(tx, machine_id, now)
            })
            .map_err(AppError::from_db)?;

        self.live.changed(Topic::Nodes);
        Ok((self.require(id)?, new_rev))
    }

    pub fn toggle_and_bump_revision(
        &self,
        id: u64,
        machine_id: &str,
        next_enabled: bool,
    ) -> AppResult<(NodeEntity, u64)> {
        let next_status = if next_enabled { "pending" } else { "disabled" };
        let now = Utc::now().timestamp();

        let new_rev = self
            .conn
            .transaction(|tx| {
                tx.execute(
                    "UPDATE nodes
                     SET enabled = ?1, runtime_status = ?2, runtime_error = NULL,
                         active_conns = CASE WHEN ?1 = 0 THEN 0 ELSE active_conns END,
                         updated_at = ?3
                     WHERE id = ?4",
                    &[
                        SqlValue::from(next_enabled),
                        SqlValue::from(next_status),
                        SqlValue::from(now),
                        SqlValue::from(id),
                    ],
                )?;
                bump_machine_revision(tx, machine_id, now)
            })
            .map_err(AppError::internal)?;

        self.live.changed(Topic::Nodes);
        Ok((self.require(id)?, new_rev))
    }

    pub fn update_users_and_bump_revision(
        &self,
        id: u64,
        machine_id: &str,
        users_json: &str,
    ) -> AppResult<(NodeEntity, u64)> {
        let now = Utc::now().timestamp();
        let new_rev = self
            .conn
            .transaction(|tx| {
                tx.execute(
                    "UPDATE nodes SET users_json = ?1, updated_at = ?2 WHERE id = ?3",
                    &[
                        SqlValue::from(users_json),
                        SqlValue::from(now),
                        SqlValue::from(id),
                    ],
                )?;
                bump_machine_revision(tx, machine_id, now)
            })
            .map_err(AppError::internal)?;

        self.live.changed(Topic::Nodes);
        Ok((self.require(id)?, new_rev))
    }

    pub fn delete_and_bump_revision(&self, id: u64, machine_id: &str) -> AppResult<u64> {
        let now = Utc::now().timestamp();
        let new_rev = self
            .conn
            .transaction(|tx| {
                // Preserve historical traffic accounting on the machine before deleting the node row.
                if let Some(row) = tx.query_one(
                    "SELECT total_up, total_down FROM nodes WHERE id = ?1 AND machine_id = ?2",
                    &[SqlValue::from(id), SqlValue::from(machine_id)],
                )? {
                    let up = row.get_i64(0).unwrap_or(0).max(0) as u64;
                    let down = row.get_i64(1).unwrap_or(0).max(0) as u64;
                    if up > 0 || down > 0 {
                        tx.execute(
                            "UPDATE machines
                             SET archived_up = archived_up + ?1,
                                 archived_down = archived_down + ?2
                             WHERE machine_id = ?3",
                            &[
                                SqlValue::from(up),
                                SqlValue::from(down),
                                SqlValue::from(machine_id),
                            ],
                        )?;
                    }
                }
                tx.execute("DELETE FROM nodes WHERE id = ?1", &[SqlValue::from(id)])?;
                bump_machine_revision(tx, machine_id, now)
            })
            .map_err(AppError::internal)?;
        self.live.changed(Topic::Nodes);
        Ok(new_rev)
    }
}

fn bump_machine_revision(tx: &SqlTx<'_>, machine_id: &str, now: i64) -> Result<u64, String> {
    tx.execute(
        "UPDATE machines SET desired_revision = desired_revision + 1, updated_at = ?1 WHERE machine_id = ?2",
        &[SqlValue::from(now), SqlValue::from(machine_id)],
    )?;
    let rev_row = tx
        .query_one(
            "SELECT desired_revision FROM machines WHERE machine_id = ?1",
            &[SqlValue::from(machine_id)],
        )?
        .ok_or_else(|| "machine disappeared during transaction".to_string())?;
    Ok(rev_row.get_i64(0)? as u64)
}

fn row_to_entity(r: SqlRow) -> AppResult<NodeEntity> {
    Ok(NodeEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        machine_id: r.get_string(1).map_err(AppError::internal)?,
        name: r.get_string(2).map_err(AppError::internal)?,
        tag: r.get_string(3).map_err(AppError::internal)?,
        protocol: r.get_string(4).map_err(AppError::internal)?,
        listen: r.get_string(5).map_err(AppError::internal)?,
        port: r.get_i64(6).map_err(AppError::internal)? as u16,
        enabled: r.get_i64(7).map_err(AppError::internal)? != 0,
        config_json: r.get_string(8).map_err(AppError::internal)?,
        users_json: r.get_string(9).map_err(AppError::internal)?,
        runtime_status: r.get_string(10).map_err(AppError::internal)?,
        runtime_error: r.get_opt_string(11).map_err(AppError::internal)?,
        active_conns: r.get_i64(12).map_err(AppError::internal)? as u64,
        total_conns: r.get_i64(13).map_err(AppError::internal)? as u64,
        total_up: r.get_i64(14).map_err(AppError::internal)? as u64,
        total_down: r.get_i64(15).map_err(AppError::internal)? as u64,
        online_users_json: r.get_string(16).map_err(AppError::internal)?,
        last_report_at: r.get_opt_i64(17).map_err(AppError::internal)?,
        created_at: r.get_i64(18).map_err(AppError::internal)?,
        updated_at: r.get_i64(19).map_err(AppError::internal)?,
    })
}
