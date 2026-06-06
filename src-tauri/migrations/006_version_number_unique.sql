-- 版本: 006
-- 说明: 给 photo_versions 增加 (original_photo_id, version_number) 唯一索引，支持 upsert

CREATE UNIQUE INDEX IF NOT EXISTS idx_versions_original_number
ON photo_versions(original_photo_id, version_number);
