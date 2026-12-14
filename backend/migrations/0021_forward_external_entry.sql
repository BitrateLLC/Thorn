-- Forward routes may enter through a forwarder the panel does not run (a third-party relay
-- or a machine without Rose): clients get the route's host/port override as the entry, and
-- when that forwarder sends PROXY protocol the landing trusts the listed source addresses.
ALTER TABLE sub_endpoints ADD COLUMN relay_external INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sub_endpoints ADD COLUMN relay_trusted_ips_json TEXT NOT NULL DEFAULT '[]';
