-- Orders for a bigger product, and coupons.
ALTER TABLE idc.orders DROP CONSTRAINT orders_kind_check;
ALTER TABLE idc.orders ADD CONSTRAINT orders_kind_check CHECK (kind IN ('new', 'renew', 'upgrade'));
-- of the main schema, without a foreign key: orders outlive coupons
ALTER TABLE idc.orders ADD COLUMN coupon_id BIGINT;
ALTER TABLE idc.orders ADD COLUMN coupon_code TEXT;
ALTER TABLE idc.orders ADD COLUMN discount_cents BIGINT NOT NULL DEFAULT 0;
CREATE INDEX idx_orders_coupon ON idc.orders(coupon_id, user_id) WHERE coupon_id IS NOT NULL;
