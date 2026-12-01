-- PBAC (Policy-Based Access Control): permissions, permission groups, policy rules, users, and sessions.

CREATE TABLE IF NOT EXISTS permissions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    resource TEXT NOT NULL,
    action TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT 'general',
    description TEXT NOT NULL DEFAULT '',
    is_system INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS permission_groups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    is_admin INTEGER NOT NULL DEFAULT 0,
    is_system INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    policies_json TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS permission_group_permissions (
    group_id INTEGER NOT NULL REFERENCES permission_groups(id) ON DELETE CASCADE,
    permission_code TEXT NOT NULL REFERENCES permissions(code) ON DELETE CASCADE,
    effect TEXT NOT NULL DEFAULT 'allow' CHECK (effect IN ('allow', 'deny')),
    PRIMARY KEY (group_id, permission_code)
);

CREATE INDEX IF NOT EXISTS idx_pgp_group_id ON permission_group_permissions(group_id);

CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    email TEXT NOT NULL DEFAULT '',
    password_hash TEXT NOT NULL,
    group_id INTEGER NOT NULL REFERENCES permission_groups(id) ON DELETE RESTRICT,
    enabled INTEGER NOT NULL DEFAULT 1,
    remark TEXT NOT NULL DEFAULT '',
    last_login_at INTEGER,
    last_login_ip TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_users_group_id ON users(group_id);

CREATE TABLE IF NOT EXISTS user_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    scope TEXT NOT NULL DEFAULT 'portal' CHECK (scope IN ('portal', 'admin')),
    ip_addr TEXT,
    user_agent TEXT,
    expires_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_user_sessions_user_id ON user_sessions(user_id);
CREATE INDEX IF NOT EXISTS idx_user_sessions_expires_at ON user_sessions(expires_at);

-- Seed built-in atomic PBAC permissions
INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('admin:access', '后台管理登录', 'admin', 'access', 'access', '允许通过后台登录并进入管理控制台（需所属权限组具备管理员属性）', 1, strftime('%s', 'now')),
    ('portal:access', '前台门户访问', 'portal', 'access', 'access', '允许登录前台用户门户并查看个人服务概览', 1, strftime('%s', 'now')),
    ('portal:profile', '个人资料管理', 'portal', 'profile', 'access', '允许修改个人显示名称与登录密码', 1, strftime('%s', 'now')),
    ('machines:read', '查看机器与遥测', 'machines', 'read', 'infrastructure', '查看 Rose Agent 机器列表、在线状态与系统遥测数据', 1, strftime('%s', 'now')),
    ('machines:write', '管理机器配置', 'machines', 'write', 'infrastructure', '创建、编辑、删除机器及轮换认证 Token、配置路由', 1, strftime('%s', 'now')),
    ('machines:sync', '下发与强制上报', 'machines', 'sync', 'infrastructure', '手动触发 sync_nodes 下发与 force_report 上报', 1, strftime('%s', 'now')),
    ('nodes:read', '查看代理节点', 'nodes', 'read', 'infrastructure', '查看节点配置、运行状态与在线用户流量', 1, strftime('%s', 'now')),
    ('nodes:write', '管理代理节点', 'nodes', 'write', 'infrastructure', '创建、编辑、启停、删除代理节点及调整用户配置', 1, strftime('%s', 'now')),
    ('logs:read', '查看同步日志', 'logs', 'read', 'infrastructure', '查看全局概览、下发日志与数据库迁移状态', 1, strftime('%s', 'now')),
    ('users:read', '查看用户列表', 'users', 'read', 'iam', '查看系统用户账户、所属权限组与登录记录', 1, strftime('%s', 'now')),
    ('users:write', '管理用户账户', 'users', 'write', 'iam', '创建、编辑、分配权限组、启停、重置密码及删除用户', 1, strftime('%s', 'now')),
    ('groups:read', '查看权限组与策略', 'groups', 'read', 'iam', '查看权限组、原子权限目录及执行 PBAC 策略模拟评估', 1, strftime('%s', 'now')),
    ('groups:write', '管理权限组与策略', 'groups', 'write', 'iam', '创建、编辑、删除权限组、自定义权限及配置 PBAC 策略规则', 1, strftime('%s', 'now'));

-- Seed built-in permission groups
INSERT OR IGNORE INTO permission_groups (slug, name, description, is_admin, is_system, enabled, policies_json, created_at, updated_at) VALUES
    (
        'administrators',
        '超级管理员组',
        '拥有前后台全部控制权限与 PBAC 全局通配策略',
        1,
        1,
        1,
        '[{"effect":"allow","actions":["*"],"resources":["*"]}]',
        strftime('%s', 'now'),
        strftime('%s', 'now')
    ),
    (
        'operators',
        '运维管理员组',
        '可登录后台管理机器与节点，对用户与权限组仅只读',
        1,
        1,
        1,
        '[]',
        strftime('%s', 'now'),
        strftime('%s', 'now')
    ),
    (
        'members',
        '普通用户组',
        '仅可访问前台门户，显式拒绝后台登录与管理接口',
        0,
        1,
        1,
        '[{"effect":"deny","actions":["admin:*"],"resources":["*"]}]',
        strftime('%s', 'now'),
        strftime('%s', 'now')
    );

-- Bind built-in permissions to administrators (all permissions)
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p
WHERE g.slug = 'administrators';

-- Bind built-in permissions to operators
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p
WHERE g.slug = 'operators'
  AND p.code IN (
      'admin:access',
      'portal:access',
      'portal:profile',
      'machines:read',
      'machines:write',
      'machines:sync',
      'nodes:read',
      'nodes:write',
      'logs:read',
      'users:read',
      'groups:read'
  );

-- Bind built-in permissions to members (portal only, explicit deny admin:access)
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p
WHERE g.slug = 'members'
  AND p.code IN ('portal:access', 'portal:profile');

INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, 'admin:access', 'deny'
FROM permission_groups g
WHERE g.slug = 'members';
