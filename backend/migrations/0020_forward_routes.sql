-- Routes gain a third mode, "forward": an entry machine forwards raw TCP/UDP (layer 4) to the
-- landing node with a Dokodemo-door listener that the panel creates and keeps in step.
-- `relay_node_id` is that managed listener; `relay_proxy_protocol` asks it to pass the client's
-- address on to the landing with a PROXY protocol v2 header. SQLite cannot widen a CHECK
-- constraint in place, so the table is rebuilt (no other table references it).
CREATE TABLE sub_endpoints_next (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    mode TEXT NOT NULL DEFAULT 'direct' CHECK (mode IN ('direct', 'chain', 'forward')),
    node_id INTEGER REFERENCES nodes(id) ON DELETE SET NULL,
    chain_node_ids_json TEXT NOT NULL DEFAULT '[]',
    relay_node_id INTEGER REFERENCES nodes(id) ON DELETE SET NULL,
    relay_proxy_protocol INTEGER NOT NULL DEFAULT 1,
    host_override TEXT,
    port_override INTEGER,
    sni_override TEXT,
    fingerprint TEXT,
    skip_cert_verify INTEGER NOT NULL DEFAULT 0,
    rate_multiplier REAL NOT NULL DEFAULT 1.0,
    sort_order INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    client_overrides_json TEXT NOT NULL DEFAULT '{}',
    remark TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

INSERT INTO sub_endpoints_next (
    id, name, mode, node_id, chain_node_ids_json, host_override, port_override, sni_override,
    fingerprint, skip_cert_verify, rate_multiplier, sort_order, enabled, client_overrides_json,
    remark, created_at, updated_at
)
SELECT id, name, mode, node_id, chain_node_ids_json, host_override, port_override, sni_override,
       fingerprint, skip_cert_verify, rate_multiplier, sort_order, enabled, client_overrides_json,
       remark, created_at, updated_at
FROM sub_endpoints;

DROP TABLE sub_endpoints;
ALTER TABLE sub_endpoints_next RENAME TO sub_endpoints;

CREATE INDEX IF NOT EXISTS idx_sub_endpoints_enabled_sort ON sub_endpoints(enabled, sort_order, id);
CREATE INDEX IF NOT EXISTS idx_sub_endpoints_relay_node ON sub_endpoints(relay_node_id);
