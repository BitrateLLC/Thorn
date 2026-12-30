-- Gift cards take the place of coupons. A batch says what its cards do; its cards either share
-- one code that everybody may use (as coupons did), or each has a code of its own that works
-- once. Batches made from coupons keep their ids, so orders still point at them.
CREATE TABLE gift_batches (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL DEFAULT '',
    -- 'discount', 'balance', 'traffic_reset', …; the same as in effect_json
    kind TEXT NOT NULL,
    effect_json TEXT NOT NULL,
    -- the shared code; NULL when every card has its own
    code TEXT UNIQUE,
    -- NULL means no limit
    max_uses INTEGER,
    per_user_limit INTEGER,
    starts_at INTEGER,
    expires_at INTEGER,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
INSERT INTO gift_batches (id, name, kind, effect_json, code, max_uses, per_user_limit, starts_at,
    expires_at, enabled, created_at, updated_at)
SELECT id, name, 'discount',
    json_object('kind', 'discount', 'unit', kind, 'value', value,
        'per_month', json(CASE WHEN per_month = 1 THEN 'true' ELSE 'false' END),
        'max_months', max_months, 'scope', scope, 'plan_ids', json(plan_ids_json),
        'product_ids', json(product_ids_json),
        'stackable', json(CASE WHEN stackable = 1 THEN 'true' ELSE 'false' END)),
    code, max_uses, per_user_limit, starts_at, expires_at, enabled, created_at, updated_at
FROM coupons;
-- Ids of deleted coupons are not given out again: old orders for machines still name them.
DELETE FROM sqlite_sequence WHERE name = 'gift_batches';
INSERT INTO sqlite_sequence (name, seq) SELECT 'gift_batches', seq FROM sqlite_sequence WHERE name = 'coupons';

-- Cards with a code of their own. Only a hash is kept: whoever reads the table cannot spend
-- them.
CREATE TABLE gift_cards (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    batch_id INTEGER NOT NULL REFERENCES gift_batches(id) ON DELETE CASCADE,
    code_hash TEXT NOT NULL UNIQUE,
    -- the last characters, to tell cards apart
    tail TEXT NOT NULL,
    voided INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_gift_cards_batch ON gift_cards(batch_id, id);

-- Discounts users have put into their account, to choose from when they pay.
CREATE TABLE gift_holdings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    batch_id INTEGER NOT NULL REFERENCES gift_batches(id) ON DELETE CASCADE,
    -- NULL for a shared code
    card_id INTEGER UNIQUE REFERENCES gift_cards(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX idx_gift_holdings_shared ON gift_holdings(user_id, batch_id) WHERE card_id IS NULL;
CREATE INDEX idx_gift_holdings_user ON gift_holdings(user_id, id);

-- Cards that did something at once. Stays when the batch or the account is gone. The uses of
-- discounts are the orders that name them.
CREATE TABLE gift_redemptions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    batch_id INTEGER REFERENCES gift_batches(id) ON DELETE SET NULL,
    card_id INTEGER UNIQUE REFERENCES gift_cards(id) ON DELETE SET NULL,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    username TEXT NOT NULL,
    name TEXT NOT NULL,
    effect_json TEXT NOT NULL,
    -- what it was used on, if there was a choice
    target TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_gift_redemptions_batch ON gift_redemptions(batch_id, user_id);

-- Orders point at batches instead of coupons, and at the card if it had a code of its own.
CREATE TABLE sub_orders_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL UNIQUE,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    plan_id INTEGER NOT NULL REFERENCES sub_plans(id) ON DELETE RESTRICT,
    amount_cents INTEGER NOT NULL,
    currency TEXT NOT NULL DEFAULT 'CNY',
    payment_provider TEXT NOT NULL DEFAULT 'manual',
    provider_trade_no TEXT,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'paid', 'cancelled', 'refunded')),
    paid_at INTEGER,
    metadata_json TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    coupon_id INTEGER REFERENCES gift_batches(id) ON DELETE SET NULL,
    coupon_code TEXT,
    discount_cents INTEGER NOT NULL DEFAULT 0,
    months INTEGER NOT NULL DEFAULT 0,
    username TEXT NOT NULL DEFAULT '',
    gift_card_id INTEGER REFERENCES gift_cards(id) ON DELETE SET NULL
);
INSERT INTO sub_orders_new (
    id, order_no, user_id, plan_id, amount_cents, currency, payment_provider,
    provider_trade_no, status, paid_at, metadata_json, created_at, updated_at,
    coupon_id, coupon_code, discount_cents, months, username
)
SELECT
    id, order_no, user_id, plan_id, amount_cents, currency, payment_provider,
    provider_trade_no, status, paid_at, metadata_json, created_at, updated_at,
    coupon_id, coupon_code, discount_cents, months, username
FROM sub_orders;
DROP TABLE sub_orders;
ALTER TABLE sub_orders_new RENAME TO sub_orders;
CREATE INDEX idx_sub_orders_user ON sub_orders(user_id, created_at DESC);
CREATE INDEX idx_sub_orders_status ON sub_orders(status, created_at DESC);
CREATE INDEX idx_sub_orders_coupon ON sub_orders(coupon_id, status);
CREATE INDEX idx_sub_orders_gift_card ON sub_orders(gift_card_id) WHERE gift_card_id IS NOT NULL;
DROP TABLE coupons;

-- Balances can grow by a gift card. SQLite cannot change a check, so the table is built anew.
CREATE TABLE balance_entries_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    currency TEXT NOT NULL,
    -- negative when something was paid
    cents INTEGER NOT NULL,
    -- what was left afterwards
    balance INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('topup', 'payment', 'refund', 'adjust', 'gift')),
    order_no TEXT,
    note TEXT NOT NULL DEFAULT '',
    -- the administrator, if one did it
    actor TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
INSERT INTO balance_entries_new
    (id, user_id, currency, cents, balance, kind, order_no, note, actor, created_at)
SELECT id, user_id, currency, cents, balance, kind, order_no, note, actor, created_at
FROM balance_entries;
DROP TABLE balance_entries;
ALTER TABLE balance_entries_new RENAME TO balance_entries;
CREATE INDEX idx_balance_entries_user ON balance_entries(user_id, id);

-- Discounts keep the permissions of coupons; anything else is worth money and has its own.
UPDATE permissions SET name = '查看礼品卡', description = '查看礼品卡与使用记录' WHERE code = 'coupons:read';
UPDATE permissions SET name = '新增打折卡', description = '生成打折卡' WHERE code = 'coupons:create';
UPDATE permissions SET name = '修改打折卡', description = '编辑、启用、停用或作废打折卡' WHERE code = 'coupons:update';
UPDATE permissions SET name = '删除打折卡', description = '删除打折卡；用过它的订单保留优惠记录' WHERE code = 'coupons:delete';
INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('gifts:create', '新增礼品卡', 'gifts', 'create', 'subscriptions', '生成余额卡、流量重置卡等直接到账的卡，相当于可以发钱', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('gifts:update', '修改礼品卡', 'gifts', 'update', 'subscriptions', '编辑、启用、停用或作废余额卡、流量重置卡等', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('gifts:delete', '删除礼品卡', 'gifts', 'delete', 'subscriptions', '删除余额卡、流量重置卡等', 1, CAST(strftime('%s', 'now') AS INTEGER));

-- The super administrator group holds every built-in permission.
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p ON p.resource = 'gifts'
WHERE g.slug = 'administrators' AND p.is_system = 1;
