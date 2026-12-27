-- Mail management (邮件管理): templates, mails to many users, and a log of everything sent.

-- One with a code replaces the built-in text of that system mail; the others are the
-- administrators' own.
CREATE TABLE IF NOT EXISTS mail_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT UNIQUE,
    name TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    format TEXT NOT NULL DEFAULT 'text' CHECK (format IN ('text', 'html')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS mail_campaigns (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    format TEXT NOT NULL DEFAULT 'text' CHECK (format IN ('text', 'html')),
    audience_json TEXT NOT NULL,
    per_minute INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'sending', 'paused', 'done')),
    -- address of the panel in the unsubscribe links
    link_base TEXT NOT NULL DEFAULT '',
    -- failures in a row; too many pause it
    fail_streak INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    started_at INTEGER,
    finished_at INTEGER
);

-- Every mail, and those of a campaign still to go out ('queued').
CREATE TABLE IF NOT EXISTS mail_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    campaign_id INTEGER REFERENCES mail_campaigns(id) ON DELETE SET NULL,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    recipient TEXT NOT NULL,
    subject TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('queued', 'sending', 'sent', 'failed', 'skipped')),
    error TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_mail_log_campaign ON mail_log (campaign_id, status);
CREATE INDEX IF NOT EXISTS idx_mail_log_created ON mail_log (created_at);
CREATE INDEX IF NOT EXISTS idx_mail_log_user ON mail_log (user_id);

-- Unsubscribe links, and who used theirs.
CREATE TABLE IF NOT EXISTS mail_subscribers (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    token TEXT NOT NULL UNIQUE,
    opted_out_at INTEGER
);

INSERT OR IGNORE INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('mail:read', '查看邮件', 'mail', 'read', 'system', '查看群发邮件、模板与发送日志', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('mail:create', '新增邮件', 'mail', 'create', 'system', '新增群发邮件与模板', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('mail:update', '修改邮件', 'mail', 'update', 'system', '修改、发送与暂停群发邮件，修改模板', 1, CAST(strftime('%s', 'now') AS INTEGER)),
    ('mail:delete', '删除邮件', 'mail', 'delete', 'system', '删除群发邮件与模板', 1, CAST(strftime('%s', 'now') AS INTEGER));

INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p ON p.resource = 'mail'
WHERE g.slug = 'administrators' AND p.is_system = 1;
