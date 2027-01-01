-- Machines paid by the hour: what was given back already, and traffic that outlives them.

-- When the balance was last charged for it, by the hour.
ALTER TABLE idc.instances ADD COLUMN charged_at INTEGER;
-- The time until then was paid by an order that was refunded: deleting it gives nothing back
-- for that.
ALTER TABLE idc.instances ADD COLUMN free_until INTEGER;
-- Its traffic starts over on the monthly anniversaries of this, if not of its creation.
ALTER TABLE idc.instances ADD COLUMN traffic_anchor INTEGER;

-- What machines by the hour had used when they were deleted. The next one of the same product
-- goes on from there, or deleting one would be a way to new traffic.
CREATE TABLE idc.traffic_meters (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    used INTEGER NOT NULL,
    bonus_gb INTEGER NOT NULL,
    anchor INTEGER NOT NULL,
    -- worth nothing from then on
    reset_at INTEGER NOT NULL
);
CREATE INDEX idc.idx_traffic_meters_user ON traffic_meters(user_id, product_id);

-- Charging goes on only as long as the owner wants it, which one who was given a machine has
-- yet to say.
UPDATE idc.instances SET auto_renew = 1 WHERE hourly_cents IS NOT NULL;
