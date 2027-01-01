-- Nodes that take a rest, addresses customers buy and change themselves, billing by the hour,
-- private networks, discs of one's own, machines that are too busy, and keys for programs.

-- The nodes that take no new machines, and which of those are being emptied.
ALTER TABLE idc.clusters ADD COLUMN resting_json TEXT NOT NULL DEFAULT '{}';
-- Disc images customers may start from: an id and a name.
ALTER TABLE idc.clusters ADD COLUMN isos_json TEXT NOT NULL DEFAULT '[]';
-- Where private networks are, and the VLANs they may have; 'null' if there are none.
ALTER TABLE idc.clusters ADD COLUMN private_json TEXT NOT NULL DEFAULT 'null';

-- Price of a further address, how many, and what changing one costs; 'null' if none are on sale.
ALTER TABLE idc.products ADD COLUMN addresses_json TEXT NOT NULL DEFAULT 'null';
-- Can also be had by the hour, paid from the balance.
ALTER TABLE idc.products ADD COLUMN hourly_cents INTEGER;

-- A month, for one bought on top.
ALTER TABLE idc.ips ADD COLUMN price_cents INTEGER NOT NULL DEFAULT 0;

-- By the hour: expires_at is then how far it is paid.
ALTER TABLE idc.instances ADD COLUMN hourly_cents INTEGER;
-- When its owner last changed an address.
ALTER TABLE idc.instances ADD COLUMN address_changed_at INTEGER;
-- In the private network of its owner.
ALTER TABLE idc.instances ADD COLUMN private_ip TEXT;
-- What it is too busy with, since when, and whether it was slowed down; 'null' if nothing.
ALTER TABLE idc.instances ADD COLUMN abuse_json TEXT NOT NULL DEFAULT 'null';
-- May be as busy as it likes.
ALTER TABLE idc.instances ADD COLUMN abuse_exempt INTEGER NOT NULL DEFAULT 0;

-- One for each customer on a cluster. Kept as long as they have a machine there, so that no
-- other customer gets a VLAN one of these may still be in.
CREATE TABLE idc.private_networks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    cluster_id INTEGER NOT NULL REFERENCES clusters(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL,
    vlan INTEGER NOT NULL,
    UNIQUE (cluster_id, user_id),
    UNIQUE (cluster_id, vlan)
);

-- With these a customer's programs look after their machines.
CREATE TABLE idc.api_keys (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    -- SHA-256 of the key; it is shown once
    hash TEXT NOT NULL UNIQUE,
    -- how it begins, to tell them apart
    hint TEXT NOT NULL,
    -- may only look
    read_only INTEGER NOT NULL DEFAULT 0,
    -- of the password at that time: a new password ends all keys
    password_mark TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER
);
CREATE INDEX idc.idx_api_keys_user ON api_keys(user_id);

-- The check on the kind of an order goes: SQLite cannot change one, and building the table anew
-- for every new kind is a lot of risk for little. Nothing refers to the table.
CREATE TABLE idc.orders_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL UNIQUE,
    user_id INTEGER NOT NULL,
    username TEXT NOT NULL,
    -- new, renew, upgrade, traffic, disk, address or replace_address
    kind TEXT NOT NULL,
    product_id INTEGER REFERENCES products(id) ON DELETE SET NULL,
    -- without a foreign key: orders outlive instances
    instance_id TEXT,
    title TEXT NOT NULL,
    -- 0 if it is for no term of its own
    months INTEGER NOT NULL,
    -- after the coupon
    amount_cents INTEGER NOT NULL,
    currency TEXT NOT NULL,
    provider TEXT NOT NULL,
    provider_trade_no TEXT,
    status TEXT NOT NULL CHECK (status IN ('pending', 'paid', 'cancelled', 'refunded')),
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
    discount_cents INTEGER NOT NULL DEFAULT 0,
    -- why it was paid but not carried out
    problem TEXT NOT NULL DEFAULT '',
    refunded_at INTEGER,
    -- to the balance of the buyer, so the money is still here
    refunded_to_balance INTEGER NOT NULL DEFAULT 0,
    -- if it had a code of its own; without a foreign key, as `coupon_id`, which is the batch
    gift_card_id INTEGER
);
INSERT INTO idc.orders_new (id, order_no, user_id, username, kind, product_id, instance_id,
    title, months, amount_cents, currency, provider, provider_trade_no, status, config_json,
    checkout_url, instructions, created_at, paid_at, updated_at, coupon_id, coupon_code,
    discount_cents, problem, refunded_at, refunded_to_balance, gift_card_id)
SELECT id, order_no, user_id, username, kind, product_id, instance_id,
    title, months, amount_cents, currency, provider, provider_trade_no, status, config_json,
    checkout_url, instructions, created_at, paid_at, updated_at, coupon_id, coupon_code,
    discount_cents, problem, refunded_at, refunded_to_balance, gift_card_id
FROM idc.orders;
DROP TABLE idc.orders;
ALTER TABLE idc.orders_new RENAME TO orders;
CREATE INDEX idc.idx_orders_user ON orders(user_id, id);
CREATE INDEX idc.idx_orders_status ON orders(status, created_at);
CREATE INDEX idc.idx_orders_coupon ON orders(coupon_id, user_id) WHERE coupon_id IS NOT NULL;
CREATE INDEX idc.idx_orders_gift_card ON orders(gift_card_id) WHERE gift_card_id IS NOT NULL;
