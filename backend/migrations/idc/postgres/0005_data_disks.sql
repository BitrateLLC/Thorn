-- Disks a customer adds to a machine and pays for by the month.

-- Size of a step, its price a month, and the most there may be; 'null' if none are on sale.
ALTER TABLE idc.products ADD COLUMN disks_json TEXT NOT NULL DEFAULT 'null';
ALTER TABLE idc.instances ADD COLUMN disks_json TEXT NOT NULL DEFAULT '[]';

ALTER TABLE idc.orders DROP CONSTRAINT orders_kind_check;
ALTER TABLE idc.orders ADD CONSTRAINT orders_kind_check CHECK (kind IN ('new', 'renew', 'upgrade', 'traffic', 'disk'));
