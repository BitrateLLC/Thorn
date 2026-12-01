-- Traffic accounting preservation across node deletion + metrics batch deduplication.

ALTER TABLE machines ADD COLUMN archived_up INTEGER NOT NULL DEFAULT 0;
ALTER TABLE machines ADD COLUMN archived_down INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS metrics_batches (
    machine_id TEXT NOT NULL,
    agent_boot_id TEXT NOT NULL,
    batch_id INTEGER NOT NULL,
    applied_at INTEGER NOT NULL,
    PRIMARY KEY (machine_id, agent_boot_id, batch_id),
    FOREIGN KEY (machine_id) REFERENCES machines(machine_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_metrics_batches_applied_at ON metrics_batches(applied_at);
