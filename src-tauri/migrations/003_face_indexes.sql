-- 人脸识别索引优化
-- 版本: 003
-- 说明: 为人脸检测和人物查询添加优化索引

-- 人脸记录索引：按 person_id 查询（带 embedding 条件）
CREATE INDEX IF NOT EXISTS idx_faces_person_embedding ON faces(person_id) WHERE embedding IS NOT NULL;

-- 人脸记录索引：按 photo_id 查询已存在（已有 idx_faces_photo）

-- 人物索引：有 embedding 的人物
CREATE INDEX IF NOT EXISTS idx_persons_has_embedding ON persons(id) WHERE face_embedding IS NOT NULL;

-- 照片索引：按 project_id + file_type 查询（用于 JPG 优先处理）
CREATE INDEX IF NOT EXISTS idx_photos_project_type ON photos(project_id, file_type) WHERE is_deleted = 0;
