-- Every admin sidebar page now has its own view permission, and the permission
-- categories follow the sidebar menus. A page's `:read` permission decides whether
-- the page shows in the sidebar; a top-level menu shows when any page under it does.
--
-- The dashboard stops borrowing data permissions: `dashboard:read` shows the
-- aggregate statistics (user counts, traffic), `dashboard:revenue` adds revenue.
-- So support staff can see the dashboard without seeing customer records.

-- 1. New permissions
INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('dashboard:read', '查看仪表盘', 'dashboard', 'read', 'dashboard', '进入仪表盘，查看用户数、活跃订阅与流量等汇总统计（不含客户明细）', 1, strftime('%s', 'now')),
    ('dashboard:revenue', '查看营收统计', 'dashboard', 'revenue', 'dashboard', '在仪表盘查看营收、订单数与客单价', 1, strftime('%s', 'now')),
    ('gateway:read', '查看 AI 管理', 'gateway', 'read', 'gateway', '在侧边栏显示并进入 AI 管理', 1, strftime('%s', 'now')),
    ('idc:read', '查看 IDC 管理', 'idc', 'read', 'idc', '在侧边栏显示并进入 IDC 管理', 1, strftime('%s', 'now'));

-- 2. Categories follow the sidebar menus
UPDATE permissions SET category = 'system' WHERE category = 'iam' AND is_system = 1;
UPDATE permissions SET category = 'nodes' WHERE category = 'infrastructure' AND is_system = 1;
UPDATE permissions SET category = 'subscriptions' WHERE category = 'subscription' AND is_system = 1;
UPDATE permissions SET description = '查看订单列表与订单明细' WHERE code = 'orders:read';

-- 3. Keep what each group could see before.
-- The dashboard used to open for anyone with orders, users or machines view; revenue came with orders.
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT DISTINCT group_id, 'dashboard:read', 'allow'
FROM permission_group_permissions
WHERE effect = 'allow' AND permission_code IN ('orders:read', 'users:read', 'machines:read');

INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT DISTINCT group_id, 'dashboard:revenue', 'allow'
FROM permission_group_permissions
WHERE effect = 'allow' AND permission_code = 'orders:read';

-- AI and IDC management used to show to every admin.
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT DISTINCT gp.group_id, p.code, 'allow'
FROM permission_group_permissions gp
JOIN permissions p ON p.code IN ('gateway:read', 'idc:read')
WHERE gp.effect = 'allow' AND gp.permission_code = 'admin:access';

-- The super administrator group holds every built-in permission.
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p
WHERE g.slug = 'administrators' AND p.is_system = 1;
