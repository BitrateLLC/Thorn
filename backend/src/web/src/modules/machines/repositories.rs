use crate::modules::subscriptions::repositories::credit_usage;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::live::{Live, Topic};
use crate::shared::rose_protocol::{HostInfo, NodeMetricsDelta, SystemStats};
use chrono::{Local, Utc};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use thorn_data::entities::MachineEntity;
use thorn_data::{Database, SqlRow, SqlValue};

/// What [`MachineRepository::record_metrics_batch`] did with a batch.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MetricsOutcome {
    /// False when the batch was already committed earlier (replayed after a lost ACK).
    pub applied: bool,
    /// Users who may no longer use their subscription and must be removed from the nodes.
    pub evict: Vec<i64>,
}

const MACHINE_SELECT_COLUMNS: &str = "id, machine_id, name, token, remark,
    region, public_host, traffic_limit_bytes, expires_at,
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
    remote_addr, last_seen_at, archived_up, archived_down, created_at, updated_at,
    sync_errors_json";

const METRICS_DEDUP_RETENTION_SECS: i64 = 7 * 24 * 3600;
const METRICS_DEDUP_PRUNE_INTERVAL_SECS: i64 = 3600;

#[derive(Clone)]
pub struct MachineRepository {
    conn: Database,
    live: Live,
    last_dedup_prune_at: Arc<AtomicI64>,
}

impl MachineRepository {
    pub fn new(conn: Database, live: Live) -> Self {
        Self {
            conn,
            live,
            last_dedup_prune_at: Arc::new(AtomicI64::new(0)),
        }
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
        public_host: Option<&str>,
        traffic_limit_bytes: Option<u64>,
        expires_at: Option<i64>,
    ) -> AppResult<MachineEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "INSERT INTO machines (
                     machine_id, name, token, remark,
                     region, public_host, traffic_limit_bytes, expires_at,
                     created_at, updated_at
                 )
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                &[
                    SqlValue::from(machine_id),
                    SqlValue::from(name),
                    SqlValue::from(token),
                    SqlValue::from(remark),
                    SqlValue::from(region),
                    SqlValue::from(public_host),
                    SqlValue::from(traffic_limit_bytes),
                    SqlValue::from(expires_at),
                    SqlValue::from(now),
                    SqlValue::from(now),
                ],
            )
            .map_err(AppError::from_db)?;
        self.live.changed(Topic::Machines);
        self.require(machine_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &self,
        machine_id: &str,
        name: &str,
        remark: &str,
        region: Option<&str>,
        public_host: Option<&str>,
        traffic_limit_bytes: Option<u64>,
        expires_at: Option<i64>,
    ) -> AppResult<MachineEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "UPDATE machines
                 SET name = ?1,
                     remark = ?2,
                     region = ?3,
                     public_host = ?4,
                     traffic_limit_bytes = ?5,
                     expires_at = ?6,
                     updated_at = ?7
                 WHERE machine_id = ?8",
                &[
                    SqlValue::from(name),
                    SqlValue::from(remark),
                    SqlValue::from(region),
                    SqlValue::from(public_host),
                    SqlValue::from(traffic_limit_bytes),
                    SqlValue::from(expires_at),
                    SqlValue::from(now),
                    SqlValue::from(machine_id),
                ],
            )
            .map_err(AppError::internal)?;
        self.live.changed(Topic::Machines);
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
        self.live.changed(Topic::Machines);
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
        self.live.changed(Topic::Machines);
        self.require(machine_id)
    }

    /// Marks the machine's desired state as changed when it changed without a node edit.
    pub fn bump_revision(&self, machine_id: &str) -> AppResult<()> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "UPDATE machines SET desired_revision = desired_revision + 1, updated_at = ?1
                 WHERE machine_id = ?2",
                &[SqlValue::from(now), SqlValue::from(machine_id)],
            )
            .map_err(AppError::internal)?;
        self.live.changed(Topic::Machines);
        Ok(())
    }

    pub fn delete(&self, machine_id: &str) -> AppResult<()> {
        let deleted = self
            .conn
            .transaction(|tx| {
                // Explicit cleanup in addition to ON DELETE CASCADE for DBs created before FK was added.
                tx.execute(
                    "DELETE FROM metrics_batches WHERE machine_id = ?1",
                    &[SqlValue::from(machine_id)],
                )?;
                let (changes, _) = tx.execute(
                    "DELETE FROM machines WHERE machine_id = ?1",
                    &[SqlValue::from(machine_id)],
                )?;
                Ok(changes)
            })
            .map_err(AppError::internal)?;
        if deleted == 0 {
            return Err(AppError::not_found(format!(
                "machine '{machine_id}' not found"
            )));
        }
        self.live.changed(Topic::Machines);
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
        self.live.changed(Topic::Machines);
        Ok(())
    }

    /// Persists host telemetry and atomically deduplicates + applies node traffic deltas and
    /// the subscription usage (`(user_id, up, down)`) that comes with them, so a batch is
    /// either counted everywhere or not at all and then sent again.
    #[allow(clippy::too_many_arguments)]
    pub fn record_metrics_batch(
        &self,
        machine_id: &str,
        boot_id: &str,
        batch_id: u64,
        current_revision: u64,
        system: &SystemStats,
        nodes: &[NodeMetricsDelta],
        usage: &[(i64, u64, u64)],
        sync_errors_json: &str,
    ) -> AppResult<MetricsOutcome> {
        let now = Utc::now().timestamp();
        let outcome = self
            .conn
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
                         updated_at = ?25,
                         sync_errors_json = ?27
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
                        SqlValue::from(sync_errors_json),
                    ],
                )?;

                let last_prune = self.last_dedup_prune_at.load(Ordering::Relaxed);
                let should_prune = now - last_prune >= METRICS_DEDUP_PRUNE_INTERVAL_SECS
                    && self
                        .last_dedup_prune_at
                        .compare_exchange(last_prune, now, Ordering::Relaxed, Ordering::Relaxed)
                        .is_ok();
                if should_prune {
                    let cutoff = now - METRICS_DEDUP_RETENTION_SECS;
                    let _ = tx.execute(
                        "DELETE FROM metrics_batches WHERE applied_at < ?1",
                        &[SqlValue::from(cutoff)],
                    );
                }

                if nodes.is_empty() {
                    return Ok(MetricsOutcome {
                        applied: true,
                        ..Default::default()
                    });
                }

                // Atomic deduplication check inside the same transaction as byte accounting.
                let (inserted, _) = tx.execute(
                    "INSERT INTO metrics_batches (machine_id, agent_boot_id, batch_id, applied_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT DO NOTHING",
                    &[
                        SqlValue::from(machine_id),
                        SqlValue::from(boot_id),
                        SqlValue::from(batch_id),
                        SqlValue::from(now),
                    ],
                )?;
                if inserted == 0 {
                    return Ok(MetricsOutcome::default());
                }

                let (mut day_up, mut day_down) = (0u64, 0u64);
                for node in nodes {
                    day_up = day_up.saturating_add(node.total_up);
                    day_down = day_down.saturating_add(node.total_down);
                    let online_users_json =
                        serde_json::to_string(&node.users).unwrap_or_else(|_| "[]".to_string());
                    let (changes, _) = tx.execute(
                        "UPDATE nodes
                         SET runtime_status = CASE WHEN enabled = 1 THEN ?1 ELSE 'disabled' END,
                             runtime_error = CASE WHEN enabled = 1 THEN ?2 ELSE NULL END,
                             active_conns = CASE WHEN enabled = 1 THEN ?3 ELSE 0 END,
                             total_conns = CASE WHEN enabled = 1 THEN ?4 ELSE total_conns END,
                             total_up = total_up + ?5,
                             total_down = total_down + ?6,
                             online_users_json = CASE WHEN enabled = 1 THEN ?7 ELSE '[]' END,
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
                    // Late final delta for a recently deleted node: credit into machine archived totals.
                    if changes == 0 && (node.total_up > 0 || node.total_down > 0) {
                        tx.execute(
                            "UPDATE machines
                             SET archived_up = archived_up + ?1,
                                 archived_down = archived_down + ?2
                             WHERE machine_id = ?3",
                            &[
                                SqlValue::from(node.total_up),
                                SqlValue::from(node.total_down),
                                SqlValue::from(machine_id),
                            ],
                        )?;
                    }
                }
                // Same transaction as the per-node totals, so a replayed batch is never counted twice.
                if day_up > 0 || day_down > 0 {
                    tx.execute(
                        "INSERT INTO traffic_daily (day, machine_id, up, down) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(day, machine_id)
                         DO UPDATE SET up = traffic_daily.up + excluded.up, down = traffic_daily.down + excluded.down",
                        &[
                            SqlValue::from(Local::now().format("%Y-%m-%d").to_string()),
                            SqlValue::from(machine_id),
                            SqlValue::from(day_up),
                            SqlValue::from(day_down),
                        ],
                    )?;
                }
                Ok(MetricsOutcome {
                    applied: true,
                    evict: credit_usage(tx, usage, now)?,
                })
            })
            .map_err(AppError::internal)?;
        self.live.changed(Topic::Metrics);
        Ok(outcome)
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
        public_host: r.get_opt_string(6).map_err(AppError::internal)?,
        traffic_limit_bytes: opt_u64(&r, 7)?,
        expires_at: r.get_opt_i64(8).map_err(AppError::internal)?,
        desired_revision: r.get_i64(9).map_err(AppError::internal)? as u64,
        applied_revision: r.get_i64(10).map_err(AppError::internal)? as u64,
        routing_json: r.get_opt_string(11).map_err(AppError::internal)?,
        agent_version: r.get_opt_string(12).map_err(AppError::internal)?,
        os: r.get_opt_string(13).map_err(AppError::internal)?,
        arch: r.get_opt_string(14).map_err(AppError::internal)?,
        os_name: r.get_opt_string(15).map_err(AppError::internal)?,
        kernel_version: r.get_opt_string(16).map_err(AppError::internal)?,
        cpu_model: r.get_opt_string(17).map_err(AppError::internal)?,
        cpu_cores: opt_u32(&r, 18)?,
        virtualization: r.get_opt_string(19).map_err(AppError::internal)?,
        tcp_cc: r.get_opt_string(20).map_err(AppError::internal)?,
        ipv4: r.get_opt_string(21).map_err(AppError::internal)?,
        ipv6: r.get_opt_string(22).map_err(AppError::internal)?,
        supported_protocols_json: r.get_string(23).map_err(AppError::internal)?,
        supported_transports_json: r.get_string(24).map_err(AppError::internal)?,
        uptime_secs: opt_u64(&r, 25)?,
        host_uptime_secs: opt_u64(&r, 26)?,
        cpu_percent: r.get_opt_f64(27).map_err(AppError::internal)?,
        load_1m: r.get_opt_f64(28).map_err(AppError::internal)?,
        load_5m: r.get_opt_f64(29).map_err(AppError::internal)?,
        load_15m: r.get_opt_f64(30).map_err(AppError::internal)?,
        processes: opt_u32(&r, 31)?,
        mem_total_kb: opt_u64(&r, 32)?,
        mem_avail_kb: opt_u64(&r, 33)?,
        mem_total_bytes: opt_u64(&r, 34)?,
        mem_used_bytes: opt_u64(&r, 35)?,
        swap_total_bytes: opt_u64(&r, 36)?,
        swap_used_bytes: opt_u64(&r, 37)?,
        disk_total_bytes: opt_u64(&r, 38)?,
        disk_used_bytes: opt_u64(&r, 39)?,
        net_rx_bps: opt_u64(&r, 40)?,
        net_tx_bps: opt_u64(&r, 41)?,
        net_total_rx_bytes: opt_u64(&r, 42)?,
        net_total_tx_bytes: opt_u64(&r, 43)?,
        tcp_conns: opt_u64(&r, 44)?,
        udp_conns: opt_u64(&r, 45)?,
        remote_addr: r.get_opt_string(46).map_err(AppError::internal)?,
        last_seen_at: r.get_opt_i64(47).map_err(AppError::internal)?,
        archived_up: r.get_i64(48).map_err(AppError::internal)? as u64,
        archived_down: r.get_i64(49).map_err(AppError::internal)? as u64,
        created_at: r.get_i64(50).map_err(AppError::internal)?,
        updated_at: r.get_i64(51).map_err(AppError::internal)?,
        sync_errors_json: r.get_string(52).map_err(AppError::internal)?,
    })
}
