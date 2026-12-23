-- Frequently asked questions on the home page (问题管理) and announcements (公告管理).
-- Texts ending in _en are for the English interface; empty falls back to the others.

CREATE TABLE IF NOT EXISTS faqs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    question TEXT NOT NULL,
    answer TEXT NOT NULL,
    question_en TEXT NOT NULL DEFAULT '',
    answer_en TEXT NOT NULL DEFAULT '',
    sort_order INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS announcements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    title_en TEXT NOT NULL DEFAULT '',
    body_en TEXT NOT NULL DEFAULT '',
    -- 'all': everyone, home page included; 'users': signed-in portal users
    audience TEXT NOT NULL DEFAULT 'all' CHECK (audience IN ('all', 'users')),
    -- how it reaches people who have not read it; every one is in the list as well
    display TEXT NOT NULL DEFAULT 'popup' CHECK (display IN ('popup', 'banner', 'list')),
    enabled INTEGER NOT NULL DEFAULT 1,
    -- last time it went from off to on; browsers remember what they read by it
    published_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

-- The questions the home page had until now.
INSERT INTO faqs (question, answer, question_en, answer_en, sort_order, enabled, created_at, updated_at) VALUES
    ('订阅链接可以多人共用吗？',
     '不建议。订阅链接绑定账号与流量配额，多人共用会触发设备数限制并可能导致链接被停用。',
     'Can several people share one subscription link?',
     'We advise against it. The link is tied to your account and traffic quota, so sharing can hit the device limit and get the link disabled.',
     1, 1, CAST(strftime('%s', 'now') AS INTEGER), CAST(strftime('%s', 'now') AS INTEGER)),
    ('支持哪些客户端？',
     'Clash Meta / Mihomo、sing-box、Surge、Shadowrocket 等主流客户端均可直接导入；同一链接会根据客户端 UA 自动返回对应格式。',
     'Which clients are supported?',
     'Clash Meta / Mihomo, sing-box, Surge, Shadowrocket and other common clients can import it directly. The same link returns the right format for each client.',
     2, 1, CAST(strftime('%s', 'now') AS INTEGER), CAST(strftime('%s', 'now') AS INTEGER)),
    ('流量用完了怎么办？',
     '可以在用户中心升级或续费套餐，开通后配额立即恢复，订阅链接保持不变。',
     'What if I run out of traffic?',
     'Upgrade or renew in the user center. Your quota is restored at once and the link stays the same.',
     3, 1, CAST(strftime('%s', 'now') AS INTEGER), CAST(strftime('%s', 'now') AS INTEGER)),
    ('链接泄露了怎么处理？',
     '在用户中心点「重置链接」立即作废旧链接；若担心节点密钥泄露，可选择「重置链接与密钥」一并更换。',
     'What if my link leaks?',
     'Reset the link in the user center and the old one stops working at once. If node keys may have leaked too, reset the link and keys together.',
     4, 1, CAST(strftime('%s', 'now') AS INTEGER), CAST(strftime('%s', 'now') AS INTEGER));

INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('faqs:read', '查看问题', 'faqs', 'read', 'system', '查看首页常见问题', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('faqs:create', '新增问题', 'faqs', 'create', 'system', '新增首页常见问题', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('faqs:update', '修改问题', 'faqs', 'update', 'system', '修改、启停首页常见问题与调整顺序', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('faqs:delete', '删除问题', 'faqs', 'delete', 'system', '删除首页常见问题', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('announcements:read', '查看公告', 'announcements', 'read', 'system', '查看全部公告', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('announcements:create', '新增公告', 'announcements', 'create', 'system', '新增公告', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('announcements:update', '修改公告', 'announcements', 'update', 'system', '修改、发布或下线公告', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('announcements:delete', '删除公告', 'announcements', 'delete', 'system', '删除公告', 1, CAST(strftime('%s', 'now') AS INTEGER));

-- The super administrator group holds every built-in permission.
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p ON p.resource IN ('faqs', 'announcements')
WHERE g.slug = 'administrators' AND p.is_system = 1;
