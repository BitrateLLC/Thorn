-- Structured permissions: every resource uses the same actions
--   read（查看） / create（新增） / update（修改） / delete（删除）
-- plus a few entry or operation actions (admin:access, portal:access, machines:sync).
-- The old coarse `*:write` permissions are split, subscriptions are split per page,
-- and existing grants and policy rules are carried over.

-- 1. New permissions
INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('profile:update', '修改个人资料', 'profile', 'update', 'access', '在用户门户修改显示名称与登录密码', 1, strftime('%s', 'now')),
    ('users:create', '新增用户', 'users', 'create', 'iam', '创建用户账户', 1, strftime('%s', 'now')),
    ('users:update', '修改用户', 'users', 'update', 'iam', '编辑资料、分配权限组、启停账户与重置密码', 1, strftime('%s', 'now')),
    ('users:delete', '删除用户', 'users', 'delete', 'iam', '删除用户账户', 1, strftime('%s', 'now')),
    ('groups:create', '新增权限组', 'groups', 'create', 'iam', '创建权限组与自定义权限', 1, strftime('%s', 'now')),
    ('groups:update', '修改权限组', 'groups', 'update', 'iam', '修改权限组的授权与条件策略', 1, strftime('%s', 'now')),
    ('groups:delete', '删除权限组', 'groups', 'delete', 'iam', '删除权限组与自定义权限', 1, strftime('%s', 'now')),
    ('system:read', '查看系统设置', 'system', 'read', 'iam', '查看系统设置与客户端订阅模板', 1, strftime('%s', 'now')),
    ('system:update', '修改系统设置', 'system', 'update', 'iam', '修改系统设置与客户端订阅模板', 1, strftime('%s', 'now')),
    ('machines:create', '新增机器', 'machines', 'create', 'infrastructure', '接入新的 Rose Agent 机器', 1, strftime('%s', 'now')),
    ('machines:update', '修改机器', 'machines', 'update', 'infrastructure', '编辑机器信息、路由与轮换认证 Token', 1, strftime('%s', 'now')),
    ('machines:delete', '删除机器', 'machines', 'delete', 'infrastructure', '删除机器', 1, strftime('%s', 'now')),
    ('nodes:create', '新增节点', 'nodes', 'create', 'infrastructure', '创建代理节点', 1, strftime('%s', 'now')),
    ('nodes:update', '修改节点', 'nodes', 'update', 'infrastructure', '编辑、启停节点及调整节点用户', 1, strftime('%s', 'now')),
    ('nodes:delete', '删除节点', 'nodes', 'delete', 'infrastructure', '删除代理节点', 1, strftime('%s', 'now')),
    ('endpoints:read', '查看发布线路', 'endpoints', 'read', 'subscription', '查看发布线路与链式 Relay', 1, strftime('%s', 'now')),
    ('endpoints:create', '新增发布线路', 'endpoints', 'create', 'subscription', '创建发布线路', 1, strftime('%s', 'now')),
    ('endpoints:update', '修改发布线路', 'endpoints', 'update', 'subscription', '编辑发布线路', 1, strftime('%s', 'now')),
    ('endpoints:delete', '删除发布线路', 'endpoints', 'delete', 'subscription', '删除发布线路', 1, strftime('%s', 'now')),
    ('plans:read', '查看订阅套餐', 'plans', 'read', 'subscription', '查看订阅套餐', 1, strftime('%s', 'now')),
    ('plans:create', '新增订阅套餐', 'plans', 'create', 'subscription', '创建订阅套餐', 1, strftime('%s', 'now')),
    ('plans:update', '修改订阅套餐', 'plans', 'update', 'subscription', '编辑订阅套餐', 1, strftime('%s', 'now')),
    ('plans:delete', '删除订阅套餐', 'plans', 'delete', 'subscription', '删除订阅套餐', 1, strftime('%s', 'now')),
    ('subscriptions:create', '发放用户订阅', 'subscriptions', 'create', 'subscription', '给用户发放或续期订阅', 1, strftime('%s', 'now')),
    ('subscriptions:update', '修改用户订阅', 'subscriptions', 'update', 'subscription', '修改用户订阅、暂停与重置订阅密钥', 1, strftime('%s', 'now')),
    ('subscriptions:delete', '删除用户订阅', 'subscriptions', 'delete', 'subscription', '删除用户订阅', 1, strftime('%s', 'now')),
    ('orders:read', '查看订单', 'orders', 'read', 'subscription', '查看订单与收入统计', 1, strftime('%s', 'now')),
    ('orders:update', '处理订单', 'orders', 'update', 'subscription', '确认或取消订单', 1, strftime('%s', 'now'));

-- 2. Consistent names for the permissions that stay
UPDATE permissions SET name = '进入管理后台', category = 'access', description = '登录管理后台；没有这项时不显示后台入口（所属权限组还须是管理员组）' WHERE code = 'admin:access';
UPDATE permissions SET name = '进入用户门户', category = 'access', description = '登录用户门户；没有这项时不显示门户入口' WHERE code = 'portal:access';
UPDATE permissions SET name = '查看用户', category = 'iam', description = '查看用户账户、所属权限组与登录记录' WHERE code = 'users:read';
UPDATE permissions SET name = '查看权限组', category = 'iam', description = '查看权限组、权限目录并使用策略评估' WHERE code = 'groups:read';
UPDATE permissions SET name = '查看机器', category = 'infrastructure', description = '查看机器列表、在线状态与系统遥测' WHERE code = 'machines:read';
UPDATE permissions SET name = '下发与强制上报', category = 'infrastructure', description = '手动下发节点配置与触发强制上报' WHERE code = 'machines:sync';
UPDATE permissions SET name = '查看节点', category = 'infrastructure', description = '查看节点配置、运行状态与在线用户流量' WHERE code = 'nodes:read';
UPDATE permissions SET name = '查看下发日志', category = 'infrastructure', description = '查看下发日志、全局概览与数据库迁移状态' WHERE code = 'logs:read';
UPDATE permissions SET name = '查看用户订阅', category = 'subscription', description = '查看用户订阅与预览订阅配置' WHERE code = 'subscriptions:read';

-- 3. Carry existing grants over to the new codes (same effect)
CREATE TABLE _permission_code_map (old_code TEXT NOT NULL, new_code TEXT NOT NULL);
INSERT INTO _permission_code_map (old_code, new_code) VALUES
    ('portal:profile', 'profile:update'),
    ('users:write', 'users:create'),
    ('users:write', 'users:update'),
    ('users:write', 'users:delete'),
    ('groups:write', 'groups:create'),
    ('groups:write', 'groups:update'),
    ('groups:write', 'groups:delete'),
    ('machines:write', 'machines:create'),
    ('machines:write', 'machines:update'),
    ('machines:write', 'machines:delete'),
    ('nodes:write', 'nodes:create'),
    ('nodes:write', 'nodes:update'),
    ('nodes:write', 'nodes:delete'),
    ('subscriptions:read', 'endpoints:read'),
    ('subscriptions:read', 'plans:read'),
    ('subscriptions:read', 'orders:read'),
    ('subscriptions:read', 'system:read'),
    ('subscriptions:write', 'endpoints:create'),
    ('subscriptions:write', 'endpoints:update'),
    ('subscriptions:write', 'endpoints:delete'),
    ('subscriptions:write', 'plans:create'),
    ('subscriptions:write', 'plans:update'),
    ('subscriptions:write', 'plans:delete'),
    ('subscriptions:write', 'subscriptions:create'),
    ('subscriptions:write', 'subscriptions:update'),
    ('subscriptions:write', 'subscriptions:delete'),
    ('subscriptions:write', 'orders:update'),
    ('subscriptions:write', 'system:update');

INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT gp.group_id, m.new_code, gp.effect
FROM permission_group_permissions gp
JOIN _permission_code_map m ON m.old_code = gp.permission_code;

-- The super administrator group holds every built-in permission.
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p
WHERE g.slug = 'administrators' AND p.is_system = 1;

-- 4. Retire the coarse permissions
DELETE FROM permission_group_permissions
WHERE permission_code IN ('portal:profile', 'users:write', 'groups:write', 'machines:write', 'nodes:write', 'subscriptions:write');
DELETE FROM permissions
WHERE code IN ('portal:profile', 'users:write', 'groups:write', 'machines:write', 'nodes:write', 'subscriptions:write');
DROP TABLE _permission_code_map;

-- 5. Rewrite policy rules that named the old codes or the old subscriptions resource.
--    Codes are stored as quoted JSON strings, so a quoted replacement only hits whole values.
UPDATE permission_groups SET policies_json =
    REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(
        policies_json,
        '"portal:profile"', '"profile:update"'),
        '"portal:*"', '"portal:*","profile:*"'),
        '"users:write"', '"users:create","users:update","users:delete"'),
        '"groups:write"', '"groups:create","groups:update","groups:delete"'),
        '"machines:write"', '"machines:create","machines:update","machines:delete"'),
        '"nodes:write"', '"nodes:create","nodes:update","nodes:delete"'),
        '"subscriptions:write"', '"endpoints:create","endpoints:update","endpoints:delete","plans:create","plans:update","plans:delete","subscriptions:create","subscriptions:update","subscriptions:delete","orders:update","system:update"'),
        '"subscriptions:read"', '"endpoints:read","plans:read","subscriptions:read","orders:read","system:read"'),
        '"subscriptions:*"', '"endpoints:*","plans:*","subscriptions:*","orders:*","system:*"'),
        '"subscriptions"', '"endpoints","plans","subscriptions","orders","system"');
