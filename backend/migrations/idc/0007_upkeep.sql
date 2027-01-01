-- Comparing machines with what they should be, how full their disks are, starting them on other
-- nodes, how far jobs are, and work for a cluster that belongs to no instance.

-- What is different in Proxmox VE; a list, empty if nothing.
ALTER TABLE idc.instances ADD COLUMN drift_json TEXT NOT NULL DEFAULT '[]';
-- When the agent last compared it, and when it is to do so again.
ALTER TABLE idc.instances ADD COLUMN checked_at INTEGER;
ALTER TABLE idc.instances ADD COLUMN check_at INTEGER;
-- What its system says about its disks.
ALTER TABLE idc.instances ADD COLUMN filesystems_json TEXT NOT NULL DEFAULT '[]';
-- Proxmox VE starts it on another node if its own one fails.
ALTER TABLE idc.instances ADD COLUMN ha INTEGER NOT NULL DEFAULT 0;
ALTER TABLE idc.products ADD COLUMN ha INTEGER NOT NULL DEFAULT 0;

-- In percent, as far as Proxmox VE says so.
ALTER TABLE idc.jobs ADD COLUMN percent INTEGER;

-- Templates to make or delete, and what machines left behind that the panel does not know.
CREATE TABLE idc.chores (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- the id the agent knows it by
    uid TEXT NOT NULL UNIQUE,
    cluster_id INTEGER NOT NULL REFERENCES clusters(id) ON DELETE CASCADE,
    vmid INTEGER NOT NULL,
    -- the instance as the agent knows it; none of the panel's
    instance TEXT NOT NULL,
    kind TEXT NOT NULL,
    -- what it is about, for those who read the list
    title TEXT NOT NULL,
    action_json TEXT,
    state TEXT NOT NULL CHECK (state IN ('open', 'succeeded', 'failed')),
    step TEXT NOT NULL DEFAULT '',
    percent INTEGER,
    error TEXT NOT NULL DEFAULT '',
    actor TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    finished_at INTEGER
);
CREATE INDEX idc.idx_chores_cluster ON chores(cluster_id, id);
