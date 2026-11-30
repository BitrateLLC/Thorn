CREATE TABLE IF NOT EXISTS machines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    machine_id TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    token TEXT NOT NULL,
    remark TEXT NOT NULL DEFAULT '',
    desired_revision INTEGER NOT NULL DEFAULT 0,
    applied_revision INTEGER NOT NULL DEFAULT 0,
    routing_json TEXT,
    agent_version TEXT,
    os TEXT,
    arch TEXT,
    supported_protocols_json TEXT NOT NULL DEFAULT '[]',
    supported_transports_json TEXT NOT NULL DEFAULT '[]',
    uptime_secs INTEGER,
    load_1m REAL,
    mem_total_kb INTEGER,
    mem_avail_kb INTEGER,
    remote_addr TEXT,
    last_seen_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_machines_machine_id ON machines(machine_id);
