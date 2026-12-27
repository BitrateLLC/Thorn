-- Speed and device limits of a subscription used to be copied from the plan when it was
-- bought. They now hold only what an administrator set for this user: NULL follows the
-- plan, 0 means no limit. There was no way to set one until now, so every value is a copy.
UPDATE user_subscriptions SET speed_limit_bps = NULL, device_limit = NULL;
