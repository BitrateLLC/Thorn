-- Entering the admin console or the user portal is the same thing as viewing it,
-- so `admin:access` / `portal:access` become `admin:read` / `portal:read` and show
-- in the "查看" column. Grants and policy rules are carried over with the same effect.

-- 1. New permissions
INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('admin:read', '进入管理后台', 'admin', 'read', 'access', '登录并查看管理后台；没有这项时不显示后台入口，也不能登录后台', 1, strftime('%s', 'now')),
    ('portal:read', '进入用户门户', 'portal', 'read', 'access', '登录并查看用户门户；没有这项时不显示门户入口，也不能登录门户', 1, strftime('%s', 'now'));

-- 2. Carry grants over
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT group_id, 'admin:read', effect FROM permission_group_permissions WHERE permission_code = 'admin:access';
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT group_id, 'portal:read', effect FROM permission_group_permissions WHERE permission_code = 'portal:access';

-- 3. Retire the old codes
DELETE FROM permission_group_permissions WHERE permission_code IN ('admin:access', 'portal:access');
DELETE FROM permissions WHERE code IN ('admin:access', 'portal:access');

-- 4. Rewrite policy rules. Codes are stored as quoted JSON strings, so a quoted
--    replacement only hits whole values.
UPDATE permission_groups SET policies_json =
    REPLACE(REPLACE(policies_json, '"admin:access"', '"admin:read"'), '"portal:access"', '"portal:read"');
