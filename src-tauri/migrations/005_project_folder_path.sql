-- 版本: 005
-- 说明: 给 projects 增加 folder_path 字段，取代 description 存储项目路径的滥用

ALTER TABLE projects ADD COLUMN folder_path TEXT;
CREATE INDEX IF NOT EXISTS idx_projects_folder_path ON projects(folder_path);

-- 将现有 description 中看起来像路径的数据迁移到 folder_path
UPDATE projects SET folder_path = description
WHERE description IS NOT NULL
  AND description != ''
  AND (description LIKE '/%' OR description LIKE '%:%' OR description LIKE '\\%');
