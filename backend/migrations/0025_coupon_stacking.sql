-- Whether a coupon may be combined with a plan's discount for longer terms.
ALTER TABLE coupons ADD COLUMN stackable INTEGER NOT NULL DEFAULT 0;
