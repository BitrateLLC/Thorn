-- Only the super administrator group stays built-in (protected from deletion).
-- The other seeded groups become ordinary groups that admins may delete.
UPDATE permission_groups SET is_system = 0 WHERE slug <> 'administrators';
UPDATE permission_groups SET is_system = 1 WHERE slug = 'administrators';
