-- Virtual machines for customers. Everything here lives in the `idc` schema; on SQLite that
-- is a file of its own, so users of the main schema are named by id and name without a
-- foreign key.

-- One Proxmox VE cluster (or single host) with the agent that looks after it.
CREATE TABLE idc.clusters (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    agent_id TEXT NOT NULL UNIQUE,
    token TEXT NOT NULL,
    name TEXT NOT NULL,
    region TEXT NOT NULL DEFAULT '',
    -- ids are handed out upwards and never twice
    next_vmid INTEGER NOT NULL,
    -- how much of a node's memory may be promised to instances, in percent
    memory_percent INTEGER NOT NULL DEFAULT 100,
    agent_version TEXT,
    pve_version TEXT,
    firewall_enabled INTEGER,
    -- what the agent last said the cluster has and how busy it is
    inventory_json TEXT NOT NULL DEFAULT '{}',
    usage_json TEXT NOT NULL DEFAULT '{}',
    last_seen_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE idc.ip_pools (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    cluster_id INTEGER NOT NULL REFERENCES clusters(id),
    name TEXT NOT NULL,
    family INTEGER NOT NULL CHECK (family IN (4, 6)),
    bridge TEXT NOT NULL,
    vlan INTEGER,
    prefix INTEGER NOT NULL,
    gateway TEXT,
    nameservers_json TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE idc.images (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    -- name of the template on Proxmox VE
    template TEXT NOT NULL,
    -- who the owner logs in as
    login TEXT NOT NULL DEFAULT 'root',
    min_disk_gb INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE idc.products (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    cluster_id INTEGER NOT NULL REFERENCES clusters(id),
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    -- empty: any node
    nodes_json TEXT NOT NULL DEFAULT '[]',
    storage TEXT,
    ipv4_pool_id INTEGER REFERENCES ip_pools(id),
    ipv6_pool_id INTEGER REFERENCES ip_pools(id),
    cores INTEGER NOT NULL,
    memory_mb INTEGER NOT NULL,
    disk_gb INTEGER NOT NULL,
    rate_mbps INTEGER,
    -- a month, both directions together
    traffic_gb INTEGER,
    snapshot_limit INTEGER NOT NULL DEFAULT 0,
    -- of one month
    price_cents INTEGER NOT NULL,
    currency TEXT NOT NULL DEFAULT 'CNY',
    billing_json TEXT NOT NULL,
    -- most instances at a time
    stock INTEGER,
    enabled INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE idc.instances (
    id TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL,
    username TEXT NOT NULL,
    cluster_id INTEGER NOT NULL REFERENCES clusters(id),
    product_id INTEGER NOT NULL REFERENCES products(id),
    image_id INTEGER REFERENCES images(id) ON DELETE SET NULL,
    image_name TEXT NOT NULL,
    name TEXT NOT NULL,
    -- waiting: paid for, no machine yet
    status TEXT NOT NULL CHECK (status IN ('waiting', 'creating', 'active', 'failed', 'deleting')),
    -- why it waits or what went wrong, for administrators
    note TEXT NOT NULL DEFAULT '',
    vmid INTEGER,
    node TEXT,
    cores INTEGER NOT NULL,
    memory_mb INTEGER NOT NULL,
    disk_gb INTEGER NOT NULL,
    rate_mbps INTEGER,
    traffic_gb INTEGER,
    snapshot_limit INTEGER NOT NULL,
    price_cents INTEGER NOT NULL,
    currency TEXT NOT NULL,
    billing_json TEXT NOT NULL,
    expires_at INTEGER,
    -- end date the owner was last reminded of
    reminded_for INTEGER,
    -- stopped by an administrator, whatever is paid
    held INTEGER NOT NULL DEFAULT 0,
    login TEXT NOT NULL,
    password TEXT,
    ssh_keys_json TEXT NOT NULL DEFAULT '[]',
    -- size and network the machine was last given; differs from the columns until a job ran
    applied_json TEXT,
    -- automatic work on it failed and rests until then
    retry_at INTEGER,
    -- as the agent last saw it
    running INTEGER NOT NULL DEFAULT 0,
    suspended INTEGER NOT NULL DEFAULT 0,
    reboot_required INTEGER NOT NULL DEFAULT 0,
    mac TEXT,
    cpu REAL,
    memory_used INTEGER,
    uptime_secs INTEGER,
    seen_at INTEGER,
    snapshots_json TEXT NOT NULL DEFAULT '[]',
    traffic_used INTEGER NOT NULL DEFAULT 0,
    traffic_reset_at INTEGER,
    -- the agent's counters when traffic_used was last brought up to date
    rx_seen INTEGER NOT NULL DEFAULT 0,
    tx_seen INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (cluster_id, vmid)
);
CREATE INDEX idc.idx_instances_user ON instances(user_id);

CREATE TABLE idc.ips (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pool_id INTEGER NOT NULL REFERENCES ip_pools(id) ON DELETE CASCADE,
    address TEXT NOT NULL,
    instance_id TEXT REFERENCES instances(id) ON DELETE SET NULL,
    UNIQUE (pool_id, address)
);
CREATE INDEX idc.idx_ips_instance ON ips(instance_id);

-- Work for the agents.
CREATE TABLE idc.jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- the id the agent knows it by
    uid TEXT NOT NULL UNIQUE,
    cluster_id INTEGER NOT NULL REFERENCES clusters(id),
    instance_id TEXT NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    -- may hold a password, so it goes as soon as the job is over
    action_json TEXT,
    state TEXT NOT NULL CHECK (state IN ('open', 'succeeded', 'failed')),
    step TEXT NOT NULL DEFAULT '',
    error TEXT NOT NULL DEFAULT '',
    -- user name; empty when the panel did it by itself
    actor TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    finished_at INTEGER
);
CREATE UNIQUE INDEX idc.idx_jobs_one_open ON jobs(instance_id) WHERE state = 'open';
CREATE INDEX idc.idx_jobs_instance ON jobs(instance_id, id);

CREATE TABLE idc.orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL UNIQUE,
    user_id INTEGER NOT NULL,
    username TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('new', 'renew')),
    product_id INTEGER REFERENCES products(id) ON DELETE SET NULL,
    -- without a foreign key: orders outlive instances
    instance_id TEXT,
    title TEXT NOT NULL,
    months INTEGER NOT NULL,
    amount_cents INTEGER NOT NULL,
    currency TEXT NOT NULL,
    provider TEXT NOT NULL,
    provider_trade_no TEXT,
    status TEXT NOT NULL CHECK (status IN ('pending', 'paid', 'cancelled')),
    -- what the buyer chose for a new instance
    config_json TEXT NOT NULL DEFAULT '{}',
    checkout_url TEXT,
    instructions TEXT,
    created_at INTEGER NOT NULL,
    paid_at INTEGER,
    updated_at INTEGER NOT NULL
);
CREATE INDEX idc.idx_orders_user ON orders(user_id, id);
CREATE INDEX idc.idx_orders_status ON orders(status, created_at);
