-- Per-day traffic accounting for the dashboard ("today" / "this month").
-- `day` is YYYY-MM-DD in the panel's local timezone (TZ). Rows are kept after a machine
-- is deleted so historical totals stay correct, hence no foreign key.
CREATE TABLE IF NOT EXISTS traffic_daily (
    day TEXT NOT NULL,
    machine_id TEXT NOT NULL,
    up INTEGER NOT NULL DEFAULT 0,
    down INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (day, machine_id)
);
