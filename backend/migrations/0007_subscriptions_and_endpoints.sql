-- Subscription, Relay Endpoint, Plan, Order (Payment Hook), and Multi-Client Template schema.

ALTER TABLE machines ADD COLUMN public_host TEXT;

CREATE TABLE IF NOT EXISTS sub_endpoints (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    mode TEXT NOT NULL DEFAULT 'direct' CHECK (mode IN ('direct', 'chain')),
    node_id INTEGER REFERENCES nodes(id) ON DELETE SET NULL,
    chain_node_ids_json TEXT NOT NULL DEFAULT '[]',
    host_override TEXT,
    port_override INTEGER,
    sni_override TEXT,
    fingerprint TEXT,
    skip_cert_verify INTEGER NOT NULL DEFAULT 0,
    rate_multiplier REAL NOT NULL DEFAULT 1.0,
    sort_order INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    client_overrides_json TEXT NOT NULL DEFAULT '{}',
    remark TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sub_endpoints_enabled_sort ON sub_endpoints(enabled, sort_order, id);

CREATE TABLE IF NOT EXISTS sub_plans (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    price_cents INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL DEFAULT 'CNY',
    duration_days INTEGER NOT NULL DEFAULT 30,
    traffic_limit_bytes INTEGER,
    speed_limit_bps INTEGER,
    device_limit INTEGER,
    endpoint_ids_json TEXT NOT NULL DEFAULT '[]',
    visible INTEGER NOT NULL DEFAULT 1,
    enabled INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sub_plans_visible_sort ON sub_plans(visible, enabled, sort_order, id);

CREATE TABLE IF NOT EXISTS user_subscriptions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
    plan_id INTEGER REFERENCES sub_plans(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'expired', 'quota_exceeded', 'suspended')),
    sub_token TEXT NOT NULL UNIQUE,
    proxy_uuid TEXT NOT NULL UNIQUE,
    proxy_password TEXT NOT NULL,
    ss2022_key_16 TEXT NOT NULL,
    ss2022_key_32 TEXT NOT NULL,
    traffic_limit_bytes INTEGER,
    used_up INTEGER NOT NULL DEFAULT 0,
    used_down INTEGER NOT NULL DEFAULT 0,
    speed_limit_bps INTEGER,
    device_limit INTEGER,
    started_at INTEGER NOT NULL,
    expires_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_user_subs_plan_status ON user_subscriptions(plan_id, status);
CREATE INDEX IF NOT EXISTS idx_user_subs_token ON user_subscriptions(sub_token);

CREATE TABLE IF NOT EXISTS sub_orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL UNIQUE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    plan_id INTEGER NOT NULL REFERENCES sub_plans(id) ON DELETE RESTRICT,
    amount_cents INTEGER NOT NULL,
    currency TEXT NOT NULL DEFAULT 'CNY',
    payment_provider TEXT NOT NULL DEFAULT 'manual',
    provider_trade_no TEXT,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'paid', 'cancelled', 'refunded')),
    paid_at INTEGER,
    metadata_json TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sub_orders_user ON sub_orders(user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_sub_orders_status ON sub_orders(status, created_at DESC);

CREATE TABLE IF NOT EXISTS sub_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    client_type TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    content TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- Seed PBAC permissions for subscription & relay endpoint management
INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('subscriptions:read', '查看订阅与线路', 'subscriptions', 'read', 'subscription', '查看发布线路（含链式 Relay）、套餐、用户订阅、订单与客户端模板', 1, strftime('%s', 'now')),
    ('subscriptions:write', '管理订阅与线路', 'subscriptions', 'write', 'subscription', '创建和编辑发布线路、套餐、发放/重置用户订阅、确认订单及编辑客户端模板', 1, strftime('%s', 'now'));

-- Seed administrators explicit grants for the new permissions as well
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT id, 'subscriptions:read', 'allow' FROM permission_groups WHERE slug = 'administrators';
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT id, 'subscriptions:write', 'allow' FROM permission_groups WHERE slug = 'administrators';
