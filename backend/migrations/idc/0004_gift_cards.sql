-- The gift card an order used, if it had a code of its own. Without a foreign key, as
-- `coupon_id`, which is the batch.
ALTER TABLE idc.orders ADD COLUMN gift_card_id INTEGER;
CREATE INDEX idc.idx_orders_gift_card ON orders(gift_card_id) WHERE gift_card_id IS NOT NULL;
