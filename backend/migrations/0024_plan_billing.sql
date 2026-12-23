-- How a plan is sold (by the month, with discounts for longer terms, or once for a fixed
-- term) and when its traffic starts over. '{}' keeps the old behaviour: sold once, no reset.
ALTER TABLE sub_plans ADD COLUMN billing_json TEXT NOT NULL DEFAULT '{}';

-- The reset rule is copied from the plan at purchase, like the traffic limit.
ALTER TABLE user_subscriptions ADD COLUMN reset_kind TEXT NOT NULL DEFAULT 'none';
ALTER TABLE user_subscriptions ADD COLUMN reset_value INTEGER NOT NULL DEFAULT 0;
ALTER TABLE user_subscriptions ADD COLUMN next_reset_at INTEGER;

-- Months bought; 0 for a plan sold for a fixed term.
ALTER TABLE sub_orders ADD COLUMN months INTEGER NOT NULL DEFAULT 0;
