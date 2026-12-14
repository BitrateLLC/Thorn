-- Coupons (优惠管理), support tickets (工单管理), and user subscriptions folded into
-- the orders page (订单管理).

-- 1. Coupons
CREATE TABLE IF NOT EXISTS coupons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL DEFAULT '',
    -- 'percent': value is the percentage off (1-100); 'amount': value is cents off
    kind TEXT NOT NULL CHECK (kind IN ('percent', 'amount')),
    value INTEGER NOT NULL,
    -- JSON array of plan ids; empty means every plan
    plan_ids_json TEXT NOT NULL DEFAULT '[]',
    -- NULL means no limit
    max_uses INTEGER,
    per_user_limit INTEGER,
    starts_at INTEGER,
    expires_at INTEGER,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

-- An order remembers the coupon it used. Pending and paid orders count as uses.
ALTER TABLE sub_orders ADD COLUMN coupon_id INTEGER REFERENCES coupons(id) ON DELETE SET NULL;
ALTER TABLE sub_orders ADD COLUMN coupon_code TEXT;
ALTER TABLE sub_orders ADD COLUMN discount_cents INTEGER NOT NULL DEFAULT 0;
CREATE INDEX IF NOT EXISTS idx_sub_orders_coupon ON sub_orders(coupon_id, status);

-- 2. Tickets
CREATE TABLE IF NOT EXISTS tickets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    subject TEXT NOT NULL,
    -- 'open': waiting for staff; 'answered': staff replied; 'closed'
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'answered', 'closed')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_tickets_user ON tickets(user_id, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_tickets_status ON tickets(status, updated_at DESC);

CREATE TABLE IF NOT EXISTS ticket_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ticket_id INTEGER NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
    author_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    is_staff INTEGER NOT NULL DEFAULT 0,
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ticket_messages_ticket ON ticket_messages(ticket_id, id);

-- 3. Permissions
INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('coupons:read', '查看优惠码', 'coupons', 'read', 'subscriptions', '查看优惠码与使用次数', 1, strftime('%s', 'now')),
    ('coupons:create', '新增优惠码', 'coupons', 'create', 'subscriptions', '创建优惠码', 1, strftime('%s', 'now')),
    ('coupons:update', '修改优惠码', 'coupons', 'update', 'subscriptions', '编辑、启用或停用优惠码', 1, strftime('%s', 'now')),
    ('coupons:delete', '删除优惠码', 'coupons', 'delete', 'subscriptions', '删除优惠码；用过它的订单保留优惠记录', 1, strftime('%s', 'now')),
    ('tickets:read', '查看工单', 'tickets', 'read', 'users', '查看用户提交的工单与对话', 1, strftime('%s', 'now')),
    ('tickets:update', '处理工单', 'tickets', 'update', 'users', '回复、关闭或重新打开工单', 1, strftime('%s', 'now')),
    ('tickets:delete', '删除工单', 'tickets', 'delete', 'users', '删除工单及其对话', 1, strftime('%s', 'now')),
    ('orders:create', '发放订阅', 'orders', 'create', 'subscriptions', '给用户发放或续期订阅', 1, strftime('%s', 'now')),
    ('orders:delete', '删除订阅', 'orders', 'delete', 'subscriptions', '删除用户订阅', 1, strftime('%s', 'now'));

UPDATE permissions SET name = '查看订单', description = '查看订单与用户订阅，预览订阅配置' WHERE code = 'orders:read';
UPDATE permissions SET name = '处理订单', description = '确认或取消订单，暂停、恢复订阅与重置订阅密钥' WHERE code = 'orders:update';
UPDATE permissions SET category = 'users' WHERE code LIKE 'users:%' AND is_system = 1;

-- 4. User subscriptions now live on the orders page: subscriptions:* folds into orders:*
--    with the same effect; an existing grant for the new code is kept.
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT group_id, 'orders:' || substr(permission_code, length('subscriptions:') + 1), effect
FROM permission_group_permissions
WHERE permission_code IN ('subscriptions:read', 'subscriptions:create', 'subscriptions:update', 'subscriptions:delete');
DELETE FROM permission_group_permissions WHERE permission_code LIKE 'subscriptions:%';
DELETE FROM permissions WHERE code LIKE 'subscriptions:%';

UPDATE permission_groups SET policies_json =
    REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(
        policies_json,
        '"subscriptions:read"', '"orders:read"'),
        '"subscriptions:create"', '"orders:create"'),
        '"subscriptions:update"', '"orders:update"'),
        '"subscriptions:delete"', '"orders:delete"'),
        '"subscriptions:*"', '"orders:*"'),
        '"subscriptions"', '"orders"');

-- 5. The super administrator group holds every built-in permission.
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p
WHERE g.slug = 'administrators' AND p.is_system = 1;
