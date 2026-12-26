-- The group people who sign themselves up join; at most one group has this set.
ALTER TABLE permission_groups ADD COLUMN register_default INTEGER NOT NULL DEFAULT 0;
-- Until now that was the built-in members group, or the oldest other one without it.
UPDATE permission_groups SET register_default = 1
WHERE id = (
    SELECT id FROM permission_groups
    WHERE is_admin = 0 AND enabled = 1
    ORDER BY CASE WHEN slug = 'members' THEN 0 ELSE 1 END, id
    LIMIT 1
);
