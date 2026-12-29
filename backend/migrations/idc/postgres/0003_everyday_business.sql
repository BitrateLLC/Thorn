-- Limits, backups, rescue systems, containers, firewalls, shared addresses, traffic packs,
-- refunds, and what the panel has to remember to tell people in time.
ALTER TABLE idc.clusters ADD COLUMN disk_percent BIGINT NOT NULL DEFAULT 100;
-- what the agent can do beyond its first release
ALTER TABLE idc.clusters ADD COLUMN features_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE idc.clusters ADD COLUMN backup_storage TEXT;
ALTER TABLE idc.clusters ADD COLUMN rescue_iso TEXT;

-- Machines behind one public address: each gets a block of its ports.
ALTER TABLE idc.ip_pools ADD COLUMN nat_ip TEXT;
ALTER TABLE idc.ip_pools ADD COLUMN nat_first_port BIGINT;
ALTER TABLE idc.ip_pools ADD COLUMN nat_ports BIGINT;

ALTER TABLE idc.ips ADD COLUMN extra BIGINT NOT NULL DEFAULT 0;
-- rests a while before somebody else gets it
ALTER TABLE idc.ips ADD COLUMN released_at BIGINT;
ALTER TABLE idc.ips ADD COLUMN rdns TEXT;
ALTER TABLE idc.ips ADD COLUMN nat_port BIGINT;

-- For a container, `template` is the id of a file.
ALTER TABLE idc.images ADD COLUMN container BIGINT NOT NULL DEFAULT 0;
ALTER TABLE idc.images ADD COLUMN windows BIGINT NOT NULL DEFAULT 0;

ALTER TABLE idc.products ADD COLUMN container BIGINT NOT NULL DEFAULT 0;
-- share of its cores a machine may use for long, in percent
ALTER TABLE idc.products ADD COLUMN cpu_percent BIGINT;
ALTER TABLE idc.products ADD COLUMN disk_iops BIGINT;
ALTER TABLE idc.products ADD COLUMN disk_mbps BIGINT;
ALTER TABLE idc.products ADD COLUMN backup_limit BIGINT NOT NULL DEFAULT 0;
ALTER TABLE idc.products ADD COLUMN packs_json TEXT NOT NULL DEFAULT '[]';

ALTER TABLE idc.instances ADD COLUMN container BIGINT NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN windows BIGINT NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN cpu_percent BIGINT;
ALTER TABLE idc.instances ADD COLUMN disk_iops BIGINT;
ALTER TABLE idc.instances ADD COLUMN disk_mbps BIGINT;
ALTER TABLE idc.instances ADD COLUMN backup_limit BIGINT NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN backups_json TEXT NOT NULL DEFAULT '[]';
-- 0: only when asked
ALTER TABLE idc.instances ADD COLUMN backup_days BIGINT NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN backup_at BIGINT;
-- where its disk is, as far as that is known
ALTER TABLE idc.instances ADD COLUMN storage TEXT;
ALTER TABLE idc.instances ADD COLUMN firewall_json TEXT NOT NULL DEFAULT '{}';
ALTER TABLE idc.instances ADD COLUMN allow_smtp BIGINT NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN rescue BIGINT NOT NULL DEFAULT 0;
-- bought on top for this month
ALTER TABLE idc.instances ADD COLUMN bonus_gb BIGINT NOT NULL DEFAULT 0;
ALTER TABLE idc.instances ADD COLUMN auto_renew BIGINT NOT NULL DEFAULT 0;
-- end date for which the owner was told that this did not work
ALTER TABLE idc.instances ADD COLUMN renew_failed_for BIGINT;
-- since when Proxmox VE does not list it any more
ALTER TABLE idc.instances ADD COLUMN missing_since BIGINT;
-- when the owner was told that it is about to be deleted
ALTER TABLE idc.instances ADD COLUMN warned_at BIGINT;
UPDATE idc.instances SET storage =
    (SELECT p.storage FROM idc.products p WHERE p.id = idc.instances.product_id);

ALTER TABLE idc.orders DROP CONSTRAINT orders_kind_check;
ALTER TABLE idc.orders ADD CONSTRAINT orders_kind_check CHECK (kind IN ('new', 'renew', 'upgrade', 'traffic'));
ALTER TABLE idc.orders DROP CONSTRAINT orders_status_check;
ALTER TABLE idc.orders ADD CONSTRAINT orders_status_check CHECK (status IN ('pending', 'paid', 'cancelled', 'refunded'));
-- why it was paid but not carried out
ALTER TABLE idc.orders ADD COLUMN problem TEXT NOT NULL DEFAULT '';
ALTER TABLE idc.orders ADD COLUMN refunded_at BIGINT;
-- to the balance of the buyer, so the money is still here
ALTER TABLE idc.orders ADD COLUMN refunded_to_balance BIGINT NOT NULL DEFAULT 0;
