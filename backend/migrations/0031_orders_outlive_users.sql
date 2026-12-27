-- Orders stay when the account of their buyer is deleted, so income and refunds can still be
-- looked up. `username` is the name of a deleted buyer; it is empty while the account exists.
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
    coupon_id INTEGER REFERENCES coupons(id) ON DELETE SET NULL,
    coupon_code TEXT,
    discount_cents INTEGER NOT NULL DEFAULT 0,
    months INTEGER NOT NULL DEFAULT 0,
    username TEXT NOT NULL DEFAULT ''
);
INSERT INTO sub_orders_new (
    id, order_no, user_id, plan_id, amount_cents, currency, payment_provider,
    provider_trade_no, status, paid_at, metadata_json, created_at, updated_at,
    coupon_id, coupon_code, discount_cents, months
)
SELECT
    id, order_no, user_id, plan_id, amount_cents, currency, payment_provider,
    provider_trade_no, status, paid_at, metadata_json, created_at, updated_at,
    coupon_id, coupon_code, discount_cents, months
FROM sub_orders;
DROP TABLE sub_orders;
ALTER TABLE sub_orders_new RENAME TO sub_orders;
CREATE INDEX idx_sub_orders_user ON sub_orders(user_id, created_at DESC);
CREATE INDEX idx_sub_orders_status ON sub_orders(status, created_at DESC);
CREATE INDEX idx_sub_orders_coupon ON sub_orders(coupon_id, status);
