-- Opening the dashboard shows all of it, revenue included, so `dashboard:revenue`
-- folds into `dashboard:read`. Pushing node configs and forcing a report change a
-- machine, so `machines:sync` folds into `machines:update`.
-- Grants and policy rules carry over with the same effect; where the group already
-- has a grant for the new code, that grant is kept.

-- 1. Descriptions now cover what was folded in
UPDATE permissions SET description = '进入仪表盘，查看用户数、活跃订阅、流量与营收等汇总统计（不含客户明细）' WHERE code = 'dashboard:read';
UPDATE permissions SET description = '编辑机器信息、路由与轮换认证 Token，手动下发节点配置与触发强制上报' WHERE code = 'machines:update';

-- 2. Carry grants over
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT group_id, 'dashboard:read', effect FROM permission_group_permissions WHERE permission_code = 'dashboard:revenue';
INSERT OR IGNORE INTO permission_group_permissions (group_id, permission_code, effect)
SELECT group_id, 'machines:update', effect FROM permission_group_permissions WHERE permission_code = 'machines:sync';

-- 3. Retire the old codes
DELETE FROM permission_group_permissions WHERE permission_code IN ('dashboard:revenue', 'machines:sync');
DELETE FROM permissions WHERE code IN ('dashboard:revenue', 'machines:sync');

-- 4. Rewrite policy rules (quoted, so only whole values match)
UPDATE permission_groups SET policies_json =
    REPLACE(REPLACE(policies_json, '"dashboard:revenue"', '"dashboard:read"'), '"machines:sync"', '"machines:update"');
