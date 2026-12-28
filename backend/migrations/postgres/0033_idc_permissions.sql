-- The IDC pages now have something to change.
UPDATE permissions SET name = '查看 IDC', description = '查看云主机、产品、订单、镜像、IP 池与集群' WHERE code = 'idc:read';

INSERT INTO permissions (code, name, resource, action, category, description, is_system, created_at) VALUES
    ('idc:create', '新增 IDC', 'idc', 'create', 'idc', '新增产品、镜像、IP 池与集群，给用户开通云主机', 1, EXTRACT(EPOCH FROM now())::BIGINT),
    ('idc:update', '管理 IDC', 'idc', 'update', 'idc', '操作云主机，修改产品、镜像、IP 池与集群，确认或取消订单', 1, EXTRACT(EPOCH FROM now())::BIGINT),
    ('idc:delete', '删除 IDC', 'idc', 'delete', 'idc', '删除云主机、产品、镜像、IP 池与集群', 1, EXTRACT(EPOCH FROM now())::BIGINT)
ON CONFLICT DO NOTHING;

-- The super administrator group holds every built-in permission.
INSERT INTO permission_group_permissions (group_id, permission_code, effect)
SELECT g.id, p.code, 'allow'
FROM permission_groups g
JOIN permissions p ON p.resource = 'idc'
WHERE g.slug = 'administrators' AND p.is_system = 1
ON CONFLICT DO NOTHING;
