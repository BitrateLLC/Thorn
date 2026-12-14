-- The sidebar page is now "线路管理", so its permissions say "线路" instead of "发布线路".
UPDATE permissions
SET name = REPLACE(name, '发布线路', '线路'),
    description = REPLACE(description, '发布线路', '线路')
WHERE name LIKE '%发布线路%' OR description LIKE '%发布线路%';
