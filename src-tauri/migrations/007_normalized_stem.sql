-- 版本: 007
-- 说明: 给 photos 增加 normalized_stem 字段，取代 SQL 中大量 REPLACE 的 stem 匹配逻辑

ALTER TABLE photos ADD COLUMN normalized_stem TEXT;
CREATE INDEX IF NOT EXISTS idx_photos_project_stem
ON photos(project_id, normalized_stem)
WHERE is_deleted = 0;
