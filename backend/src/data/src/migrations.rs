//! Embedded transactional migration runner with SHA-256 checksum verification.
//!
//! SQLite and PostgreSQL keep separate migration lists. PostgreSQL starts from one
//! baseline (`migrations/postgres/0021_baseline.sql`) equal to the SQLite schema after
//! 0021; every later migration needs a file in both lists under the same version.
//!
//! The `idc` schema has lists of its own, and keeps track of them in a table of its own: on
//! SQLite it is a separate file.

use crate::db::{Database, DbKind, SqlValue};
use chrono::Utc;
use serde::Serialize;
use sha2::{Digest, Sha256};

pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppliedMigration {
    pub version: i64,
    pub name: String,
    pub checksum: String,
    pub applied_at: i64,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_create_machines",
        sql: include_str!("../../../migrations/0001_create_machines.sql"),
    },
    Migration {
        version: 2,
        name: "0002_create_nodes",
        sql: include_str!("../../../migrations/0002_create_nodes.sql"),
    },
    Migration {
        version: 3,
        name: "0003_create_sync_logs",
        sql: include_str!("../../../migrations/0003_create_sync_logs.sql"),
    },
    Migration {
        version: 4,
        name: "0004_machine_telemetry_and_metadata",
        sql: include_str!("../../../migrations/0004_machine_telemetry_and_metadata.sql"),
    },
    Migration {
        version: 5,
        name: "0005_pbac_users_and_groups",
        sql: include_str!("../../../migrations/0005_pbac_users_and_groups.sql"),
    },
    Migration {
        version: 6,
        name: "0006_accounting_and_dedup",
        sql: include_str!("../../../migrations/0006_accounting_and_dedup.sql"),
    },
    Migration {
        version: 7,
        name: "0007_subscriptions_and_endpoints",
        sql: include_str!("../../../migrations/0007_subscriptions_and_endpoints.sql"),
    },
    Migration {
        version: 8,
        name: "0008_agent_sync_errors",
        sql: include_str!("../../../migrations/0008_agent_sync_errors.sql"),
    },
    Migration {
        version: 9,
        name: "0009_traffic_daily",
        sql: include_str!("../../../migrations/0009_traffic_daily.sql"),
    },
    Migration {
        version: 10,
        name: "0010_only_superadmin_group_is_builtin",
        sql: include_str!("../../../migrations/0010_only_superadmin_group_is_builtin.sql"),
    },
    Migration {
        version: 11,
        name: "0011_structured_permissions",
        sql: include_str!("../../../migrations/0011_structured_permissions.sql"),
    },
    Migration {
        version: 12,
        name: "0012_page_access_permissions",
        sql: include_str!("../../../migrations/0012_page_access_permissions.sql"),
    },
    Migration {
        version: 13,
        name: "0013_notifications",
        sql: include_str!("../../../migrations/0013_notifications.sql"),
    },
    Migration {
        version: 14,
        name: "0014_admin_entry_permission",
        sql: include_str!("../../../migrations/0014_admin_entry_permission.sql"),
    },
    Migration {
        version: 15,
        name: "0015_email_codes",
        sql: include_str!("../../../migrations/0015_email_codes.sql"),
    },
    Migration {
        version: 16,
        name: "0016_entry_is_read",
        sql: include_str!("../../../migrations/0016_entry_is_read.sql"),
    },
    Migration {
        version: 17,
        name: "0017_fold_revenue_and_sync",
        sql: include_str!("../../../migrations/0017_fold_revenue_and_sync.sql"),
    },
    Migration {
        version: 18,
        name: "0018_route_names",
        sql: include_str!("../../../migrations/0018_route_names.sql"),
    },
    Migration {
        version: 19,
        name: "0019_coupons_and_tickets",
        sql: include_str!("../../../migrations/0019_coupons_and_tickets.sql"),
    },
    Migration {
        version: 20,
        name: "0020_forward_routes",
        sql: include_str!("../../../migrations/0020_forward_routes.sql"),
    },
    Migration {
        version: 21,
        name: "0021_forward_external_entry",
        sql: include_str!("../../../migrations/0021_forward_external_entry.sql"),
    },
    Migration {
        version: 22,
        name: "0022_signin_methods",
        sql: include_str!("../../../migrations/0022_signin_methods.sql"),
    },
    Migration {
        version: 23,
        name: "0023_faqs_and_announcements",
        sql: include_str!("../../../migrations/0023_faqs_and_announcements.sql"),
    },
    Migration {
        version: 24,
        name: "0024_plan_billing",
        sql: include_str!("../../../migrations/0024_plan_billing.sql"),
    },
    Migration {
        version: 25,
        name: "0025_coupon_stacking",
        sql: include_str!("../../../migrations/0025_coupon_stacking.sql"),
    },
    Migration {
        version: 26,
        name: "0026_coupon_months",
        sql: include_str!("../../../migrations/0026_coupon_months.sql"),
    },
    Migration {
        version: 27,
        name: "0027_register_group",
        sql: include_str!("../../../migrations/0027_register_group.sql"),
    },
    Migration {
        version: 28,
        name: "0028_verified_email",
        sql: include_str!("../../../migrations/0028_verified_email.sql"),
    },
    Migration {
        version: 29,
        name: "0029_own_limits",
        sql: include_str!("../../../migrations/0029_own_limits.sql"),
    },
    Migration {
        version: 30,
        name: "0030_mail",
        sql: include_str!("../../../migrations/0030_mail.sql"),
    },
    Migration {
        version: 31,
        name: "0031_orders_outlive_users",
        sql: include_str!("../../../migrations/0031_orders_outlive_users.sql"),
    },
    Migration {
        version: 32,
        name: "0032_refresh_tokens",
        sql: include_str!("../../../migrations/0032_refresh_tokens.sql"),
    },
    Migration {
        version: 33,
        name: "0033_idc_permissions",
        sql: include_str!("../../../migrations/0033_idc_permissions.sql"),
    },
    Migration {
        version: 34,
        name: "0034_server_coupons",
        sql: include_str!("../../../migrations/0034_server_coupons.sql"),
    },
    Migration {
        version: 35,
        name: "0035_balances",
        sql: include_str!("../../../migrations/0035_balances.sql"),
    },
    Migration {
        version: 36,
        name: "0036_unlink_removed_providers",
        sql: include_str!("../../../migrations/0036_unlink_removed_providers.sql"),
    },
    Migration {
        version: 37,
        name: "0037_gift_cards",
        sql: include_str!("../../../migrations/0037_gift_cards.sql"),
    },
];

const IDC_MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_idc",
        sql: include_str!("../../../migrations/idc/0001_idc.sql"),
    },
    Migration {
        version: 2,
        name: "0002_upgrades_and_coupons",
        sql: include_str!("../../../migrations/idc/0002_upgrades_and_coupons.sql"),
    },
    Migration {
        version: 3,
        name: "0003_everyday_business",
        sql: include_str!("../../../migrations/idc/0003_everyday_business.sql"),
    },
    Migration {
        version: 4,
        name: "0004_gift_cards",
        sql: include_str!("../../../migrations/idc/0004_gift_cards.sql"),
    },
    Migration {
        version: 5,
        name: "0005_data_disks",
        sql: include_str!("../../../migrations/idc/0005_data_disks.sql"),
    },
    Migration {
        version: 6,
        name: "0006_self_service",
        sql: include_str!("../../../migrations/idc/0006_self_service.sql"),
    },
    Migration {
        version: 7,
        name: "0007_upkeep",
        sql: include_str!("../../../migrations/idc/0007_upkeep.sql"),
    },
    Migration {
        version: 8,
        name: "0008_hourly_rules",
        sql: include_str!("../../../migrations/idc/0008_hourly_rules.sql"),
    },
];

pub const POSTGRES_MIGRATIONS: &[Migration] = &[
    Migration {
        version: 21,
        name: "0021_postgres_baseline",
        sql: include_str!("../../../migrations/postgres/0021_baseline.sql"),
    },
    Migration {
        version: 22,
        name: "0022_signin_methods",
        sql: include_str!("../../../migrations/postgres/0022_signin_methods.sql"),
    },
    Migration {
        version: 23,
        name: "0023_faqs_and_announcements",
        sql: include_str!("../../../migrations/postgres/0023_faqs_and_announcements.sql"),
    },
    Migration {
        version: 24,
        name: "0024_plan_billing",
        sql: include_str!("../../../migrations/postgres/0024_plan_billing.sql"),
    },
    Migration {
        version: 25,
        name: "0025_coupon_stacking",
        sql: include_str!("../../../migrations/postgres/0025_coupon_stacking.sql"),
    },
    Migration {
        version: 26,
        name: "0026_coupon_months",
        sql: include_str!("../../../migrations/postgres/0026_coupon_months.sql"),
    },
    Migration {
        version: 27,
        name: "0027_register_group",
        sql: include_str!("../../../migrations/postgres/0027_register_group.sql"),
    },
    Migration {
        version: 28,
        name: "0028_verified_email",
        sql: include_str!("../../../migrations/postgres/0028_verified_email.sql"),
    },
    Migration {
        version: 29,
        name: "0029_own_limits",
        sql: include_str!("../../../migrations/postgres/0029_own_limits.sql"),
    },
    Migration {
        version: 30,
        name: "0030_mail",
        sql: include_str!("../../../migrations/postgres/0030_mail.sql"),
    },
    Migration {
        version: 31,
        name: "0031_orders_outlive_users",
        sql: include_str!("../../../migrations/postgres/0031_orders_outlive_users.sql"),
    },
    Migration {
        version: 32,
        name: "0032_refresh_tokens",
        sql: include_str!("../../../migrations/postgres/0032_refresh_tokens.sql"),
    },
    Migration {
        version: 33,
        name: "0033_idc_permissions",
        sql: include_str!("../../../migrations/postgres/0033_idc_permissions.sql"),
    },
    Migration {
        version: 34,
        name: "0034_server_coupons",
        sql: include_str!("../../../migrations/postgres/0034_server_coupons.sql"),
    },
    Migration {
        version: 35,
        name: "0035_balances",
        sql: include_str!("../../../migrations/postgres/0035_balances.sql"),
    },
    Migration {
        version: 36,
        name: "0036_unlink_removed_providers",
        sql: include_str!("../../../migrations/postgres/0036_unlink_removed_providers.sql"),
    },
    Migration {
        version: 37,
        name: "0037_gift_cards",
        sql: include_str!("../../../migrations/postgres/0037_gift_cards.sql"),
    },
];

const IDC_POSTGRES_MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_idc",
        sql: include_str!("../../../migrations/idc/postgres/0001_idc.sql"),
    },
    Migration {
        version: 2,
        name: "0002_upgrades_and_coupons",
        sql: include_str!("../../../migrations/idc/postgres/0002_upgrades_and_coupons.sql"),
    },
    Migration {
        version: 3,
        name: "0003_everyday_business",
        sql: include_str!("../../../migrations/idc/postgres/0003_everyday_business.sql"),
    },
    Migration {
        version: 4,
        name: "0004_gift_cards",
        sql: include_str!("../../../migrations/idc/postgres/0004_gift_cards.sql"),
    },
    Migration {
        version: 5,
        name: "0005_data_disks",
        sql: include_str!("../../../migrations/idc/postgres/0005_data_disks.sql"),
    },
    Migration {
        version: 6,
        name: "0006_self_service",
        sql: include_str!("../../../migrations/idc/postgres/0006_self_service.sql"),
    },
    Migration {
        version: 7,
        name: "0007_upkeep",
        sql: include_str!("../../../migrations/idc/postgres/0007_upkeep.sql"),
    },
    Migration {
        version: 8,
        name: "0008_hourly_rules",
        sql: include_str!("../../../migrations/idc/postgres/0008_hourly_rules.sql"),
    },
];

/// The migrations of the main schema for this database's engine.
pub fn migrations_for(kind: DbKind) -> &'static [Migration] {
    match kind {
        DbKind::Sqlite => MIGRATIONS,
        DbKind::Postgres => POSTGRES_MIGRATIONS,
    }
}

/// The migrations of one schema, and the table that lists those that ran.
struct Track {
    ledger: &'static str,
    migrations: &'static [Migration],
}

fn tracks(kind: DbKind) -> [Track; 2] {
    let idc = match kind {
        DbKind::Sqlite => IDC_MIGRATIONS,
        DbKind::Postgres => IDC_POSTGRES_MIGRATIONS,
    };
    [
        Track {
            ledger: "_schema_migrations",
            migrations: migrations_for(kind),
        },
        Track {
            ledger: "idc._schema_migrations",
            migrations: idc,
        },
    ]
}

fn checksum_hex(sql: &str) -> String {
    let normalized = sql.replace("\r\n", "\n");
    let digest = Sha256::digest(normalized.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Returns `true` when every migration for `conn.kind()` is already recorded with a
/// matching checksum (read-only: creates no tables and writes nothing).
pub fn is_up_to_date(conn: &Database) -> Result<bool, String> {
    for track in tracks(conn.kind()) {
        let found = match conn.kind() {
            DbKind::Sqlite => {
                let schema = if track.ledger.starts_with("idc.") {
                    "idc"
                } else {
                    "main"
                };
                format!(
                    "SELECT 1 FROM {schema}.sqlite_master
                     WHERE type = 'table' AND name = '_schema_migrations'"
                )
            }
            DbKind::Postgres => {
                format!("SELECT 1 WHERE to_regclass('{}') IS NOT NULL", track.ledger)
            }
        };
        if conn.query_one(&found, &[])?.is_none() {
            return Ok(false);
        }
        let applied = applied_in(conn, track.ledger)?;
        for migration in track.migrations {
            if !is_applied(migration, &applied)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Fails if the migration ran with another text than it has now.
fn is_applied(migration: &Migration, applied: &[AppliedMigration]) -> Result<bool, String> {
    let Some(existing) = applied.iter().find(|m| m.version == migration.version) else {
        return Ok(false);
    };
    let expected = checksum_hex(migration.sql);
    if existing.checksum != expected {
        return Err(format!(
            "migration {} ({}) checksum mismatch: db={} code={expected}",
            migration.version, migration.name, existing.checksum
        ));
    }
    Ok(true)
}

/// Brings all schemas up to date. Returns the migrations of the main one.
pub fn run_migrations(conn: &Database) -> Result<Vec<AppliedMigration>, String> {
    let int = match conn.kind() {
        DbKind::Sqlite => "INTEGER",
        DbKind::Postgres => "BIGINT",
    };
    if conn.kind() == DbKind::Postgres {
        conn.exec_batch("CREATE SCHEMA IF NOT EXISTS idc")?;
    }
    for Track { ledger, migrations } in tracks(conn.kind()) {
        conn.exec_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {ledger} (
                version {int} PRIMARY KEY,
                name TEXT NOT NULL,
                checksum TEXT NOT NULL,
                applied_at {int} NOT NULL
            );"
        ))?;
        let applied = applied_in(conn, ledger)?;
        for migration in migrations {
            if is_applied(migration, &applied)? {
                continue;
            }
            conn.transaction(|tx| {
                tx.exec_batch(migration.sql)?;
                tx.execute(
                    &format!(
                        "INSERT INTO {ledger} (version, name, checksum, applied_at)
                         VALUES (?1, ?2, ?3, ?4)"
                    ),
                    &[
                        SqlValue::from(migration.version),
                        SqlValue::from(migration.name),
                        SqlValue::from(checksum_hex(migration.sql)),
                        SqlValue::from(Utc::now().timestamp()),
                    ],
                )?;
                Ok(())
            })?;
            tracing::info!(
                version = migration.version,
                name = migration.name,
                "applied database migration"
            );
        }
    }
    list_applied_migrations(conn)
}

pub fn list_applied_migrations(conn: &Database) -> Result<Vec<AppliedMigration>, String> {
    applied_in(conn, "_schema_migrations")
}

fn applied_in(conn: &Database, ledger: &str) -> Result<Vec<AppliedMigration>, String> {
    conn.query(
        &format!("SELECT version, name, checksum, applied_at FROM {ledger} ORDER BY version ASC"),
        &[],
    )?
    .iter()
    .map(|row| {
        Ok(AppliedMigration {
            version: row.get_i64(0)?,
            name: row.get_string(1)?,
            checksum: row.get_string(2)?,
            applied_at: row.get_i64(3)?,
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grants_of(conn: &Database, slug: &str) -> Vec<String> {
        conn.query(
            "SELECT gp.permission_code || '=' || gp.effect
             FROM permission_group_permissions gp
             JOIN permission_groups g ON g.id = gp.group_id
             WHERE g.slug = ?1
             ORDER BY gp.permission_code",
            &[SqlValue::from(slug)],
        )
        .unwrap()
        .iter()
        .map(|r| r.get_string(0).unwrap())
        .collect()
    }

    #[test]
    fn structured_permissions_migration_carries_grants_and_policies_over() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let (old, rest) = MIGRATIONS.split_at(10);
        assert_eq!(rest[0].name, "0011_structured_permissions");
        for m in old {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO permission_groups (slug, name, is_admin, enabled, policies_json, created_at, updated_at)
             VALUES ('sales', 'Sales', 1, 1,
                     '[{\"effect\":\"allow\",\"actions\":[\"subscriptions:write\",\"nodes:read\"],\"resources\":[\"subscriptions\"]},{\"effect\":\"deny\",\"actions\":[\"subscriptions:*\"],\"resources\":[\"*\"],\"conditions\":{\"regions\":[\"HK\"]}}]',
                     0, 0);
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'admin:access', 'allow' FROM permission_groups WHERE slug = 'sales';
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'subscriptions:read', 'allow' FROM permission_groups WHERE slug = 'sales';
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'users:write', 'deny' FROM permission_groups WHERE slug = 'sales';",
        )
        .unwrap();

        conn.exec_batch(rest[0].sql).unwrap();

        assert_eq!(
            grants_of(&conn, "sales"),
            [
                "admin:access=allow",
                "endpoints:read=allow",
                "orders:read=allow",
                "plans:read=allow",
                "subscriptions:read=allow",
                "system:read=allow",
                "users:create=deny",
                "users:delete=deny",
                "users:update=deny",
            ]
        );
        assert_eq!(
            grants_of(&conn, "members"),
            [
                "admin:access=deny",
                "portal:access=allow",
                "profile:update=allow"
            ]
        );
        let operators = grants_of(&conn, "operators");
        for code in [
            "machines:create",
            "machines:update",
            "machines:delete",
            "nodes:delete",
        ] {
            assert!(
                operators.contains(&format!("{code}=allow")),
                "{operators:?}"
            );
        }
        assert!(!operators.iter().any(|g| g.starts_with("users:create")));

        // The super administrator group holds every built-in permission.
        let total: i64 = conn
            .query_one("SELECT COUNT(*) FROM permissions WHERE is_system = 1", &[])
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(grants_of(&conn, "administrators").len() as i64, total);

        let retired: i64 = conn
            .query_one(
                "SELECT COUNT(*) FROM permissions WHERE code LIKE '%:write' OR code = 'portal:profile'",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(retired, 0);

        let policies = conn
            .query_one(
                "SELECT policies_json FROM permission_groups WHERE slug = 'sales'",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_string(0)
            .unwrap();
        let policies: serde_json::Value = serde_json::from_str(&policies).unwrap();
        assert_eq!(
            policies[0]["actions"],
            serde_json::json!([
                "endpoints:create",
                "endpoints:update",
                "endpoints:delete",
                "plans:create",
                "plans:update",
                "plans:delete",
                "subscriptions:create",
                "subscriptions:update",
                "subscriptions:delete",
                "orders:update",
                "system:update",
                "nodes:read"
            ])
        );
        assert_eq!(
            policies[0]["resources"],
            serde_json::json!(["endpoints", "plans", "subscriptions", "orders", "system"])
        );
        assert_eq!(
            policies[1]["actions"],
            serde_json::json!([
                "endpoints:*",
                "plans:*",
                "subscriptions:*",
                "orders:*",
                "system:*"
            ])
        );
        assert_eq!(
            policies[1]["conditions"]["regions"],
            serde_json::json!(["HK"])
        );
    }

    #[test]
    fn page_access_migration_keeps_what_each_group_could_see() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let (old, rest) = MIGRATIONS.split_at(11);
        assert_eq!(rest[0].name, "0012_page_access_permissions");
        for m in old {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO permission_groups (slug, name, is_admin, enabled, policies_json, created_at, updated_at)
             VALUES ('support', 'Support', 1, 1, '[]', 0, 0), ('finance', 'Finance', 1, 1, '[]', 0, 0);
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'admin:access', 'allow' FROM permission_groups WHERE slug IN ('support', 'finance');
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'users:read', 'allow' FROM permission_groups WHERE slug = 'support';
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'orders:read', 'allow' FROM permission_groups WHERE slug = 'finance';",
        )
        .unwrap();

        conn.exec_batch(rest[0].sql).unwrap();

        assert_eq!(
            grants_of(&conn, "support"),
            [
                "admin:access=allow",
                "dashboard:read=allow",
                "gateway:read=allow",
                "idc:read=allow",
                "users:read=allow",
            ]
        );
        assert_eq!(
            grants_of(&conn, "finance"),
            [
                "admin:access=allow",
                "dashboard:read=allow",
                "dashboard:revenue=allow",
                "gateway:read=allow",
                "idc:read=allow",
                "orders:read=allow",
            ]
        );
        // A denied admin entry gains nothing.
        assert_eq!(
            grants_of(&conn, "members"),
            [
                "admin:access=deny",
                "portal:access=allow",
                "profile:update=allow"
            ]
        );
        let total: i64 = conn
            .query_one("SELECT COUNT(*) FROM permissions WHERE is_system = 1", &[])
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(grants_of(&conn, "administrators").len() as i64, total);

        let stale: i64 = conn
            .query_one(
                "SELECT COUNT(*) FROM permissions WHERE category IN ('iam', 'infrastructure', 'subscription')",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(stale, 0);
    }
    #[test]
    fn entry_permissions_become_read() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let (old, rest) = MIGRATIONS.split_at(15);
        assert_eq!(rest[0].name, "0016_entry_is_read");
        for m in old {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO permission_groups (slug, name, is_admin, enabled, policies_json, created_at, updated_at)
             VALUES ('ops', 'Ops', 1, 1,
                     '[{\"effect\":\"allow\",\"actions\":[\"admin:access\",\"nodes:read\"],\"resources\":[\"admin\"]},{\"effect\":\"deny\",\"actions\":[\"portal:access\"],\"resources\":[\"*\"]}]',
                     0, 0);
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'admin:access', 'allow' FROM permission_groups WHERE slug = 'ops';",
        )
        .unwrap();

        conn.exec_batch(rest[0].sql).unwrap();

        assert_eq!(grants_of(&conn, "ops"), ["admin:read=allow"]);
        assert_eq!(
            grants_of(&conn, "members"),
            [
                "admin:read=deny",
                "portal:read=allow",
                "profile:update=allow"
            ]
        );
        let leftover: i64 = conn
            .query_one(
                "SELECT COUNT(*) FROM permissions WHERE code IN ('admin:access', 'portal:access')",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(leftover, 0);
        let total: i64 = conn
            .query_one("SELECT COUNT(*) FROM permissions WHERE is_system = 1", &[])
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(grants_of(&conn, "administrators").len() as i64, total);

        let policies = conn
            .query_one(
                "SELECT policies_json FROM permission_groups WHERE slug = 'ops'",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_string(0)
            .unwrap();
        let policies: serde_json::Value = serde_json::from_str(&policies).unwrap();
        assert_eq!(
            policies[0]["actions"],
            serde_json::json!(["admin:read", "nodes:read"])
        );
        assert_eq!(policies[1]["actions"], serde_json::json!(["portal:read"]));
    }
    #[test]
    fn revenue_and_sync_fold_into_read_and_update() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let (old, rest) = MIGRATIONS.split_at(16);
        assert_eq!(rest[0].name, "0017_fold_revenue_and_sync");
        for m in old {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO permission_groups (slug, name, is_admin, enabled, policies_json, created_at, updated_at)
             VALUES ('finance', 'Finance', 1, 1, '[{\"effect\":\"allow\",\"actions\":[\"machines:sync\"],\"resources\":[\"machines\"]}]', 0, 0),
                    ('ops', 'Ops', 1, 1, '[]', 0, 0);
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'dashboard:revenue', 'allow' FROM permission_groups WHERE slug = 'finance';
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'dashboard:read', 'allow' FROM permission_groups WHERE slug = 'ops';
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'dashboard:revenue', 'deny' FROM permission_groups WHERE slug = 'ops';
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'machines:sync', 'deny' FROM permission_groups WHERE slug = 'ops';",
        )
        .unwrap();

        conn.exec_batch(rest[0].sql).unwrap();

        assert_eq!(grants_of(&conn, "finance"), ["dashboard:read=allow"]);
        // An existing grant for the new code wins.
        assert_eq!(
            grants_of(&conn, "ops"),
            ["dashboard:read=allow", "machines:update=deny"]
        );
        let leftover: i64 = conn
            .query_one(
                "SELECT COUNT(*) FROM permissions WHERE code IN ('dashboard:revenue', 'machines:sync')",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(leftover, 0);
        let policies = conn
            .query_one(
                "SELECT policies_json FROM permission_groups WHERE slug = 'finance'",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_string(0)
            .unwrap();
        let policies: serde_json::Value = serde_json::from_str(&policies).unwrap();
        assert_eq!(
            policies[0]["actions"],
            serde_json::json!(["machines:update"])
        );
    }
    #[test]
    fn routes_survive_the_forward_mode_rebuild() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let (old, rest) = MIGRATIONS.split_at(19);
        assert_eq!(rest[0].name, "0020_forward_routes");
        for m in old {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO machines (machine_id, name, token, created_at, updated_at)
             VALUES ('m1', 'M1', 't', 0, 0);
             INSERT INTO nodes (machine_id, name, tag, protocol, port, created_at, updated_at)
             VALUES ('m1', 'N', 'n', 'vless', 443, 0, 0);
             INSERT INTO sub_endpoints (id, name, mode, node_id, chain_node_ids_json, port_override,
                 rate_multiplier, sort_order, remark, created_at, updated_at)
             VALUES (7, 'HK', 'direct', 1, '[1]', 8443, 1.5, 3, 'keep', 10, 20);",
        )
        .unwrap();
        conn.exec_batch(rest[0].sql).unwrap();
        let row = conn
            .query_one(
                "SELECT name, node_id, port_override, rate_multiplier, remark, relay_node_id,
                        relay_proxy_protocol, updated_at
                 FROM sub_endpoints WHERE id = 7",
                &[],
            )
            .unwrap()
            .unwrap();
        assert_eq!(row.get_string(0).unwrap(), "HK");
        assert_eq!(row.get_opt_i64(1).unwrap(), Some(1));
        assert_eq!(row.get_opt_i64(2).unwrap(), Some(8443));
        assert_eq!(row.get_opt_f64(3).unwrap(), Some(1.5));
        assert_eq!(row.get_string(4).unwrap(), "keep");
        assert_eq!(row.get_opt_i64(5).unwrap(), None);
        assert_eq!(row.get_i64(6).unwrap(), 1);
        assert_eq!(row.get_i64(7).unwrap(), 20);
        conn.exec_batch(
            "INSERT INTO sub_endpoints (name, mode, node_id, relay_node_id, created_at, updated_at)
             VALUES ('relay', 'forward', 1, 1, 0, 0);
             DELETE FROM nodes WHERE id = 1;",
        )
        .unwrap();
        let orphaned = conn
            .query_one(
                "SELECT COUNT(*) FROM sub_endpoints WHERE node_id IS NULL AND relay_node_id IS NULL",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(orphaned, 2);
    }

    #[test]
    fn user_subscriptions_fold_into_orders() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let (old, rest) = MIGRATIONS.split_at(18);
        assert_eq!(rest[0].name, "0019_coupons_and_tickets");
        for m in old {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO permission_groups (slug, name, is_admin, enabled, policies_json, created_at, updated_at)
             VALUES ('sales', 'Sales', 1, 1, '[{\"effect\":\"allow\",\"actions\":[\"subscriptions:update\"],\"resources\":[\"subscriptions\"]}]', 0, 0);
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'subscriptions:read', 'allow' FROM permission_groups WHERE slug = 'sales';
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'subscriptions:delete', 'deny' FROM permission_groups WHERE slug = 'sales';
             INSERT INTO permission_group_permissions (group_id, permission_code, effect)
             SELECT id, 'orders:read', 'allow' FROM permission_groups WHERE slug = 'sales';",
        )
        .unwrap();

        conn.exec_batch(rest[0].sql).unwrap();

        assert_eq!(
            grants_of(&conn, "sales"),
            ["orders:delete=deny", "orders:read=allow"]
        );
        let leftover: i64 = conn
            .query_one(
                "SELECT COUNT(*) FROM permissions WHERE code LIKE 'subscriptions:%'",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(leftover, 0);
        let total: i64 = conn
            .query_one("SELECT COUNT(*) FROM permissions WHERE is_system = 1", &[])
            .unwrap()
            .unwrap()
            .get_i64(0)
            .unwrap();
        assert_eq!(grants_of(&conn, "administrators").len() as i64, total);
        let policies = conn
            .query_one(
                "SELECT policies_json FROM permission_groups WHERE slug = 'sales'",
                &[],
            )
            .unwrap()
            .unwrap()
            .get_string(0)
            .unwrap();
        let policies: serde_json::Value = serde_json::from_str(&policies).unwrap();
        assert_eq!(policies[0]["actions"], serde_json::json!(["orders:update"]));
        assert_eq!(policies[0]["resources"], serde_json::json!(["orders"]));
    }

    #[test]
    fn upgrades_keep_the_group_new_users_already_joined() {
        // (state of the groups before the upgrade, the group new users joined then)
        for (before, expected) in [
            ("SELECT 1", Some("members")),
            (
                "UPDATE permission_groups SET enabled = 0 WHERE slug = 'members'",
                Some("trial"),
            ),
            (
                "DELETE FROM permission_groups WHERE slug = 'members'",
                Some("trial"),
            ),
            (
                "UPDATE permission_groups SET enabled = 0 WHERE is_admin = 0",
                None,
            ),
        ] {
            let conn = Database::open_sqlite(":memory:").unwrap();
            let at = MIGRATIONS.iter().position(|m| m.version == 27).unwrap();
            for m in &MIGRATIONS[..at] {
                conn.exec_batch(m.sql).unwrap();
            }
            conn.exec_batch(&format!(
                "INSERT INTO permission_groups (slug, name, is_admin, enabled, created_at, updated_at)
                 VALUES ('trial', 'Trial', 0, 1, 0, 0), ('later', 'Later', 0, 1, 0, 0);
                 {before};"
            ))
            .unwrap();
            conn.exec_batch(MIGRATIONS[at].sql).unwrap();
            let marked: Vec<String> = conn
                .query(
                    "SELECT slug FROM permission_groups WHERE register_default = 1",
                    &[],
                )
                .unwrap()
                .iter()
                .map(|r| r.get_string(0).unwrap())
                .collect();
            assert_eq!(marked, expected.into_iter().collect::<Vec<_>>(), "{before}");
        }
    }

    #[test]
    fn earlier_addresses_count_as_confirmed_where_that_can_be_told() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let at = MIGRATIONS.iter().position(|m| m.version == 28).unwrap();
        for m in &MIGRATIONS[..at] {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO users (id, username, display_name, email, password_hash, group_id, created_at, updated_at)
             SELECT n, 'u' || n, '', CASE n WHEN 5 THEN '' ELSE 'U' || n || '@x.test' END, '',
                    (SELECT MIN(id) FROM permission_groups), 0, 0
             FROM (SELECT 1 AS n UNION SELECT 2 UNION SELECT 3 UNION SELECT 4 UNION SELECT 5);
             INSERT INTO user_identities (user_id, provider, subject, email, created_at)
             VALUES (1, 'github', 'a', 'u1@x.test', 0), (2, 'github', 'b', 'other@x.test', 0),
                    (5, 'telegram', 'c', '', 0);
             INSERT INTO email_codes (purpose, email, user_id, code_hash, client_ip, created_at, expires_at, consumed_at)
             VALUES ('register', 'u3@x.test', NULL, 'h', '', 0, 0, 1),
                    ('login', 'u4@x.test', 4, 'h', '', 0, 0, NULL);",
        )
        .unwrap();
        conn.exec_batch(MIGRATIONS[at].sql).unwrap();
        let confirmed: Vec<i64> = conn
            .query(
                "SELECT id FROM users WHERE verified_email <> '' ORDER BY id",
                &[],
            )
            .unwrap()
            .iter()
            .map(|r| r.get_i64(0).unwrap())
            .collect();
        assert_eq!(confirmed, [1, 3]);
    }

    #[test]
    fn links_to_removed_providers_go() {
        let at = MIGRATIONS.iter().position(|m| m.version == 36).unwrap();
        for (settings, expected) in [
            (None, vec![]),
            (Some(r#"{"providers":[]}"#), vec![]),
            (
                Some(r#"{"providers":[{"code":"sso","enabled":false},{"code":"github"}]}"#),
                vec!["github", "sso"],
            ),
        ] {
            let conn = Database::open_sqlite(":memory:").unwrap();
            for m in &MIGRATIONS[..at] {
                conn.exec_batch(m.sql).unwrap();
            }
            conn.exec_batch(
                "INSERT INTO users (id, username, display_name, password_hash, group_id, created_at, updated_at)
                 SELECT 1, 'alice', '', '', MIN(id), 0, 0 FROM permission_groups;
                 INSERT INTO user_identities (user_id, provider, subject, created_at)
                 VALUES (1, 'github', 'a', 0), (1, 'sso', 'b', 0), (1, 'gone', 'c', 0);",
            )
            .unwrap();
            if let Some(value) = settings {
                conn.execute(
                    "INSERT INTO system_settings (key, value, updated_at) VALUES ('signin', ?1, 0)",
                    &[value.into()],
                )
                .unwrap();
            }
            conn.exec_batch(MIGRATIONS[at].sql).unwrap();
            let left: Vec<String> = conn
                .query(
                    "SELECT provider FROM user_identities ORDER BY provider",
                    &[],
                )
                .unwrap()
                .iter()
                .map(|r| r.get_string(0).unwrap())
                .collect();
            assert_eq!(left, expected, "{settings:?}");
        }
    }

    #[test]
    fn postgres_and_sqlite_migrations_stay_in_step() {
        let baseline = POSTGRES_MIGRATIONS
            .first()
            .expect("postgres migrations start with baseline")
            .version;
        assert_eq!(baseline, 21);
        let sqlite_from_baseline: Vec<i64> = MIGRATIONS
            .iter()
            .map(|m| m.version)
            .filter(|&v| v >= baseline)
            .collect();
        let pg_versions: Vec<i64> = POSTGRES_MIGRATIONS.iter().map(|m| m.version).collect();
        assert_eq!(
            sqlite_from_baseline, pg_versions,
            "every migration from {baseline} onward must exist for both SQLite and PostgreSQL"
        );
    }

    #[test]
    fn server_orders_survive_the_rebuild() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let old = &IDC_MIGRATIONS[2];
        assert_eq!(old.name, "0003_everyday_business");
        for m in MIGRATIONS.iter().chain(&IDC_MIGRATIONS[..2]) {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO idc.orders (id, order_no, user_id, username, kind, instance_id, title,
                months, amount_cents, currency, provider, provider_trade_no, status, config_json,
                checkout_url, instructions, created_at, paid_at, updated_at, coupon_id, coupon_code,
                discount_cents)
             VALUES (9, 'N1', 7, 'alice', 'renew', 'i', 'T', 3, 100, 'CNY', 'alipay', 'T1', 'paid',
                '{\"a\":1}', 'u', 'x', 11, 12, 13, 5, 'C', 1);",
        )
        .unwrap();
        let orders = || {
            let sql = "SELECT id || order_no || user_id || username || kind || instance_id || title
                    || months || amount_cents || currency || provider || provider_trade_no || status
                    || config_json || checkout_url || instructions || created_at || paid_at
                    || updated_at || coupon_id || coupon_code || discount_cents FROM idc.orders";
            conn.query_one(sql, &[]).unwrap().unwrap().get_string(0)
        };
        let before = orders().unwrap();
        for m in &IDC_MIGRATIONS[2..] {
            conn.transaction(|tx| tx.exec_batch(m.sql)).unwrap();
            assert_eq!(orders().unwrap(), before, "{}", m.name);
        }
        assert!(conn.exec_batch("INSERT INTO idc.orders (order_no, user_id, username, kind, title, months, amount_cents, currency, provider, status, created_at, updated_at) VALUES ('N1', 1, 'a', 'new', 't', 1, 1, 'CNY', 'x', 'paid', 1, 1)").is_err());
    }

    #[test]
    fn orders_survive_the_rebuild_and_then_their_buyers() {
        let conn = Database::open_sqlite(":memory:").unwrap();
        let (old, rest) = MIGRATIONS.split_at(30);
        assert_eq!(rest[0].name, "0031_orders_outlive_users");
        for m in old {
            conn.exec_batch(m.sql).unwrap();
        }
        conn.exec_batch(
            "INSERT INTO users (id, username, display_name, password_hash, group_id, created_at, updated_at)
             SELECT 7, 'alice', 'Alice', 'x', MIN(id), 0, 0 FROM permission_groups;
             INSERT INTO sub_plans (id, slug, name, created_at, updated_at) VALUES (3, 'p', 'P', 0, 0);
             INSERT INTO coupons (id, code, kind, value, created_at, updated_at) VALUES (5, 'C', 'amount', 1, 0, 0);
             INSERT INTO sub_orders (id, order_no, user_id, plan_id, amount_cents, currency, payment_provider,
                provider_trade_no, status, paid_at, metadata_json, created_at, updated_at, coupon_id,
                coupon_code, discount_cents, months)
             VALUES (9, 'N1', 7, 3, 100, 'USD', 'alipay', 'T1', 'paid', 11, '{\"a\":1}', 12, 13, 5, 'C', 1, 6);",
        )
        .unwrap();
        let orders = || {
            let sql = "SELECT id || order_no || plan_id || amount_cents || currency || payment_provider
                    || provider_trade_no || status || paid_at || metadata_json || created_at || updated_at
                    || coupon_id || coupon_code || discount_cents || months, user_id FROM sub_orders";
            let row = conn.query_one(sql, &[]).unwrap().unwrap();
            (row.get_string(0).unwrap(), row.get_opt_i64(1).unwrap())
        };
        let before = orders();
        assert_eq!(before.1, Some(7));

        conn.transaction(|tx| tx.exec_batch(rest[0].sql)).unwrap();
        assert_eq!(orders(), before);

        conn.execute("DELETE FROM users WHERE id = 7", &[]).unwrap();
        assert_eq!(orders(), (before.0, None));
    }
}
