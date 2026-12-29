use crate::modules::balance::{self, ledger};
use crate::modules::subscriptions::terms::{self, Activation, Term, TrafficReset};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::tx::Tx;
use chrono::Utc;
use thorn_data::entities::{
    SubEndpointEntity, SubOrderEntity, SubPlanEntity, SubTemplateEntity, UserSubscriptionEntity,
};
use thorn_data::{Database, SqlRow, SqlTx, SqlValue};

/// Adds traffic (`(user_id, up, down)`) to subscriptions inside `tx`, and ends those that ran
/// out of time or quota. Returns the users to remove from the nodes.
pub(crate) fn credit_usage(
    tx: &SqlTx<'_>,
    deltas: &[(i64, u64, u64)],
    now: i64,
) -> Result<Vec<i64>, String> {
    let mut needs_eviction = Vec::new();
    for &(user_id, up, down) in deltas {
        if up == 0 && down == 0 {
            continue;
        }
        let (updated, _) = tx.execute(
            "UPDATE user_subscriptions
             SET used_up = used_up + ?1,
                 used_down = used_down + ?2,
                 updated_at = ?3
             WHERE user_id = ?4",
            &[
                SqlValue::from(up),
                SqlValue::from(down),
                SqlValue::from(now),
                SqlValue::from(user_id),
            ],
        )?;
        if updated == 0 {
            // Subscription was deleted yet an agent still has stale credentials -> evict.
            needs_eviction.push(user_id);
            continue;
        }
        let (expired_changes, _) = tx.execute(
            "UPDATE user_subscriptions
             SET status = 'expired', updated_at = ?1
             WHERE user_id = ?2 AND status = 'active'
               AND expires_at IS NOT NULL AND expires_at <= ?1",
            &[SqlValue::from(now), SqlValue::from(user_id)],
        )?;
        let (quota_changes, _) = tx.execute(
            "UPDATE user_subscriptions
             SET status = 'quota_exceeded', updated_at = ?1
             WHERE user_id = ?2 AND status = 'active'
               AND traffic_limit_bytes IS NOT NULL
               AND (used_up + used_down) >= traffic_limit_bytes",
            &[SqlValue::from(now), SqlValue::from(user_id)],
        )?;
        if expired_changes > 0 || quota_changes > 0 {
            needs_eviction.push(user_id);
            continue;
        }
        // Self-healing check: if subscription is already non-active or user is disabled, evict!
        let state_row = tx.query_one(
            "SELECT s.status, COALESCE(u.enabled, 0)
             FROM user_subscriptions s
             LEFT JOIN users u ON u.id = s.user_id
             WHERE s.user_id = ?1",
            &[SqlValue::from(user_id)],
        )?;
        let still_active = match state_row {
            Some(r) => r.get_string(0)? == "active" && r.get_i64(1)? != 0,
            None => false,
        };
        if !still_active {
            needs_eviction.push(user_id);
        }
    }
    Ok(needs_eviction)
}

/// An order about to be inserted by [`SubscriptionRepository::insert_order_checked`].
pub struct NewOrder<'a> {
    pub order_no: &'a str,
    pub user_id: i64,
    pub plan_id: i64,
    /// The plan's own price; 0 marks a free plan and its single-claim rules.
    pub list_price_cents: i64,
    /// What the user pays after the coupon.
    pub amount_cents: i64,
    pub currency: &'a str,
    /// Months bought; 0 for a plan sold for a fixed term.
    pub months: i64,
    pub payment_provider: &'a str,
    pub metadata_json: &'a str,
    pub max_pending_per_user: usize,
    pub coupon: Option<OrderCoupon<'a>>,
}

/// The coupon applied to a new order, with the limits checked when it is inserted.
pub struct OrderCoupon<'a> {
    pub id: i64,
    pub code: &'a str,
    pub discount_cents: i64,
    pub max_uses: Option<i64>,
    pub per_user_limit: Option<i64>,
}

#[derive(Clone)]
pub struct SubscriptionRepository {
    conn: Database,
}

impl SubscriptionRepository {
    pub fn new(conn: Database) -> Self {
        Self { conn }
    }

    // ---- Endpoints ----

    pub fn list_endpoints(&self) -> AppResult<Vec<SubEndpointEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT id, name, mode, node_id, chain_node_ids_json, host_override, port_override,
                        sni_override, fingerprint, skip_cert_verify, rate_multiplier, sort_order,
                        enabled, client_overrides_json, remark, created_at, updated_at,
                        relay_node_id, relay_proxy_protocol, relay_external, relay_trusted_ips_json
                 FROM sub_endpoints
                 ORDER BY sort_order ASC, id ASC",
                &[],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_endpoint).collect()
    }

    pub fn get_endpoint(&self, id: i64) -> AppResult<Option<SubEndpointEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, name, mode, node_id, chain_node_ids_json, host_override, port_override,
                        sni_override, fingerprint, skip_cert_verify, rate_multiplier, sort_order,
                        enabled, client_overrides_json, remark, created_at, updated_at,
                        relay_node_id, relay_proxy_protocol, relay_external, relay_trusted_ips_json
                 FROM sub_endpoints WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_endpoint).transpose()
    }

    pub fn require_endpoint(&self, id: i64) -> AppResult<SubEndpointEntity> {
        self.get_endpoint(id)?
            .ok_or_else(|| AppError::not_found(format!("subscription endpoint #{id} not found")))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_endpoint(
        &self,
        name: &str,
        mode: &str,
        node_id: Option<i64>,
        chain_node_ids_json: &str,
        host_override: Option<&str>,
        port_override: Option<u16>,
        sni_override: Option<&str>,
        fingerprint: Option<&str>,
        skip_cert_verify: bool,
        rate_multiplier: f64,
        sort_order: i64,
        enabled: bool,
        client_overrides_json: &str,
        remark: &str,
    ) -> AppResult<SubEndpointEntity> {
        let now = Utc::now().timestamp();
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO sub_endpoints (
                    name, mode, node_id, chain_node_ids_json, host_override, port_override,
                    sni_override, fingerprint, skip_cert_verify, rate_multiplier, sort_order,
                    enabled, client_overrides_json, remark, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
                &[
                    SqlValue::from(name),
                    SqlValue::from(mode),
                    SqlValue::from(node_id),
                    SqlValue::from(chain_node_ids_json),
                    SqlValue::from(host_override),
                    SqlValue::from(port_override.map(|p| p as i64)),
                    SqlValue::from(sni_override),
                    SqlValue::from(fingerprint),
                    SqlValue::from(skip_cert_verify),
                    SqlValue::from(rate_multiplier),
                    SqlValue::from(sort_order),
                    SqlValue::from(enabled),
                    SqlValue::from(client_overrides_json),
                    SqlValue::from(remark),
                    SqlValue::from(now),
                ],
            )
            .map_err(AppError::from_db)?;
        self.require_endpoint(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_endpoint(
        &self,
        id: i64,
        name: &str,
        mode: &str,
        node_id: Option<i64>,
        chain_node_ids_json: &str,
        host_override: Option<&str>,
        port_override: Option<u16>,
        sni_override: Option<&str>,
        fingerprint: Option<&str>,
        skip_cert_verify: bool,
        rate_multiplier: f64,
        sort_order: i64,
        enabled: bool,
        client_overrides_json: &str,
        remark: &str,
    ) -> AppResult<SubEndpointEntity> {
        let now = Utc::now().timestamp();
        let (changes, _) = self
            .conn
            .execute(
                "UPDATE sub_endpoints
                 SET name = ?1, mode = ?2, node_id = ?3, chain_node_ids_json = ?4,
                     host_override = ?5, port_override = ?6, sni_override = ?7,
                     fingerprint = ?8, skip_cert_verify = ?9, rate_multiplier = ?10,
                     sort_order = ?11, enabled = ?12, client_overrides_json = ?13,
                     remark = ?14, updated_at = ?15
                 WHERE id = ?16",
                &[
                    SqlValue::from(name),
                    SqlValue::from(mode),
                    SqlValue::from(node_id),
                    SqlValue::from(chain_node_ids_json),
                    SqlValue::from(host_override),
                    SqlValue::from(port_override.map(|p| p as i64)),
                    SqlValue::from(sni_override),
                    SqlValue::from(fingerprint),
                    SqlValue::from(skip_cert_verify),
                    SqlValue::from(rate_multiplier),
                    SqlValue::from(sort_order),
                    SqlValue::from(enabled),
                    SqlValue::from(client_overrides_json),
                    SqlValue::from(remark),
                    SqlValue::from(now),
                    SqlValue::from(id),
                ],
            )
            .map_err(AppError::from_db)?;
        if changes == 0 {
            return Err(AppError::not_found(format!(
                "subscription endpoint #{id} not found"
            )));
        }
        self.require_endpoint(id)
    }

    /// Records how a `forward` route is entered: its managed relay listener, or an external
    /// forwarder with the addresses trusted to announce clients (`None` / `[]` clear them).
    pub fn set_endpoint_relay(
        &self,
        id: i64,
        relay_node_id: Option<i64>,
        proxy_protocol: bool,
        external: bool,
        trusted_ips_json: &str,
    ) -> AppResult<SubEndpointEntity> {
        self.conn
            .execute(
                "UPDATE sub_endpoints
                 SET relay_node_id = ?1, relay_proxy_protocol = ?2, relay_external = ?3,
                     relay_trusted_ips_json = ?4
                 WHERE id = ?5",
                &[
                    SqlValue::from(relay_node_id),
                    SqlValue::from(proxy_protocol),
                    SqlValue::from(external),
                    SqlValue::from(trusted_ips_json),
                    SqlValue::from(id),
                ],
            )
            .map_err(AppError::from_db)?;
        self.require_endpoint(id)
    }

    pub fn reorder_endpoints(&self, ids: &[i64]) -> AppResult<()> {
        self.conn
            .transaction(|tx| {
                for (i, id) in ids.iter().enumerate() {
                    tx.execute(
                        "UPDATE sub_endpoints SET sort_order = ?1 WHERE id = ?2",
                        &[SqlValue::from(i as i64 + 1), SqlValue::from(*id)],
                    )?;
                }
                Ok(())
            })
            .map_err(AppError::internal)
    }

    pub fn delete_endpoint(&self, id: i64) -> AppResult<()> {
        let now = Utc::now().timestamp();
        let changes = self
            .conn
            .transaction(|tx| {
                let (deleted, _) = tx.execute(
                    "DELETE FROM sub_endpoints WHERE id = ?1",
                    &[SqlValue::from(id)],
                )?;
                if deleted == 0 {
                    return Ok(0);
                }
                // Cascade-remove the deleted endpoint ID from all plan endpoint_ids_json arrays.
                let plan_rows = tx.query("SELECT id, endpoint_ids_json FROM sub_plans", &[])?;
                for row in plan_rows {
                    let pid = row.get_i64(0)?;
                    let raw = row.get_string(1)?;
                    let mut ids: Vec<i64> = serde_json::from_str(&raw).unwrap_or_default();
                    let before = ids.len();
                    ids.retain(|&x| x != id);
                    if ids.len() != before {
                        let updated_json =
                            serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into());
                        tx.execute(
                            "UPDATE sub_plans SET endpoint_ids_json = ?1, updated_at = ?2 WHERE id = ?3",
                            &[
                                SqlValue::from(updated_json),
                                SqlValue::from(now),
                                SqlValue::from(pid),
                            ],
                        )?;
                    }
                }
                Ok(deleted)
            })
            .map_err(AppError::internal)?;
        if changes == 0 {
            return Err(AppError::not_found(format!(
                "subscription endpoint #{id} not found"
            )));
        }
        Ok(())
    }

    /// Makes `endpoint_id` belong to exactly `plan_ids`: appended to plans that lack it and
    /// removed from the others, in one transaction. Returns whether any plan changed.
    pub fn set_endpoint_plans(&self, endpoint_id: i64, plan_ids: &[i64]) -> AppResult<bool> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                let mut changed = false;
                let plan_rows = tx.query("SELECT id, endpoint_ids_json FROM sub_plans", &[])?;
                for row in plan_rows {
                    let pid = row.get_i64(0)?;
                    let raw = row.get_string(1)?;
                    let mut ids: Vec<i64> = serde_json::from_str(&raw).unwrap_or_default();
                    let has = ids.contains(&endpoint_id);
                    let want = plan_ids.contains(&pid);
                    if has == want {
                        continue;
                    }
                    if want {
                        ids.push(endpoint_id);
                    } else {
                        ids.retain(|&x| x != endpoint_id);
                    }
                    let updated_json = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into());
                    tx.execute(
                        "UPDATE sub_plans SET endpoint_ids_json = ?1, updated_at = ?2 WHERE id = ?3",
                        &[
                            SqlValue::from(updated_json),
                            SqlValue::from(now),
                            SqlValue::from(pid),
                        ],
                    )?;
                    changed = true;
                }
                Ok(changed)
            })
            .map_err(AppError::internal)
    }

    /// Cleans a deleted physical node ID out of `sub_endpoints.chain_node_ids_json` and disables
    /// any endpoint that no longer has enough hops (`< 1` for direct, `< 2` for chain).
    pub fn cleanup_deleted_node(&self, node_id: i64) -> AppResult<usize> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                let rows = tx.query(
                    "SELECT id, mode, node_id, chain_node_ids_json, enabled FROM sub_endpoints",
                    &[],
                )?;
                let mut affected = 0usize;
                for row in rows {
                    let eid = row.get_i64(0)?;
                    let mode = row.get_string(1)?;
                    let cur_node_id = row.get_opt_i64(2)?;
                    let raw_chain = row.get_string(3)?;
                    let cur_enabled = row.get_i64(4)? != 0;

                    let mut chain: Vec<i64> = serde_json::from_str(&raw_chain).unwrap_or_default();
                    let had_in_chain = chain.contains(&node_id);
                    let had_in_col = cur_node_id == Some(node_id);
                    if !had_in_chain && !had_in_col {
                        continue;
                    }
                    chain.retain(|&x| x != node_id);
                    let next_node_id = chain.last().copied();
                    // Never silently collapse a multi-hop chain when any hop is deleted (e.g. turning
                    // a relay node into an unexpected exit node); always disable chain endpoints for review.
                    let next_enabled = if mode == "chain" {
                        false
                    } else {
                        cur_enabled && !chain.is_empty()
                    };
                    let chain_json = serde_json::to_string(&chain).unwrap_or_else(|_| "[]".into());
                    tx.execute(
                        "UPDATE sub_endpoints
                         SET node_id = ?1, chain_node_ids_json = ?2, enabled = ?3, updated_at = ?4
                         WHERE id = ?5",
                        &[
                            SqlValue::from(next_node_id),
                            SqlValue::from(chain_json),
                            SqlValue::from(next_enabled),
                            SqlValue::from(now),
                            SqlValue::from(eid),
                        ],
                    )?;
                    affected += 1;
                }
                Ok(affected)
            })
            .map_err(AppError::internal)
    }

    // ---- Plans ----

    pub fn list_plans(&self, only_visible_enabled: bool) -> AppResult<Vec<SubPlanEntity>> {
        let sql = if only_visible_enabled {
            "SELECT id, slug, name, description, price_cents, currency, duration_days,
                    traffic_limit_bytes, speed_limit_bps, device_limit, endpoint_ids_json,
                    visible, enabled, sort_order, created_at, updated_at, billing_json
             FROM sub_plans
             WHERE visible = 1 AND enabled = 1
             ORDER BY sort_order ASC, id ASC"
        } else {
            "SELECT id, slug, name, description, price_cents, currency, duration_days,
                    traffic_limit_bytes, speed_limit_bps, device_limit, endpoint_ids_json,
                    visible, enabled, sort_order, created_at, updated_at, billing_json
             FROM sub_plans
             ORDER BY sort_order ASC, id ASC"
        };
        let rows = self.conn.query(sql, &[]).map_err(AppError::internal)?;
        rows.into_iter().map(row_to_plan).collect()
    }

    pub fn get_plan(&self, id: i64) -> AppResult<Option<SubPlanEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, slug, name, description, price_cents, currency, duration_days,
                        traffic_limit_bytes, speed_limit_bps, device_limit, endpoint_ids_json,
                        visible, enabled, sort_order, created_at, updated_at, billing_json
                 FROM sub_plans WHERE id = ?1",
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_plan).transpose()
    }

    pub fn require_plan(&self, id: i64) -> AppResult<SubPlanEntity> {
        self.get_plan(id)?
            .ok_or_else(|| AppError::not_found(format!("subscription plan #{id} not found")))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_plan(
        &self,
        slug: &str,
        name: &str,
        description: &str,
        price_cents: i64,
        currency: &str,
        duration_days: i64,
        traffic_limit_bytes: Option<u64>,
        speed_limit_bps: Option<u64>,
        device_limit: Option<u32>,
        endpoint_ids_json: &str,
        visible: bool,
        enabled: bool,
        sort_order: i64,
        billing_json: &str,
    ) -> AppResult<SubPlanEntity> {
        let now = Utc::now().timestamp();
        let (_, id) = self
            .conn
            .execute(
                "INSERT INTO sub_plans (
                    slug, name, description, price_cents, currency, duration_days,
                    traffic_limit_bytes, speed_limit_bps, device_limit, endpoint_ids_json,
                    visible, enabled, sort_order, created_at, updated_at, billing_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14, ?15)",
                &[
                    SqlValue::from(slug),
                    SqlValue::from(name),
                    SqlValue::from(description),
                    SqlValue::from(price_cents),
                    SqlValue::from(currency),
                    SqlValue::from(duration_days),
                    SqlValue::from(traffic_limit_bytes),
                    SqlValue::from(speed_limit_bps),
                    SqlValue::from(device_limit),
                    SqlValue::from(endpoint_ids_json),
                    SqlValue::from(visible),
                    SqlValue::from(enabled),
                    SqlValue::from(sort_order),
                    SqlValue::from(now),
                    SqlValue::from(billing_json),
                ],
            )
            .map_err(AppError::from_db)?;
        self.require_plan(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_plan(
        &self,
        id: i64,
        slug: &str,
        name: &str,
        description: &str,
        price_cents: i64,
        currency: &str,
        duration_days: i64,
        traffic_limit_bytes: Option<u64>,
        speed_limit_bps: Option<u64>,
        device_limit: Option<u32>,
        endpoint_ids_json: &str,
        visible: bool,
        enabled: bool,
        sort_order: i64,
        billing_json: &str,
    ) -> AppResult<SubPlanEntity> {
        let now = Utc::now().timestamp();
        let (changes, _) = self
            .conn
            .execute(
                "UPDATE sub_plans
                 SET slug = ?1, name = ?2, description = ?3, price_cents = ?4, currency = ?5,
                     duration_days = ?6, traffic_limit_bytes = ?7, speed_limit_bps = ?8,
                     device_limit = ?9, endpoint_ids_json = ?10, visible = ?11, enabled = ?12,
                     sort_order = ?13, updated_at = ?14, billing_json = ?15
                 WHERE id = ?16",
                &[
                    SqlValue::from(slug),
                    SqlValue::from(name),
                    SqlValue::from(description),
                    SqlValue::from(price_cents),
                    SqlValue::from(currency),
                    SqlValue::from(duration_days),
                    SqlValue::from(traffic_limit_bytes),
                    SqlValue::from(speed_limit_bps),
                    SqlValue::from(device_limit),
                    SqlValue::from(endpoint_ids_json),
                    SqlValue::from(visible),
                    SqlValue::from(enabled),
                    SqlValue::from(sort_order),
                    SqlValue::from(now),
                    SqlValue::from(billing_json),
                    SqlValue::from(id),
                ],
            )
            .map_err(AppError::from_db)?;
        if changes == 0 {
            return Err(AppError::not_found(format!(
                "subscription plan #{id} not found"
            )));
        }
        self.require_plan(id)
    }

    pub fn delete_plan(&self, id: i64) -> AppResult<()> {
        let (changes, _) = self
            .conn
            .execute("DELETE FROM sub_plans WHERE id = ?1", &[SqlValue::from(id)])
            .map_err(|e| {
                // Orders keep their plan. PostgreSQL: foreign_key_violation (23503).
                if e.contains("FOREIGN KEY constraint failed") || e.contains("(23503)") {
                    AppError::conflict("这个套餐有订单，不能删除，可以停用它")
                } else {
                    AppError::from_db(e)
                }
            })?;
        if changes == 0 {
            return Err(AppError::not_found(format!(
                "subscription plan #{id} not found"
            )));
        }
        Ok(())
    }

    // ---- User Subscriptions ----

    pub fn list_subscriptions(&self) -> AppResult<Vec<UserSubscriptionEntity>> {
        let rows = self
            .conn
            .query(
                &format!(
                    "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions
                 ORDER BY id DESC"
                ),
                &[],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_subscription).collect()
    }

    pub fn get_subscription_by_user(
        &self,
        user_id: i64,
    ) -> AppResult<Option<UserSubscriptionEntity>> {
        let row = self
            .conn
            .query_one(
                &format!(
                    "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions WHERE user_id = ?1"
                ),
                &[SqlValue::from(user_id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_subscription).transpose()
    }

    pub fn get_subscription_by_token(
        &self,
        token: &str,
    ) -> AppResult<Option<UserSubscriptionEntity>> {
        let row = self
            .conn
            .query_one(
                &format!(
                    "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions WHERE sub_token = ?1"
                ),
                &[SqlValue::from(token)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_subscription).transpose()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_subscription(
        &self,
        user_id: i64,
        plan_id: Option<i64>,
        status: &str,
        sub_token: &str,
        proxy_uuid: &str,
        proxy_password: &str,
        ss2022_key_16: &str,
        ss2022_key_32: &str,
        started_at: i64,
        activation: &Activation,
    ) -> AppResult<UserSubscriptionEntity> {
        let now = Utc::now().timestamp();
        let (reset_kind, reset_value) = activation.reset.columns();
        self.conn
            .execute(
                "INSERT INTO user_subscriptions (
                    user_id, plan_id, status, sub_token, proxy_uuid, proxy_password,
                    ss2022_key_16, ss2022_key_32, traffic_limit_bytes, used_up, used_down,
                    started_at, expires_at, created_at, updated_at,
                    reset_kind, reset_value, next_reset_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 0, ?10, ?11, ?12, ?12,
                    ?14, ?15, ?16)
                 ON CONFLICT(user_id) DO UPDATE SET
                    plan_id = excluded.plan_id,
                    status = excluded.status,
                    traffic_limit_bytes = excluded.traffic_limit_bytes,
                    used_up = CASE WHEN ?13 = 1 THEN 0 ELSE user_subscriptions.used_up END,
                    used_down = CASE WHEN ?13 = 1 THEN 0 ELSE user_subscriptions.used_down END,
                    started_at = excluded.started_at,
                    expires_at = excluded.expires_at,
                    reset_kind = excluded.reset_kind,
                    reset_value = excluded.reset_value,
                    next_reset_at = excluded.next_reset_at,
                    updated_at = excluded.updated_at",
                &[
                    SqlValue::from(user_id),
                    SqlValue::from(plan_id),
                    SqlValue::from(status),
                    SqlValue::from(sub_token),
                    SqlValue::from(proxy_uuid),
                    SqlValue::from(proxy_password),
                    SqlValue::from(ss2022_key_16),
                    SqlValue::from(ss2022_key_32),
                    SqlValue::from(activation.traffic_limit),
                    SqlValue::from(started_at),
                    SqlValue::from(activation.expires_at),
                    SqlValue::from(now),
                    SqlValue::from(activation.clear_usage),
                    SqlValue::from(reset_kind),
                    SqlValue::from(reset_value),
                    SqlValue::from(activation.next_reset_at),
                ],
            )
            .map_err(AppError::from_db)?;
        self.get_subscription_by_user(user_id)?
            .ok_or_else(|| AppError::internal("failed to load upserted subscription"))
    }

    /// Atomically marks a pending order as `paid` AND activates/renews the user's subscription
    /// inside a single SQLite `IMMEDIATE` transaction so concurrent settlements can never race.
    #[allow(clippy::too_many_arguments)]
    pub fn settle_order_and_activate(
        &self,
        order_no: &str,
        provider_trade_no: Option<&str>,
        plan: &SubPlanEntity,
        fallback_sub_token: &str,
        fallback_proxy_uuid: &str,
        fallback_proxy_password: &str,
        fallback_ss16: &str,
        fallback_ss32: &str,
    ) -> AppResult<(SubOrderEntity, UserSubscriptionEntity)> {
        let now = Utc::now().timestamp();
        let user_id = self
            .conn
            .transaction(|tx| {
                let order_row = tx.query_one(
                    "SELECT user_id, months, status, payment_provider, amount_cents, currency
                     FROM sub_orders WHERE order_no = ?1",
                    &[SqlValue::from(order_no)],
                )?;
                let Some(order_row) = order_row else {
                    return Err(format!("NOT_FOUND:order '{order_no}' not found"));
                };
                let Some(user_id) = order_row.get_opt_i64(0)? else {
                    return Err(format!("CONFLICT:{BUYER_IS_GONE}"));
                };
                let term = Term::of_order(order_row.get_i64(1)?, plan);
                let status = order_row.get_string(2)?;
                if status != "pending" {
                    return Err(format!("CONFLICT:order '{order_no}' is not pending"));
                }
                if order_row.get_string(3)? == balance::CHANNEL {
                    let (cents, currency) = (order_row.get_i64(4)?, order_row.get_string(5)?);
                    let paid = ledger::pay(
                        &Tx(tx), user_id, &currency, cents, order_no, &plan.name,
                    );
                    if !paid.map_err(|e| e.to_string())? {
                        return Err("CONFLICT:余额不足，请先充值".to_string());
                    }
                }

                let (changes, _) = tx.execute(
                    "UPDATE sub_orders
                     SET status = 'paid',
                         paid_at = ?1,
                         provider_trade_no = COALESCE(?2, provider_trade_no),
                         updated_at = ?1
                     WHERE order_no = ?3 AND status = 'pending'",
                    &[
                        SqlValue::from(now),
                        SqlValue::from(provider_trade_no),
                        SqlValue::from(order_no),
                    ],
                )?;
                if changes == 0 {
                    return Err(format!("CONFLICT:order '{order_no}' is not pending"));
                }

                let held = tx
                    .query_one(
                        &format!(
                            "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions WHERE user_id = ?1"
                        ),
                        &[SqlValue::from(user_id)],
                    )?
                    .map(row_to_subscription)
                    .transpose()
                    .map_err(|e| e.to_string())?;
                let activation = terms::purchase(held.as_ref(), plan, term, now);
                let (reset_kind, reset_value) = activation.reset.columns();

                tx.execute(
                    "INSERT INTO user_subscriptions (
                        user_id, plan_id, status, sub_token, proxy_uuid, proxy_password,
                        ss2022_key_16, ss2022_key_32, traffic_limit_bytes, used_up, used_down,
                        started_at, expires_at, created_at, updated_at,
                        reset_kind, reset_value, next_reset_at
                     ) VALUES (?1, ?2, 'active', ?3, ?4, ?5, ?6, ?7, ?8, 0, 0, ?9, ?10, ?9, ?9,
                        ?12, ?13, ?14)
                     ON CONFLICT(user_id) DO UPDATE SET
                        plan_id = excluded.plan_id,
                        status = 'active',
                        traffic_limit_bytes = excluded.traffic_limit_bytes,
                        used_up = CASE WHEN ?11 = 1 THEN 0 ELSE user_subscriptions.used_up END,
                        used_down = CASE WHEN ?11 = 1 THEN 0 ELSE user_subscriptions.used_down END,
                        started_at = excluded.started_at,
                        expires_at = excluded.expires_at,
                        reset_kind = excluded.reset_kind,
                        reset_value = excluded.reset_value,
                        next_reset_at = excluded.next_reset_at,
                        updated_at = excluded.updated_at",
                    &[
                        SqlValue::from(user_id),
                        SqlValue::from(Some(plan.id)),
                        SqlValue::from(fallback_sub_token),
                        SqlValue::from(fallback_proxy_uuid),
                        SqlValue::from(fallback_proxy_password),
                        SqlValue::from(fallback_ss16),
                        SqlValue::from(fallback_ss32),
                        SqlValue::from(activation.traffic_limit),
                        SqlValue::from(now),
                        SqlValue::from(activation.expires_at),
                        SqlValue::from(activation.clear_usage),
                        SqlValue::from(reset_kind),
                        SqlValue::from(reset_value),
                        SqlValue::from(activation.next_reset_at),
                    ],
                )?;
                Ok(user_id)
            })
            .map_err(|e| {
                if let Some(msg) = e.strip_prefix("NOT_FOUND:") {
                    AppError::not_found(msg)
                } else if let Some(msg) = e.strip_prefix("CONFLICT:") {
                    AppError::conflict(msg)
                } else {
                    AppError::internal(e)
                }
            })?;

        let order = self.require_order_by_no(order_no)?;
        let sub = self
            .get_subscription_by_user(user_id)?
            .ok_or_else(|| AppError::internal("activated subscription missing after tx"))?;
        Ok((order, sub))
    }

    pub fn rotate_subscription_credentials(
        &self,
        user_id: i64,
        new_sub_token: &str,
        new_proxy_uuid: Option<&str>,
        new_proxy_password: Option<&str>,
        new_ss16: Option<&str>,
        new_ss32: Option<&str>,
    ) -> AppResult<UserSubscriptionEntity> {
        let now = Utc::now().timestamp();
        let (changes, _) = self
            .conn
            .execute(
                "UPDATE user_subscriptions
                 SET sub_token = ?1,
                     proxy_uuid = COALESCE(?2, proxy_uuid),
                     proxy_password = COALESCE(?3, proxy_password),
                     ss2022_key_16 = COALESCE(?4, ss2022_key_16),
                     ss2022_key_32 = COALESCE(?5, ss2022_key_32),
                     updated_at = ?6
                 WHERE user_id = ?7",
                &[
                    SqlValue::from(new_sub_token),
                    SqlValue::from(new_proxy_uuid),
                    SqlValue::from(new_proxy_password),
                    SqlValue::from(new_ss16),
                    SqlValue::from(new_ss32),
                    SqlValue::from(now),
                    SqlValue::from(user_id),
                ],
            )
            .map_err(AppError::from_db)?;
        if changes == 0 {
            return Err(AppError::not_found(format!(
                "subscription for user #{user_id} not found"
            )));
        }
        self.get_subscription_by_user(user_id)?
            .ok_or_else(|| AppError::internal("failed to load rotated subscription"))
    }

    pub fn delete_subscription(&self, user_id: i64) -> AppResult<()> {
        let (changes, _) = self
            .conn
            .execute(
                "DELETE FROM user_subscriptions WHERE user_id = ?1",
                &[SqlValue::from(user_id)],
            )
            .map_err(AppError::internal)?;
        if changes == 0 {
            return Err(AppError::not_found(format!(
                "subscription for user #{user_id} not found"
            )));
        }
        Ok(())
    }

    /// Credits reported user deltas (`sub:<user_id>`) into `user_subscriptions` and marks any
    /// over-quota or expired subscriptions. Also returns already-inactive/disabled/deleted user IDs
    /// that still generated non-zero traffic so callers perform self-healing eviction on live agents.
    pub fn record_user_usage(&self, deltas: &[(i64, u64, u64)]) -> AppResult<Vec<i64>> {
        if deltas.is_empty() {
            return Ok(Vec::new());
        }
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| credit_usage(tx, deltas, now))
            .map_err(AppError::internal)
    }

    /// Adds `seconds` to these users' subscriptions, counted from now where the time is up,
    /// which turns those back on. Endless ones stay as they are. Returns how many changed.
    pub fn extend_subscriptions(&self, user_ids: &[i64], seconds: i64) -> AppResult<usize> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                tx.execute_for_ids(
                    "UPDATE user_subscriptions
                     SET expires_at = CASE WHEN expires_at > ?1 THEN expires_at ELSE ?1 END + ?2,
                         status = CASE WHEN status = 'expired' THEN 'active' ELSE status END,
                         updated_at = ?1
                     WHERE expires_at IS NOT NULL AND user_id IN ({ids})",
                    &[now.into(), seconds.into()],
                    user_ids,
                )
            })
            .map_err(AppError::from_db)
    }

    /// Starts the traffic of these users over and turns those that had run out back on. The
    /// regular resets stay on schedule. Returns how many have a subscription.
    pub fn reset_traffic(&self, user_ids: &[i64]) -> AppResult<usize> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                tx.execute_for_ids(
                    "UPDATE user_subscriptions
                     SET used_up = 0, used_down = 0,
                         status = CASE WHEN status = 'quota_exceeded' THEN 'active' ELSE status END,
                         updated_at = ?1
                     WHERE user_id IN ({ids})",
                    &[now.into()],
                    user_ids,
                )
            })
            .map_err(AppError::from_db)
    }

    /// Sets these users' own limits; `None` leaves that limit alone, `Some(None)` goes back
    /// to the plan's. Returns how many have a subscription.
    pub fn set_own_limits(
        &self,
        user_ids: &[i64],
        speed_limit_bps: Option<Option<u64>>,
        device_limit: Option<Option<u32>>,
    ) -> AppResult<usize> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                tx.execute_for_ids(
                    "UPDATE user_subscriptions
                     SET speed_limit_bps = CASE WHEN ?2 = 1 THEN ?3 ELSE speed_limit_bps END,
                         device_limit = CASE WHEN ?4 = 1 THEN ?5 ELSE device_limit END,
                         updated_at = ?1
                     WHERE user_id IN ({ids})",
                    &[
                        now.into(),
                        speed_limit_bps.is_some().into(),
                        speed_limit_bps.flatten().into(),
                        device_limit.is_some().into(),
                        device_limit.flatten().into(),
                    ],
                    user_ids,
                )
            })
            .map_err(AppError::from_db)
    }

    pub fn expire_due_subscriptions(&self) -> AppResult<usize> {
        let now = Utc::now().timestamp();
        let (changes, _) = self
            .conn
            .execute(
                "UPDATE user_subscriptions
                 SET status = 'expired', updated_at = ?1
                 WHERE status = 'active' AND expires_at IS NOT NULL AND expires_at <= ?1",
                &[SqlValue::from(now)],
            )
            .map_err(AppError::internal)?;
        Ok(changes)
    }

    /// Starts the traffic of every subscription whose reset is due over, and turns those that
    /// had run out back on. Returns how many were reset.
    pub fn reset_due_traffic(&self) -> AppResult<usize> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                let due = tx.query(
                    "SELECT user_id, reset_kind, reset_value, next_reset_at FROM user_subscriptions
                     WHERE next_reset_at IS NOT NULL AND next_reset_at <= ?1
                       AND status IN ('active', 'quota_exceeded')
                       AND (expires_at IS NULL OR expires_at > ?1)",
                    &[SqlValue::from(now)],
                )?;
                for row in &due {
                    let rule = TrafficReset::from_columns(&row.get_string(1)?, row.get_i64(2)?);
                    tx.execute(
                        "UPDATE user_subscriptions
                         SET used_up = 0, used_down = 0, status = 'active',
                             next_reset_at = ?1, updated_at = ?2
                         WHERE user_id = ?3",
                        &[
                            SqlValue::from(rule.next_after(row.get_i64(3)?, now)),
                            SqlValue::from(now),
                            SqlValue::from(row.get_i64(0)?),
                        ],
                    )?;
                }
                Ok(due.len())
            })
            .map_err(AppError::internal)
    }

    // ---- Orders ----

    pub fn list_orders(&self, user_id: Option<i64>) -> AppResult<Vec<SubOrderEntity>> {
        let rows = if let Some(uid) = user_id {
            self.conn
                .query(
                    &format!(
                        "SELECT {ORDER_COLUMNS} FROM sub_orders
                     WHERE user_id = ?1
                     ORDER BY created_at DESC, id DESC
                     LIMIT 200"
                    ),
                    &[SqlValue::from(uid)],
                )
                .map_err(AppError::internal)?
        } else {
            self.conn
                .query(
                    &format!(
                        "SELECT {ORDER_COLUMNS} FROM sub_orders
                     ORDER BY created_at DESC, id DESC
                     LIMIT 200"
                    ),
                    &[],
                )
                .map_err(AppError::internal)?
        };
        rows.into_iter().map(row_to_order).collect()
    }

    pub fn get_order_by_no(&self, order_no: &str) -> AppResult<Option<SubOrderEntity>> {
        let row = self
            .conn
            .query_one(
                &format!("SELECT {ORDER_COLUMNS} FROM sub_orders WHERE order_no = ?1"),
                &[SqlValue::from(order_no)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_order).transpose()
    }

    pub fn require_order_by_no(&self, order_no: &str) -> AppResult<SubOrderEntity> {
        self.get_order_by_no(order_no)?
            .ok_or_else(|| AppError::not_found(format!("order '{order_no}' not found")))
    }

    /// Inserts a pending order inside one SQLite `IMMEDIATE` transaction, after checking
    /// the per-user pending limit, the free-plan guards (one claim per account, never over
    /// an active subscription) and the coupon's usage limits, so concurrent requests
    /// cannot slip past them.
    pub fn insert_order_checked(&self, order: &NewOrder<'_>) -> AppResult<SubOrderEntity> {
        let now = Utc::now().timestamp();
        let user_id = order.user_id;
        let plan_id = order.plan_id;
        let max_pending_per_user = order.max_pending_per_user;
        self.conn
            .transaction(|tx| {
                let pending_count = tx
                    .query_one(
                        "SELECT COUNT(*) FROM sub_orders WHERE user_id = ?1 AND status = 'pending'",
                        &[SqlValue::from(user_id)],
                    )?
                    .map(|r| r.get_i64(0).unwrap_or(0) as usize)
                    .unwrap_or(0);
                if pending_count >= max_pending_per_user {
                    return Err(format!(
                        "TOO_MANY:待支付订单数量已达上限（最多 {max_pending_per_user} 笔），请先支付或取消已有订单"
                    ));
                }

                // A free plan, not an order a coupon brought down to zero.
                if order.list_price_cents <= 0 {
                    // Reject if user currently has any effectively active subscription.
                    let active_sub = tx.query_one(
                        "SELECT 1 FROM user_subscriptions
                         WHERE user_id = ?1
                           AND status = 'active'
                           AND (expires_at IS NULL OR expires_at > ?2)
                           AND (traffic_limit_bytes IS NULL OR (used_up + used_down) < traffic_limit_bytes)
                         LIMIT 1",
                        &[SqlValue::from(user_id), SqlValue::from(now)],
                    )?;
                    if active_sub.is_some() {
                        return Err(
                            "CONFLICT:当前已有生效中的订阅，无法重复自助领取免费套餐（防止覆盖付费套餐或重复刷取）"
                                .to_string(),
                        );
                    }
                    // Reject if user has already claimed (pending or paid) this free plan.
                    let already_claimed = tx.query_one(
                        "SELECT 1 FROM sub_orders
                         WHERE user_id = ?1 AND plan_id = ?2 AND status IN ('pending', 'paid')
                         LIMIT 1",
                        &[SqlValue::from(user_id), SqlValue::from(plan_id)],
                    )?;
                    if already_claimed.is_some() {
                        return Err("CONFLICT:每个账号仅限自助领取一次该免费套餐".to_string());
                    }
                }

                if let Some(coupon) = &order.coupon
                    && let Some(why) = coupon_used_up(tx, coupon, user_id)?
                {
                    return Err(format!("CONFLICT:{why}"));
                }

                let (coupon_id, coupon_code, discount) = match &order.coupon {
                    Some(c) => (Some(c.id), Some(c.code), c.discount_cents),
                    None => (None, None, 0),
                };
                tx.execute(
                    "INSERT INTO sub_orders (
                        order_no, user_id, plan_id, amount_cents, currency,
                        payment_provider, status, metadata_json, created_at, updated_at,
                        coupon_id, coupon_code, discount_cents, months
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?8, ?8, ?9, ?10, ?11, ?12)",
                    &[
                        SqlValue::from(order.order_no),
                        SqlValue::from(user_id),
                        SqlValue::from(plan_id),
                        SqlValue::from(order.amount_cents),
                        SqlValue::from(order.currency),
                        SqlValue::from(order.payment_provider),
                        SqlValue::from(order.metadata_json),
                        SqlValue::from(now),
                        SqlValue::from(coupon_id),
                        SqlValue::from(coupon_code),
                        SqlValue::from(discount),
                        SqlValue::from(order.months),
                    ],
                )?;
                Ok(())
            })
            .map_err(|e| {
                if let Some(msg) = e.strip_prefix("TOO_MANY:") {
                    AppError::too_many_requests(msg)
                } else if let Some(msg) = e.strip_prefix("CONFLICT:") {
                    AppError::conflict(msg)
                } else {
                    AppError::from_db(e)
                }
            })?;
        self.require_order_by_no(order.order_no)
    }

    // ---- Coupons ----

    pub fn list_coupons(&self) -> AppResult<Vec<CouponEntity>> {
        let rows = self
            .conn
            .query(
                &format!("SELECT {COUPON_COLUMNS} FROM coupons c ORDER BY c.id DESC"),
                &[],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_coupon).collect()
    }

    pub fn get_coupon(&self, id: i64) -> AppResult<Option<CouponEntity>> {
        let row = self
            .conn
            .query_one(
                &format!("SELECT {COUPON_COLUMNS} FROM coupons c WHERE c.id = ?1"),
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_coupon).transpose()
    }

    pub fn get_coupon_by_code(&self, code: &str) -> AppResult<Option<CouponEntity>> {
        let row = self
            .conn
            .query_one(
                &format!("SELECT {COUPON_COLUMNS} FROM coupons c WHERE c.code = ?1"),
                &[SqlValue::from(code)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_coupon).transpose()
    }

    /// Pending and paid orders by this user that used the coupon.
    pub fn coupon_uses_by(&self, coupon_id: i64, user_id: i64) -> AppResult<i64> {
        let row = self
            .conn
            .query_one(
                COUPON_USES_BY_USER,
                &[SqlValue::from(coupon_id), SqlValue::from(user_id)],
            )
            .map_err(AppError::internal)?;
        Ok(row.map(|r| r.get_i64(0).unwrap_or(0)).unwrap_or(0))
    }

    pub fn insert_coupon(&self, c: &CouponFields) -> AppResult<CouponEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "INSERT INTO coupons (code, name, kind, value, plan_ids_json, max_uses,
                     per_user_limit, starts_at, expires_at, enabled, created_at, updated_at, stackable,
                     per_month, max_months, scope, product_ids_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, ?12, ?13, ?14, ?15,
                         ?16)",
                &[
                    SqlValue::from(c.code.as_str()),
                    SqlValue::from(c.name.as_str()),
                    SqlValue::from(c.kind.as_str()),
                    SqlValue::from(c.value),
                    SqlValue::from(ids_json(&c.plan_ids)),
                    SqlValue::from(c.max_uses),
                    SqlValue::from(c.per_user_limit),
                    SqlValue::from(c.starts_at),
                    SqlValue::from(c.expires_at),
                    SqlValue::from(c.enabled),
                    SqlValue::from(now),
                    SqlValue::from(c.stackable),
                    SqlValue::from(c.per_month),
                    SqlValue::from(c.max_months),
                    SqlValue::from(c.scope.as_str()),
                    SqlValue::from(ids_json(&c.product_ids)),
                ],
            )
            .map_err(AppError::from_db)?;
        self.get_coupon_by_code(&c.code)?
            .ok_or_else(|| AppError::internal("coupon vanished after insert"))
    }

    pub fn update_coupon(&self, id: i64, c: &CouponFields) -> AppResult<CouponEntity> {
        let changed = self
            .conn
            .execute(
                "UPDATE coupons SET code = ?1, name = ?2, kind = ?3, value = ?4, plan_ids_json = ?5,
                     max_uses = ?6, per_user_limit = ?7, starts_at = ?8, expires_at = ?9,
                     enabled = ?10, updated_at = ?11, stackable = ?12, per_month = ?13,
                     max_months = ?14, scope = ?15, product_ids_json = ?16
                 WHERE id = ?17",
                &[
                    SqlValue::from(c.code.as_str()),
                    SqlValue::from(c.name.as_str()),
                    SqlValue::from(c.kind.as_str()),
                    SqlValue::from(c.value),
                    SqlValue::from(ids_json(&c.plan_ids)),
                    SqlValue::from(c.max_uses),
                    SqlValue::from(c.per_user_limit),
                    SqlValue::from(c.starts_at),
                    SqlValue::from(c.expires_at),
                    SqlValue::from(c.enabled),
                    SqlValue::from(Utc::now().timestamp()),
                    SqlValue::from(c.stackable),
                    SqlValue::from(c.per_month),
                    SqlValue::from(c.max_months),
                    SqlValue::from(c.scope.as_str()),
                    SqlValue::from(ids_json(&c.product_ids)),
                    SqlValue::from(id),
                ],
            )
            .map_err(AppError::from_db)?;
        if changed.0 == 0 {
            return Err(AppError::not_found(format!("coupon {id} not found")));
        }
        self.get_coupon(id)?
            .ok_or_else(|| AppError::not_found(format!("coupon {id} not found")))
    }

    pub fn delete_coupon(&self, id: i64) -> AppResult<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM coupons WHERE id = ?1", &[SqlValue::from(id)])
            .map_err(AppError::internal)?;
        Ok(changed.0 > 0)
    }

    pub fn update_order_checkout(
        &self,
        order_no: &str,
        provider_trade_no: Option<&str>,
        metadata_json: &str,
    ) -> AppResult<SubOrderEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "UPDATE sub_orders
                 SET provider_trade_no = COALESCE(?1, provider_trade_no),
                     metadata_json = ?2,
                     updated_at = ?3
                 WHERE order_no = ?4",
                &[
                    SqlValue::from(provider_trade_no),
                    SqlValue::from(metadata_json),
                    SqlValue::from(now),
                    SqlValue::from(order_no),
                ],
            )
            .map_err(AppError::internal)?;
        self.require_order_by_no(order_no)
    }

    /// Only notes the payment, for an order whose buyer is gone.
    pub fn mark_order_paid(
        &self,
        order_no: &str,
        provider_trade_no: Option<&str>,
    ) -> AppResult<SubOrderEntity> {
        let now = Utc::now().timestamp();
        let (changes, _) = self
            .conn
            .execute(
                "UPDATE sub_orders
                 SET status = 'paid',
                     paid_at = ?1,
                     provider_trade_no = COALESCE(?2, provider_trade_no),
                     updated_at = ?1
                 WHERE order_no = ?3 AND status = 'pending'",
                &[
                    SqlValue::from(now),
                    SqlValue::from(provider_trade_no),
                    SqlValue::from(order_no),
                ],
            )
            .map_err(AppError::internal)?;
        if changes == 0 {
            return Err(AppError::conflict(format!(
                "order '{order_no}' is not pending"
            )));
        }
        self.require_order_by_no(order_no)
    }

    /// 已取消的订单又收到了付款（用户取消后仍在支付页付了钱）：改回待支付再开通。
    pub fn reopen_cancelled_order(&self, order_no: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE sub_orders SET status = 'pending', updated_at = ?1
                 WHERE order_no = ?2 AND status = 'cancelled'",
                &[
                    SqlValue::from(Utc::now().timestamp()),
                    SqlValue::from(order_no),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn mark_order_cancelled(&self, order_no: &str) -> AppResult<SubOrderEntity> {
        let now = Utc::now().timestamp();
        let (changes, _) = self
            .conn
            .execute(
                "UPDATE sub_orders
                 SET status = 'cancelled', updated_at = ?1
                 WHERE order_no = ?2 AND status = 'pending'",
                &[SqlValue::from(now), SqlValue::from(order_no)],
            )
            .map_err(AppError::internal)?;
        if changes == 0 {
            return Err(AppError::conflict(format!(
                "order '{order_no}' cannot be cancelled (not pending)"
            )));
        }
        self.require_order_by_no(order_no)
    }

    // ---- Templates ----

    pub fn list_templates(&self) -> AppResult<Vec<SubTemplateEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT id, client_type, name, content, updated_at FROM sub_templates ORDER BY id ASC",
                &[],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_template).collect()
    }

    pub fn get_template(&self, client_type: &str) -> AppResult<Option<SubTemplateEntity>> {
        let row = self
            .conn
            .query_one(
                "SELECT id, client_type, name, content, updated_at FROM sub_templates WHERE client_type = ?1",
                &[SqlValue::from(client_type)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_template).transpose()
    }

    pub fn upsert_template(
        &self,
        client_type: &str,
        name: &str,
        content: &str,
    ) -> AppResult<SubTemplateEntity> {
        let now = Utc::now().timestamp();
        self.conn
            .execute(
                "INSERT INTO sub_templates (client_type, name, content, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(client_type) DO UPDATE SET name = excluded.name, content = excluded.content, updated_at = excluded.updated_at",
                &[
                    SqlValue::from(client_type),
                    SqlValue::from(name),
                    SqlValue::from(content),
                    SqlValue::from(now),
                ],
            )
            .map_err(AppError::from_db)?;
        self.get_template(client_type)?
            .ok_or_else(|| AppError::internal("failed to load upserted template"))
    }

    pub fn delete_template(&self, client_type: &str) -> AppResult<()> {
        let _ = self
            .conn
            .execute(
                "DELETE FROM sub_templates WHERE client_type = ?1",
                &[SqlValue::from(client_type)],
            )
            .map_err(AppError::internal)?;
        Ok(())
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

fn opt_u16(r: &SqlRow, idx: usize) -> AppResult<Option<u16>> {
    Ok(r.get_opt_i64(idx)
        .map_err(AppError::internal)?
        .map(|v| v as u16))
}

fn row_to_endpoint(r: SqlRow) -> AppResult<SubEndpointEntity> {
    Ok(SubEndpointEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        name: r.get_string(1).map_err(AppError::internal)?,
        mode: r.get_string(2).map_err(AppError::internal)?,
        node_id: r.get_opt_i64(3).map_err(AppError::internal)?,
        chain_node_ids_json: r.get_string(4).map_err(AppError::internal)?,
        host_override: r.get_opt_string(5).map_err(AppError::internal)?,
        port_override: opt_u16(&r, 6)?,
        sni_override: r.get_opt_string(7).map_err(AppError::internal)?,
        fingerprint: r.get_opt_string(8).map_err(AppError::internal)?,
        skip_cert_verify: r.get_i64(9).map_err(AppError::internal)? != 0,
        rate_multiplier: r
            .get_opt_f64(10)
            .map_err(AppError::internal)?
            .unwrap_or(1.0),
        sort_order: r.get_i64(11).map_err(AppError::internal)?,
        enabled: r.get_i64(12).map_err(AppError::internal)? != 0,
        client_overrides_json: r.get_string(13).map_err(AppError::internal)?,
        remark: r.get_string(14).map_err(AppError::internal)?,
        created_at: r.get_i64(15).map_err(AppError::internal)?,
        updated_at: r.get_i64(16).map_err(AppError::internal)?,
        relay_node_id: r.get_opt_i64(17).map_err(AppError::internal)?,
        relay_proxy_protocol: r.get_i64(18).map_err(AppError::internal)? != 0,
        relay_external: r.get_i64(19).map_err(AppError::internal)? != 0,
        relay_trusted_ips_json: r.get_string(20).map_err(AppError::internal)?,
    })
}

fn row_to_plan(r: SqlRow) -> AppResult<SubPlanEntity> {
    Ok(SubPlanEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        slug: r.get_string(1).map_err(AppError::internal)?,
        name: r.get_string(2).map_err(AppError::internal)?,
        description: r.get_string(3).map_err(AppError::internal)?,
        price_cents: r.get_i64(4).map_err(AppError::internal)?,
        currency: r.get_string(5).map_err(AppError::internal)?,
        duration_days: r.get_i64(6).map_err(AppError::internal)?,
        traffic_limit_bytes: opt_u64(&r, 7)?,
        speed_limit_bps: opt_u64(&r, 8)?,
        device_limit: opt_u32(&r, 9)?,
        endpoint_ids_json: r.get_string(10).map_err(AppError::internal)?,
        visible: r.get_i64(11).map_err(AppError::internal)? != 0,
        enabled: r.get_i64(12).map_err(AppError::internal)? != 0,
        sort_order: r.get_i64(13).map_err(AppError::internal)?,
        created_at: r.get_i64(14).map_err(AppError::internal)?,
        updated_at: r.get_i64(15).map_err(AppError::internal)?,
        billing_json: r.get_string(16).map_err(AppError::internal)?,
    })
}

const SUBSCRIPTION_COLUMNS: &str = "id, user_id, plan_id, status, sub_token, proxy_uuid,
    proxy_password, ss2022_key_16, ss2022_key_32, traffic_limit_bytes, used_up, used_down,
    speed_limit_bps, device_limit, started_at, expires_at, created_at, updated_at,
    reset_kind, reset_value, next_reset_at";

fn row_to_subscription(r: SqlRow) -> AppResult<UserSubscriptionEntity> {
    Ok(UserSubscriptionEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        user_id: r.get_i64(1).map_err(AppError::internal)?,
        plan_id: r.get_opt_i64(2).map_err(AppError::internal)?,
        status: r.get_string(3).map_err(AppError::internal)?,
        sub_token: r.get_string(4).map_err(AppError::internal)?,
        proxy_uuid: r.get_string(5).map_err(AppError::internal)?,
        proxy_password: r.get_string(6).map_err(AppError::internal)?,
        ss2022_key_16: r.get_string(7).map_err(AppError::internal)?,
        ss2022_key_32: r.get_string(8).map_err(AppError::internal)?,
        traffic_limit_bytes: opt_u64(&r, 9)?,
        used_up: r.get_i64(10).map_err(AppError::internal)? as u64,
        used_down: r.get_i64(11).map_err(AppError::internal)? as u64,
        speed_limit_bps: opt_u64(&r, 12)?,
        device_limit: opt_u32(&r, 13)?,
        started_at: r.get_i64(14).map_err(AppError::internal)?,
        expires_at: r.get_opt_i64(15).map_err(AppError::internal)?,
        created_at: r.get_i64(16).map_err(AppError::internal)?,
        updated_at: r.get_i64(17).map_err(AppError::internal)?,
        reset_kind: r.get_string(18).map_err(AppError::internal)?,
        reset_value: r.get_i64(19).map_err(AppError::internal)?,
        next_reset_at: r.get_opt_i64(20).map_err(AppError::internal)?,
    })
}

/// A coupon row plus how many pending or paid orders used it (`used`).
#[derive(Debug, Clone)]
pub struct CouponEntity {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub value: i64,
    /// An `amount` coupon takes `value` off every month instead of once per order.
    pub per_month: bool,
    /// Only the first this many months of an order are discounted.
    pub max_months: Option<i64>,
    /// `plans` or `servers`: which of the two shops takes it.
    pub scope: String,
    pub plan_ids: Vec<i64>,
    /// Products of virtual machines.
    pub product_ids: Vec<i64>,
    pub max_uses: Option<i64>,
    pub per_user_limit: Option<i64>,
    pub starts_at: Option<i64>,
    pub expires_at: Option<i64>,
    /// May be combined with a plan's discount for longer terms.
    pub stackable: bool,
    pub enabled: bool,
    pub used: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// The editable part of a coupon, already validated.
#[derive(Debug, Clone)]
pub struct CouponFields {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub value: i64,
    /// An `amount` coupon takes `value` off every month instead of once per order.
    pub per_month: bool,
    /// Only the first this many months of an order are discounted.
    pub max_months: Option<i64>,
    /// `plans` or `servers`: which of the two shops takes it.
    pub scope: String,
    pub plan_ids: Vec<i64>,
    /// Products of virtual machines.
    pub product_ids: Vec<i64>,
    pub max_uses: Option<i64>,
    pub per_user_limit: Option<i64>,
    pub starts_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub stackable: bool,
    pub enabled: bool,
}

const COUPON_COLUMNS: &str = "c.id, c.code, c.name, c.kind, c.value, c.plan_ids_json, c.max_uses,
    c.per_user_limit, c.starts_at, c.expires_at, c.enabled, c.created_at, c.updated_at,
    (SELECT COUNT(*) FROM sub_orders o WHERE o.coupon_id = c.id AND o.status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM idc.orders o WHERE o.coupon_id = c.id AND o.status IN ('pending', 'paid')),
    c.stackable, c.per_month, c.max_months, c.scope, c.product_ids_json";

// Both shops count, so that a limit holds even for a coupon that moved from one to the other.
const COUPON_USES: &str = "SELECT
    (SELECT COUNT(*) FROM sub_orders WHERE coupon_id = ?1 AND status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM idc.orders WHERE coupon_id = ?1 AND status IN ('pending', 'paid'))";
const COUPON_USES_BY_USER: &str = "SELECT
    (SELECT COUNT(*) FROM sub_orders
     WHERE coupon_id = ?1 AND user_id = ?2 AND status IN ('pending', 'paid'))
    + (SELECT COUNT(*) FROM idc.orders
       WHERE coupon_id = ?1 AND user_id = ?2 AND status IN ('pending', 'paid'))";

/// Why an order may not use this coupon any more. Ask inside the transaction that writes the
/// order, or two at once both get the last use.
pub fn coupon_used_up(
    tx: &SqlTx<'_>,
    coupon: &OrderCoupon<'_>,
    user_id: i64,
) -> Result<Option<&'static str>, String> {
    let count = |sql: &str, params: &[SqlValue]| -> Result<i64, String> {
        tx.query_one(sql, params)?.map_or(Ok(0), |r| r.get_i64(0))
    };
    let id = SqlValue::from(coupon.id);
    if let Some(max) = coupon.max_uses
        && count(COUPON_USES, std::slice::from_ref(&id))? >= max
    {
        return Ok(Some("优惠码已被用完"));
    }
    if let Some(max) = coupon.per_user_limit
        && count(COUPON_USES_BY_USER, &[id, user_id.into()])? >= max
    {
        return Ok(Some("你已用过这个优惠码"));
    }
    Ok(None)
}

fn ids_json(ids: &[i64]) -> String {
    serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_string())
}

fn row_to_coupon(r: SqlRow) -> AppResult<CouponEntity> {
    let plan_ids_raw = r.get_string(5).map_err(AppError::internal)?;
    let product_ids_raw = r.get_string(18).map_err(AppError::internal)?;
    Ok(CouponEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        code: r.get_string(1).map_err(AppError::internal)?,
        name: r.get_string(2).map_err(AppError::internal)?,
        kind: r.get_string(3).map_err(AppError::internal)?,
        value: r.get_i64(4).map_err(AppError::internal)?,
        plan_ids: serde_json::from_str(&plan_ids_raw).unwrap_or_default(),
        product_ids: serde_json::from_str(&product_ids_raw).unwrap_or_default(),
        scope: r.get_string(17).map_err(AppError::internal)?,
        max_uses: r.get_opt_i64(6).map_err(AppError::internal)?,
        per_user_limit: r.get_opt_i64(7).map_err(AppError::internal)?,
        starts_at: r.get_opt_i64(8).map_err(AppError::internal)?,
        expires_at: r.get_opt_i64(9).map_err(AppError::internal)?,
        enabled: r.get_i64(10).map_err(AppError::internal)? != 0,
        created_at: r.get_i64(11).map_err(AppError::internal)?,
        updated_at: r.get_i64(12).map_err(AppError::internal)?,
        used: r.get_i64(13).map_err(AppError::internal)?,
        stackable: r.get_i64(14).map_err(AppError::internal)? != 0,
        per_month: r.get_i64(15).map_err(AppError::internal)? != 0,
        max_months: r.get_opt_i64(16).map_err(AppError::internal)?,
    })
}

/// Why an order cannot be opened up.
pub const BUYER_IS_GONE: &str = "买家的账户已删除，不能开通";

const ORDER_COLUMNS: &str = "id, order_no, user_id, plan_id, amount_cents, currency,
    payment_provider, provider_trade_no, status, paid_at, metadata_json, created_at, updated_at,
    coupon_code, discount_cents, months, username";

fn row_to_order(r: SqlRow) -> AppResult<SubOrderEntity> {
    Ok(SubOrderEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        order_no: r.get_string(1).map_err(AppError::internal)?,
        user_id: r.get_opt_i64(2).map_err(AppError::internal)?,
        plan_id: r.get_i64(3).map_err(AppError::internal)?,
        amount_cents: r.get_i64(4).map_err(AppError::internal)?,
        currency: r.get_string(5).map_err(AppError::internal)?,
        payment_provider: r.get_string(6).map_err(AppError::internal)?,
        provider_trade_no: r.get_opt_string(7).map_err(AppError::internal)?,
        status: r.get_string(8).map_err(AppError::internal)?,
        paid_at: r.get_opt_i64(9).map_err(AppError::internal)?,
        metadata_json: r.get_string(10).map_err(AppError::internal)?,
        created_at: r.get_i64(11).map_err(AppError::internal)?,
        updated_at: r.get_i64(12).map_err(AppError::internal)?,
        coupon_code: r.get_opt_string(13).map_err(AppError::internal)?,
        discount_cents: r.get_i64(14).map_err(AppError::internal)?,
        months: r.get_i64(15).map_err(AppError::internal)?,
        deleted_username: r.get_string(16).map_err(AppError::internal)?,
    })
}

fn row_to_template(r: SqlRow) -> AppResult<SubTemplateEntity> {
    Ok(SubTemplateEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        client_type: r.get_string(1).map_err(AppError::internal)?,
        name: r.get_string(2).map_err(AppError::internal)?,
        content: r.get_string(3).map_err(AppError::internal)?,
        updated_at: r.get_i64(4).map_err(AppError::internal)?,
    })
}
