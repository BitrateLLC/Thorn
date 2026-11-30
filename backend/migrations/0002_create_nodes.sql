CREATE TABLE IF NOT EXISTS nodes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    machine_id TEXT NOT NULL REFERENCES machines(machine_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    tag TEXT NOT NULL,
    protocol TEXT NOT NULL,
    listen TEXT NOT NULL DEFAULT '0.0.0.0',
    port INTEGER NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    config_json TEXT NOT NULL DEFAULT '{}',
    users_json TEXT NOT NULL DEFAULT '[]',
    runtime_status TEXT NOT NULL DEFAULT 'pending',
    runtime_error TEXT,
    active_conns INTEGER NOT NULL DEFAULT 0,
    total_conns INTEGER NOT NULL DEFAULT 0,
    total_up INTEGER NOT NULL DEFAULT 0,
    total_down INTEGER NOT NULL DEFAULT 0,
    online_users_json TEXT NOT NULL DEFAULT '[]',
    last_report_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(machine_id, tag)
);

CREATE INDEX IF NOT EXISTS idx_nodes_machine_id ON nodes(machine_id);
CREATE INDEX IF NOT EXISTS idx_nodes_enabled ON nodes(machine_id, enabled);
