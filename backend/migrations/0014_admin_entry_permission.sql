-- Whether a group is an admin group now follows its "进入管理后台" (admin:access)
-- permission instead of a separate checkbox, so the description no longer mentions it.
UPDATE permissions
SET description = '登录管理后台；没有这项时不显示后台入口'
WHERE code = 'admin:access';
