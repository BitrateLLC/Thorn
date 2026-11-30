use crate::shared::errors::{AppError, AppResult};
use crate::shared::rose_protocol::{HostInfo, NodeMetricsDelta, SystemStats};
use chrono::Utc;
use thorn_data::entities::MachineEntity;
use thorn_data::{SqlRow, SqlValue, SqliteConnection};

const MACHINE_SELECT_COLUMNS: &str = "id, machine_id, name, token, remark,
    region, traffic_limit_bytes, expires_at,
    desired_revision, applied_revision,
    routing_json, agent_version, os, arch,
    os_name, kernel_version, cpu_model, cpu_cores, virtualization, tcp_cc, ipv4, ipv6,
    supported_protocols_json, supported_transports_json,
    uptime_secs, host_uptime_secs, cpu_percent,
    load_1m, load_5m, load_15m, processes,
    mem_total_kb, mem_avail_kb, mem_total_bytes, mem_used_bytes,
    swap_total_bytes, swap_used_bytes,
    disk_total_bytes, disk_used_bytes,
    net_rx_bps, net_tx_bps, net_total_rx_bytes, net_total_tx_bytes,
    tcp_conns, udp_conns,
    remote_addr, last_seen_at, created_at, updated_at";

#[derive(Clone)]
pub struct MachineRepository {
    conn: SqliteConnection,
}

impl MachineRepository {
    pub fn new(conn: SqliteConnection) -> Self {
        Self { conn }
    }

    pub fn list(&self) -> AppResult<Vec<MachineEntity>> {
        let sql = format!("SELECT {MACHINE_SELECT_COLUMNS} FROM machines ORDER BY id ASC");
        let rows = self.conn.query(&sql, &[]).map_err(AppError::internal)?;
        rows.into_iter().map(row_to_entity).collect()
    }

    pub fn get(&self, machine_id: &str) -> AppResult<Option<MachineEntity>> {
        let sql = format!("SELECT {MACHINE_SELECT_COLUMNS} FROM machines WHERE machine_id = ?1");
        let row = self
            .conn
            .query_one(&sql, &[SqlValue::from(machine_id)])
            .map_err(AppError::internal)?;
        row.map(row_to_entity).transpose()
    }

    pub fn require(&self, machine_id: &str) -> AppResult<MachineEntity> {
        self.get(machine_id)?
            .ok_or_else(|| AppError::not_found(format!("machine '{machine_id}' not found")))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert(
        &self,
        machine_id: &str,
        name: &str,
        token: &str,
        remark: &str,
        region: Option<&str>,
        traffic_limit_bytes: Option<u64>,
        expires_at: Option<i64>,
    ) -> AppResult<MachineEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "INSERT INTO machines (
                     machine_id, name, token, remark,
                     region, traffic_limit_bytes, expires_at,
                     created_at, updated_at
                 )
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                &[
                    SqlValue::from(machine_id),
                    SqlValue::from(name),
                    SqlValue::from(token),
                    SqlValue::from(remark),
                    SqlValue::from(region),
                    SqlValue::from(traffic_limit_bytes),
                    SqlValue::from(expires_at),
                    SqlValue::from(now),
                    SqlValue::from(now),
                ],
            )
            .map_err(AppError::from_db)?;
        self.require(machine_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &self,
        machine_id: &str,
        name: &str,
        remark: &str,
        token: &str,
        region: Option<&str>,
        traffic_limit_bytes: Option<u64>,
        expires_at: Option<i64>,
    ) -> AppResult<MachineEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "UPDATE machines
                 SET name = ?1,
                     remark = ?2,
                     token = ?3,
                     region = ?4,
                     traffic_limit_bytes = ?5,
                     expires_at = ?6,
                     updated_at = ?7
                 WHERE machine_id = ?8",
                &[
                    SqlValue::from(name),
                    SqlValue::from(remark),
                    SqlValue::from(token),
                    SqlValue::from(region),
                    SqlValue::from(traffic_limit_bytes),
                    SqlValue::from(expires_at),
                    SqlValue::from(now),
                    SqlValue::from(machine_id),
                ],
            )
            .map_err(AppError::internal)?;
        self.require(machine_id)
    }

    pub fn update_token(&self, machine_id: &str, token: &str) -> AppResult<MachineEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "UPDATE machines SET token = ?1, updated_at = ?2 WHERE machine_id = ?3",
                &[
                    SqlValue::from(token),
                    SqlValue::from(now),
                    SqlValue::from(machine_id),
                ],
            )
            .map_err(AppError::internal)?;
        self.require(machine_id)
    }

    pub fn update_routing(
        &self,
        machine_id: &str,
        routing_json: Option<String>,
    ) -> AppResult<MachineEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "UPDATE machines
                 SET routing_json = ?1, desired_revision = desired_revision + 1, updated_at = ?2
                 WHERE machine_id = ?3",
                &[
                    SqlValue::from(routing_json),
                    SqlValue::from(now),
                    SqlValue::from(machine_id),
                ],
            )
            .map_err(AppError::internal)?;
        self.require(machine_id)
    }

    pub fn delete(&self, machine_id: &str) -> AppResult<()> {
        let (changes, _) = self
            .conn
            .execute(
                "DELETE FROM machines WHERE machine_id = ?1",
                &[SqlValue::from(machine_id)],
            )
            .map_err(AppError::internal)?;
        if changes == 0 {
            return Err(AppError::not_found(format!(
                "machine '{machine_id}' not found"
            )));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_hello(
        &self,
        machine_id: &str,
        version: &str,
        current_revision: u64,
        os: &str,
        arch: &str,
        host_info: Option<&HostInfo>,
        protocols: &[String],
        transports: &[String],
        remote_addr: &str,
    ) -> AppResult<()> {
        let now = Utc::now().timestamp();
        let protocols_json = serde_json::to_string(protocols).unwrap_or_else(|_| "[]".to_string());
        let transports_json =
            serde_json::to_string(transports).unwrap_or_else(|_| "[]".to_string());

        let has_host_info = host_info.is_some();
        let effective_os = if !os.is_empty() {
            os
        } else {
            host_info.map(|h| h.os.as_str()).unwrap_or("")
        };
        let effective_arch = if !arch.is_empty() {
            arch
        } else {
            host_info.map(|h| h.arch.as_str()).unwrap_or("")
        };

        let os_name = host_info.and_then(|h| h.os_name.as_deref());
        let kernel_version = host_info.and_then(|h| h.kernel_version.as_deref());
        let cpu_model = host_info.and_then(|h| h.cpu_model.as_deref());
        let cpu_cores = host_info.and_then(|h| h.cpu_cores);
        let virtualization = host_info.and_then(|h| h.virtualization.as_deref());
        let tcp_cc = host_info.and_then(|h| h.tcp_cc.as_deref());
        let ipv4 = host_info.and_then(|h| h.ipv4.as_deref());
        let ipv6 = host_info.and_then(|h| h.ipv6.as_deref());
        let mem_total_bytes = host_info.and_then(|h| h.mem_total_bytes);
        let swap_total_bytes = host_info.and_then(|h| h.swap_total_bytes);
        let disk_total_bytes = host_info.and_then(|h| h.disk_total_bytes);

        self.conn
            .execute(
                "UPDATE machines
                 SET agent_version = ?1,
                     applied_revision = ?2,
                     os = CASE WHEN ?3 != '' THEN ?3 ELSE os END,
                     arch = CASE WHEN ?4 != '' THEN ?4 ELSE arch END,
                     supported_protocols_json = ?5,
                     supported_transports_json = ?6,
                     remote_addr = ?7,
                     os_name = CASE WHEN ?10 = 1 THEN ?11 ELSE os_name END,
                     kernel_version = CASE WHEN ?10 = 1 THEN ?12 ELSE kernel_version END,
                     cpu_model = CASE WHEN ?10 = 1 THEN ?13 ELSE cpu_model END,
                     cpu_cores = CASE WHEN ?10 = 1 THEN ?14 ELSE cpu_cores END,
                     virtualization = CASE WHEN ?10 = 1 THEN ?15 ELSE virtualization END,
                     tcp_cc = CASE WHEN ?10 = 1 THEN ?16 ELSE tcp_cc END,
                     ipv4 = CASE WHEN ?10 = 1 THEN ?17 ELSE ipv4 END,
                     ipv6 = CASE WHEN ?10 = 1 THEN ?18 ELSE ipv6 END,
                     mem_total_bytes = COALESCE(?19, mem_total_bytes),
                     swap_total_bytes = COALESCE(?20, swap_total_bytes),
                     disk_total_bytes = COALESCE(?21, disk_total_bytes),
                     net_rx_bps = NULL,
                     net_tx_bps = NULL,
                     last_seen_at = ?8,
                     updated_at = ?8
                 WHERE machine_id = ?9",
                &[
                    SqlValue::from(version),
                    SqlValue::from(current_revision),
                    SqlValue::from(effective_os),
                    SqlValue::from(effective_arch),
                    SqlValue::from(protocols_json),
                    SqlValue::from(transports_json),
                    SqlValue::from(remote_addr),
                    SqlValue::from(now),
                    SqlValue::from(machine_id),
                    SqlValue::from(has_host_info),
                    SqlValue::from(os_name),
                    SqlValue::from(kernel_version),
                    SqlValue::from(cpu_model),
                    SqlValue::from(cpu_cores),
                    SqlValue::from(virtualization),
                    SqlValue::from(tcp_cc),
                    SqlValue::from(ipv4),
                    SqlValue::from(ipv6),
                    SqlValue::from(mem_total_bytes),
                    SqlValue::from(swap_total_bytes),
                    SqlValue::from(disk_total_bytes),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn record_metrics_batch(
        &self,
        machine_id: &str,
        current_revision: u64,
        system: &SystemStats,
        nodes: &[NodeMetricsDelta],
    ) -> AppResult<()> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                tx.execute(
                    "UPDATE machines
                     SET applied_revision = ?1,
                         uptime_secs = ?2,
                         host_uptime_secs = COALESCE(?3, host_uptime_secs),
                         cpu_percent = COALESCE(?4, cpu_percent),
                         load_1m = COALESCE(?5, load_1m),
                         load_5m = COALESCE(?6, load_5m),
                         load_15m = COALESCE(?7, load_15m),
                         processes = COALESCE(?8, processes),
                         mem_total_kb = COALESCE(?9, mem_total_kb),
                         mem_avail_kb = COALESCE(?10, mem_avail_kb),
                         mem_total_bytes = COALESCE(?11, mem_total_bytes),
                         mem_used_bytes = COALESCE(?12, mem_used_bytes),
                         swap_total_bytes = COALESCE(?13, swap_total_bytes),
                         swap_used_bytes = COALESCE(?14, swap_used_bytes),
                         disk_total_bytes = COALESCE(?15, disk_total_bytes),
                         disk_used_bytes = COALESCE(?16, disk_used_bytes),
                         net_rx_bps = COALESCE(?17, net_rx_bps),
                         net_tx_bps = COALESCE(?18, net_tx_bps),
                         net_total_rx_bytes = COALESCE(?19, net_total_rx_bytes),
                         net_total_tx_bytes = COALESCE(?20, net_total_tx_bytes),
                         tcp_conns = COALESCE(?21, tcp_conns),
                         udp_conns = COALESCE(?22, udp_conns),
                         os = CASE WHEN ?23 != '' THEN ?23 ELSE os END,
                         arch = CASE WHEN ?24 != '' THEN ?24 ELSE arch END,
                         last_seen_at = ?25,
                         updated_at = ?25
                     WHERE machine_id = ?26",
                    &[
                        SqlValue::from(current_revision),
                        SqlValue::from(system.uptime_secs),
                        SqlValue::from(system.host_uptime_secs),
                        SqlValue::from(system.cpu_percent),
                        SqlValue::from(system.load_1m),
                        SqlValue::from(system.load_5m),
                        SqlValue::from(system.load_15m),
                        SqlValue::from(system.processes),
                        SqlValue::from(system.mem_total_kb),
                        SqlValue::from(system.mem_avail_kb),
                        SqlValue::from(system.mem_total_bytes),
                        SqlValue::from(system.mem_used_bytes),
                        SqlValue::from(system.swap_total_bytes),
                        SqlValue::from(system.swap_used_bytes),
                        SqlValue::from(system.disk_total_bytes),
                        SqlValue::from(system.disk_used_bytes),
                        SqlValue::from(system.net_rx_bps),
                        SqlValue::from(system.net_tx_bps),
                        SqlValue::from(system.net_total_rx_bytes),
                        SqlValue::from(system.net_total_tx_bytes),
                        SqlValue::from(system.tcp_conns),
                        SqlValue::from(system.udp_conns),
                        SqlValue::from(system.os.as_str()),
                        SqlValue::from(system.arch.as_str()),
                        SqlValue::from(now),
                        SqlValue::from(machine_id),
                    ],
                )?;

                for node in nodes {
                    let online_users_json =
                        serde_json::to_string(&node.users).unwrap_or_else(|_| "[]".to_string());
                    tx.execute(
                        "UPDATE nodes
                         SET runtime_status = CASE WHEN enabled = 1 THEN ?1 ELSE 'disabled' END,
                             runtime_error = ?2,
                             active_conns = ?3,
                             total_conns = ?4,
                             total_up = total_up + ?5,
                             total_down = total_down + ?6,
                             online_users_json = ?7,
                             last_report_at = ?8,
                             updated_at = ?8
                         WHERE id = ?9 AND machine_id = ?10",
                        &[
                            SqlValue::from(node.status.as_str()),
                            SqlValue::from(node.error.clone()),
                            SqlValue::from(node.active_conns),
                            SqlValue::from(node.total_conns),
                            SqlValue::from(node.total_up),
                            SqlValue::from(node.total_down),
                            SqlValue::from(online_users_json),
                            SqlValue::from(now),
                            SqlValue::from(node.node_id),
                            SqlValue::from(machine_id),
                        ],
                    )?;
                }
                Ok(())
            })
            .map_err(AppError::internal)
    }
}

fn opt_u64(r: &SqlRow, idx: usize) -> AppResult<Option<u64>> {
    Ok(r.get_opt_i64(idx)
        .map_err(AppError::internal)?
        .map(|v| v as u64))
}

fn opt_u32(r: &SqlRow, idx: usize) -> AppResult<Option<u32>> {
    Ok(r.get_opt_i64(idx)
        .map_err(AppError::internal)?
        .map(|v| v as u32))
}

fn row_to_entity(r: SqlRow) -> AppResult<MachineEntity> {
    Ok(MachineEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        machine_id: r.get_string(1).map_err(AppError::internal)?,
        name: r.get_string(2).map_err(AppError::internal)?,
        token: r.get_string(3).map_err(AppError::internal)?,
        remark: r.get_string(4).map_err(AppError::internal)?,
        region: r.get_opt_string(5).map_err(AppError::internal)?,
        traffic_limit_bytes: opt_u64(&r, 6)?,
        expires_at: r.get_opt_i64(7).map_err(AppError::internal)?,
        desired_revision: r.get_i64(8).map_err(AppError::internal)? as u64,
        applied_revision: r.get_i64(9).map_err(AppError::internal)? as u64,
        routing_json: r.get_opt_string(10).map_err(AppError::internal)?,
        agent_version: r.get_opt_string(11).map_err(AppError::internal)?,
        os: r.get_opt_string(12).map_err(AppError::internal)?,
        arch: r.get_opt_string(13).map_err(AppError::internal)?,
        os_name: r.get_opt_string(14).map_err(AppError::internal)?,
        kernel_version: r.get_opt_string(15).map_err(AppError::internal)?,
        cpu_model: r.get_opt_string(16).map_err(AppError::internal)?,
        cpu_cores: opt_u32(&r, 17)?,
        virtualization: r.get_opt_string(18).map_err(AppError::internal)?,
        tcp_cc: r.get_opt_string(19).map_err(AppError::internal)?,
        ipv4: r.get_opt_string(20).map_err(AppError::internal)?,
        ipv6: r.get_opt_string(21).map_err(AppError::internal)?,
        supported_protocols_json: r.get_string(22).map_err(AppError::internal)?,
        supported_transports_json: r.get_string(23).map_err(AppError::internal)?,
        uptime_secs: opt_u64(&r, 24)?,
        host_uptime_secs: opt_u64(&r, 25)?,
        cpu_percent: r.get_opt_f64(26).map_err(AppError::internal)?,
        load_1m: r.get_opt_f64(27).map_err(AppError::internal)?,
        load_5m: r.get_opt_f64(28).map_err(AppError::internal)?,
        load_15m: r.get_opt_f64(29).map_err(AppError::internal)?,
        processes: opt_u32(&r, 30)?,
        mem_total_kb: opt_u64(&r, 31)?,
        mem_avail_kb: opt_u64(&r, 32)?,
        mem_total_bytes: opt_u64(&r, 33)?,
        mem_used_bytes: opt_u64(&r, 34)?,
        swap_total_bytes: opt_u64(&r, 35)?,
        swap_used_bytes: opt_u64(&r, 36)?,
        disk_total_bytes: opt_u64(&r, 37)?,
        disk_used_bytes: opt_u64(&r, 38)?,
        net_rx_bps: opt_u64(&r, 39)?,
        net_tx_bps: opt_u64(&r, 40)?,
        net_total_rx_bytes: opt_u64(&r, 41)?,
        net_total_tx_bytes: opt_u64(&r, 42)?,
        tcp_conns: opt_u64(&r, 43)?,
        udp_conns: opt_u64(&r, 44)?,
        remote_addr: r.get_opt_string(45).map_err(AppError::internal)?,
        last_seen_at: r.get_opt_i64(46).map_err(AppError::internal)?,
        created_at: r.get_i64(47).map_err(AppError::internal)?,
        updated_at: r.get_i64(48).map_err(AppError::internal)?,
    })
}
