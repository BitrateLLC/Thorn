-- How a coupon treats orders of several months.
-- An 'amount' coupon takes its value off every month instead of once per order.
ALTER TABLE coupons ADD COLUMN per_month INTEGER NOT NULL DEFAULT 0;
-- Only the first this many months are discounted; NULL means all of them.
ALTER TABLE coupons ADD COLUMN max_months INTEGER;
