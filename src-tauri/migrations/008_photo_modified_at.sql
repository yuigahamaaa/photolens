-- 版本: 008
-- 说明: 给 photos 增加 modified_at 字段，支持基于文件路径+大小+修改时间的快速去重

ALTER TABLE photos ADD COLUMN modified_at INTEGER;
