-- Panel commands the machine's Rose Agent could not apply, as last reported in
-- `report_metrics.sync_errors` (a JSON array; `[]` when everything applied).
ALTER TABLE machines ADD COLUMN sync_errors_json TEXT NOT NULL DEFAULT '[]';
