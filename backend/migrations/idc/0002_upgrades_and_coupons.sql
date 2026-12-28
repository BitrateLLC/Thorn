-- Orders for a bigger product, and coupons. SQLite cannot change a check, so the table is
-- built anew; nothing refers to it.
CREATE TABLE idc.orders_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL UNIQUE,
    user_id INTEGER NOT NULL,
    username TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('new', 'renew', 'upgrade')),
    product_id INTEGER REFERENCES products(id) ON DELETE SET NULL,
    -- without a foreign key: orders outlive instances
    instance_id TEXT,
    title TEXT NOT NULL,
    -- 0 for an upgrade
    months INTEGER NOT NULL,
    -- after the coupon
    amount_cents INTEGER NOT NULL,
    currency TEXT NOT NULL,
    provider TEXT NOT NULL,
    provider_trade_no TEXT,
    status TEXT NOT NULL CHECK (status IN ('pending', 'paid', 'cancelled')),
    -- what the buyer chose, and what the amount was worked out from
    config_json TEXT NOT NULL DEFAULT '{}',
    checkout_url TEXT,
    instructions TEXT,
    created_at INTEGER NOT NULL,
    paid_at INTEGER,
    updated_at INTEGER NOT NULL,
    -- of the main schema, without a foreign key: orders outlive coupons
    coupon_id INTEGER,
    coupon_code TEXT,
    discount_cents INTEGER NOT NULL DEFAULT 0
);
INSERT INTO idc.orders_new (id, order_no, user_id, username, kind, product_id, instance_id,
    title, months, amount_cents, currency, provider, provider_trade_no, status, config_json,
    checkout_url, instructions, created_at, paid_at, updated_at)
SELECT id, order_no, user_id, username, kind, product_id, instance_id,
    title, months, amount_cents, currency, provider, provider_trade_no, status, config_json,
    checkout_url, instructions, created_at, paid_at, updated_at
FROM idc.orders;
DROP TABLE idc.orders;
ALTER TABLE idc.orders_new RENAME TO orders;
CREATE INDEX idc.idx_orders_user ON orders(user_id, id);
CREATE INDEX idc.idx_orders_status ON orders(status, created_at);
CREATE INDEX idc.idx_orders_coupon ON orders(coupon_id, user_id) WHERE coupon_id IS NOT NULL;
