-- Limits, backups, rescue systems, containers, firewalls, shared addresses, traffic packs,
-- refunds, and what the panel has to remember to tell people in time.
ALTER TABLE idc.clusters ADD COLUMN disk_percent INTEGER NOT NULL DEFAULT 100;
-- what the agent can do beyond its first release
ALTER TABLE idc.clusters ADD COLUMN features_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE idc.clusters ADD COLUMN backup_storage TEXT;
ALTER TABLE idc.clusters ADD COLUMN rescue_iso TEXT;

-- Machines behind one public address: each gets a block of its ports.
ALTER TABLE idc.ip_pools ADD COLUMN nat_ip TEXT;
ALTER TABLE idc.ip_pools ADD COLUMN nat_first_port INTEGER;
ALTER TABLE idc.ip_pools ADD COLUMN nat_ports INTEGER;

ALTER TABLE idc.ips ADD COLUMN extra INTEGER NOT NULL DEFAULT 0;
-- rests a while before somebody else gets it
ALTER TABLE idc.ips ADD COLUMN released_at INTEGER;
ALTER TABLE idc.ips ADD COLUMN rdns TEXT;
ALTER TABLE idc.ips ADD COLUMN nat_port INTEGER;

-- For a container, `template` is the id of a file.
ALTER TABLE idc.images ADD COLUMN container INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.images ADD COLUMN windows INTEGER NOT NULL DEFAULT 0;

ALTER TABLE idc.products ADD COLUMN container INTEGER NOT NULL DEFAULT 0;
-- share of its cores a machine may use for long, in percent
ALTER TABLE idc.products ADD COLUMN cpu_percent INTEGER;
ALTER TABLE idc.products ADD COLUMN disk_iops INTEGER;
ALTER TABLE idc.products ADD COLUMN disk_mbps INTEGER;
ALTER TABLE idc.products ADD COLUMN backup_limit INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.products ADD COLUMN packs_json TEXT NOT NULL DEFAULT '[]';

ALTER TABLE idc.instances ADD COLUMN container INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN windows INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN cpu_percent INTEGER;
ALTER TABLE idc.instances ADD COLUMN disk_iops INTEGER;
ALTER TABLE idc.instances ADD COLUMN disk_mbps INTEGER;
ALTER TABLE idc.instances ADD COLUMN backup_limit INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN backups_json TEXT NOT NULL DEFAULT '[]';
-- 0: only when asked
ALTER TABLE idc.instances ADD COLUMN backup_days INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN backup_at INTEGER;
-- where its disk is, as far as that is known
ALTER TABLE idc.instances ADD COLUMN storage TEXT;
ALTER TABLE idc.instances ADD COLUMN firewall_json TEXT NOT NULL DEFAULT '{}';
ALTER TABLE idc.instances ADD COLUMN allow_smtp INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN rescue INTEGER NOT NULL DEFAULT 0;
-- bought on top for this month
ALTER TABLE idc.instances ADD COLUMN bonus_gb INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN auto_renew INTEGER NOT NULL DEFAULT 0;
-- end date for which the owner was told that this did not work
ALTER TABLE idc.instances ADD COLUMN renew_failed_for INTEGER;
-- since when Proxmox VE does not list it any more
ALTER TABLE idc.instances ADD COLUMN missing_since INTEGER;
-- when the owner was told that it is about to be deleted
ALTER TABLE idc.instances ADD COLUMN warned_at INTEGER;
UPDATE idc.instances SET storage =
    (SELECT p.storage FROM idc.products p WHERE p.id = idc.instances.product_id);

-- SQLite cannot change a check, so the table is built anew; nothing refers to it.
CREATE TABLE idc.orders_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL UNIQUE,
    user_id INTEGER NOT NULL,
    username TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('new', 'renew', 'upgrade', 'traffic')),
    product_id INTEGER REFERENCES products(id) ON DELETE SET NULL,
    -- without a foreign key: orders outlive instances
    instance_id TEXT,
    title TEXT NOT NULL,
    -- 0 for an upgrade or traffic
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
    refunded_to_balance INTEGER NOT NULL DEFAULT 0
);
INSERT INTO idc.orders_new (id, order_no, user_id, username, kind, product_id, instance_id,
    title, months, amount_cents, currency, provider, provider_trade_no, status, config_json,
    checkout_url, instructions, created_at, paid_at, updated_at, coupon_id, coupon_code,
    discount_cents)
SELECT id, order_no, user_id, username, kind, product_id, instance_id,
    title, months, amount_cents, currency, provider, provider_trade_no, status, config_json,
    checkout_url, instructions, created_at, paid_at, updated_at, coupon_id, coupon_code,
    discount_cents
FROM idc.orders;
DROP TABLE idc.orders;
ALTER TABLE idc.orders_new RENAME TO orders;
CREATE INDEX idc.idx_orders_user ON orders(user_id, id);
CREATE INDEX idc.idx_orders_status ON orders(status, created_at);
CREATE INDEX idc.idx_orders_coupon ON orders(coupon_id, user_id) WHERE coupon_id IS NOT NULL;
