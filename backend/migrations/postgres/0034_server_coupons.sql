-- What a coupon is for: subscription plans, or virtual machines.
ALTER TABLE coupons ADD COLUMN scope TEXT NOT NULL DEFAULT 'plans' CHECK (scope IN ('plans', 'servers'));
-- JSON array of the product ids of virtual machines; empty means every product.
ALTER TABLE coupons ADD COLUMN product_ids_json TEXT NOT NULL DEFAULT '[]';
